import {useEffect, useRef, useSyncExternalStore} from 'react';
import {mapKeyboardEventToVk, vkToCharOutput} from '../data/keys';
import {
  isDesktopApp,
  pollNativeEngine,
  startNativeEngine,
  stopNativeEngine,
} from '../desktop/bridge';
import {SpammerConfig, totalIntervalMs} from '../types/spammer';
import {playChime} from './chime';

export interface LiveRunnerSnapshot {
  active: boolean;
  count: number;
  rate: number;
  pulseSeq: number;
  out: string;
  remainingSec: number | null;
  lastAfkNote: string;
  inDesktop: boolean;
  waitingForWindow: boolean;
  targetClosed: boolean;
  activePointIdx: number | null;
}

export interface LiveRunnerController {
  inDesktop: boolean;
  getSnapshot: () => LiveRunnerSnapshot;
  subscribe: (listener: () => void) => () => void;
  start: () => void;
  stop: (playSound?: boolean) => void;
  toggle: () => void;
  reset: () => void;
  updateConfig: (config: SpammerConfig) => void;
  dispose: () => void;
}

export function formatCountdown(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const hrs = Math.floor(s / 3600);
  const mins = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (hrs > 0) {
    return `${hrs}:${String(mins).padStart(2, '0')}:${String(rem).padStart(2, '0')}`;
  }
  return `${String(mins).padStart(2, '0')}:${String(rem).padStart(2, '0')}`;
}

export function computeJitteredDelay(baseMs: number, jitterPct: number): number {
  const cleanBase = Math.max(0, baseMs);
  const pct = Math.max(0, Math.min(50, jitterPct));
  if (pct === 0 || cleanBase === 0) return cleanBase;
  const factor = 1 + (Math.random() * 2 - 1) * (pct / 100);
  return Math.max(1, Math.round(cleanBase * factor));
}

const UI_FLUSH_MIN_MS = 33; // ~30 Hz max UI update cadence regardless of CPS
const OUTPUT_BUFFER_LIMIT = 120;

function createLiveRunnerController(initialConfig: SpammerConfig): LiveRunnerController {
  const inDesktop = isDesktopApp();
  let cfg = initialConfig;

  let active = false;
  let count = 0;
  let rate = 0;
  let pulseSeq = 0;
  let out = '';
  let remainingSec: number | null = null;
  let lastAfkNote = '';
  let waitingForWindow = false;
  let targetClosed = false;
  let activePointIdx: number | null = null;
  let seqIdx = 0;

  let snapshot: LiveRunnerSnapshot = {
    active,
    count,
    rate,
    pulseSeq,
    out,
    remainingSec,
    lastAfkNote,
    inDesktop,
    waitingForWindow,
    targetClosed,
    activePointIdx,
  };

  const listeners = new Set<() => void>();
  let rafId: number | null = null;
  let flushTimerId: number | null = null;
  let dirty = false;
  let lastFlushPerf = 0;

  let tickTimerId: number | null = null;
  let countdownIntervalId: number | null = null;
  let nativePollId: number | null = null;
  let afkNoteTimerId: number | null = null;

  let runStartedPerf = 0;
  let nextDuePerf = 0;
  let stopDeadlineMs: number | null = null;
  let nextAfkAtMs: number | null = null;
  let lastNativeCount = 0;
  let pollInFlight = false;
  let disposed = false;

  const emitNow = () => {
    dirty = false;
    if (rafId !== null) {
      window.cancelAnimationFrame(rafId);
      rafId = null;
    }
    if (flushTimerId !== null) {
      window.clearTimeout(flushTimerId);
      flushTimerId = null;
    }
    lastFlushPerf = performance.now();
    snapshot = {
      active,
      count,
      rate,
      pulseSeq,
      out,
      remainingSec,
      lastAfkNote,
      inDesktop,
      waitingForWindow,
      targetClosed,
      activePointIdx,
    };
    listeners.forEach((fn) => fn());
  };

  // Coalesce high-frequency ticks (e.g. 1ms-16ms) into <=30Hz UI updates
  const scheduleFlush = () => {
    if (disposed || listeners.size === 0) return;
    dirty = true;
    if (rafId !== null || flushTimerId !== null) return;
    const elapsed = performance.now() - lastFlushPerf;
    if (elapsed >= UI_FLUSH_MIN_MS) {
      rafId = window.requestAnimationFrame(() => {
        rafId = null;
        if (dirty && !disposed) emitNow();
      });
    } else {
      flushTimerId = window.setTimeout(() => {
        flushTimerId = null;
        if (!dirty || disposed) return;
        rafId = window.requestAnimationFrame(() => {
          rafId = null;
          if (dirty && !disposed) emitNow();
        });
      }, Math.max(4, Math.ceil(UI_FLUSH_MIN_MS - elapsed)));
    }
  };

  const clearTickTimer = () => {
    if (tickTimerId !== null) {
      window.clearTimeout(tickTimerId);
      tickTimerId = null;
    }
  };

  const clearCountdownTimer = () => {
    if (countdownIntervalId !== null) {
      window.clearInterval(countdownIntervalId);
      countdownIntervalId = null;
    }
  };

  const restartNativePoll = () => {
    if (!inDesktop || disposed) return;
    if (nativePollId !== null) {
      window.clearInterval(nativePollId);
      nativePollId = null;
    }
    const pollMs = active ? 60 : 150;
    nativePollId = window.setInterval(async () => {
      if (pollInFlight || disposed) return;
      pollInFlight = true;
      try {
        const st = await pollNativeEngine();
        if (disposed || !st) return;

        if (st.actionReq === 1 && !active) {
          start();
          return;
        }
        if (st.actionReq === 2 && active) {
          stop(false);
          return;
        }

        const nextWait = Boolean(st.waitingForWindow);
        const nextPt =
          typeof st.activePointIdx === 'number' && st.activePointIdx >= 0
            ? st.activePointIdx
            : null;
        if (nextWait !== waitingForWindow || nextPt !== activePointIdx) {
          waitingForWindow = nextWait;
          activePointIdx = nextPt;
          scheduleFlush();
        }

        if (st.count !== lastNativeCount) {
          lastNativeCount = st.count;
          count = st.count;
          const elapsedSec = Math.max(0.05, (performance.now() - runStartedPerf) / 1000);
          rate = count / elapsedSec;
          pulseSeq += 1;
          scheduleFlush();
        }

        if (active && !st.running && performance.now() - runStartedPerf > 250) {
          active = false;
          waitingForWindow = false;
          targetClosed = Boolean(st.targetClosed);
          activePointIdx = null;
          clearCountdownTimer();
          restartNativePoll();
          emitNow();
        }
      } finally {
        pollInFlight = false;
      }
    }, pollMs);
  };

  const flashAfk = (msg: string) => {
    lastAfkNote = msg;
    if (afkNoteTimerId !== null) window.clearTimeout(afkNoteTimerId);
    afkNoteTimerId = window.setTimeout(() => {
      afkNoteTimerId = null;
      lastAfkNote = '';
      emitNow();
    }, 3200);
    emitNow();
  };

  const startCountdownTimer = () => {
    clearCountdownTimer();
    if (stopDeadlineMs === null && nextAfkAtMs === null) return;
    countdownIntervalId = window.setInterval(() => {
      if (!active || disposed) return;
      const now = Date.now();
      let changed = false;
      if (stopDeadlineMs !== null) {
        const left = Math.max(0, Math.ceil((stopDeadlineMs - now) / 1000));
        if (left !== remainingSec) {
          remainingSec = left;
          changed = true;
        }
        if (left <= 0) {
          stop(true);
          flashAfk('Stopped by timer');
          return;
        }
      }
      if (nextAfkAtMs !== null && now >= nextAfkAtMs) {
        const mins = Math.max(1, cfg.antiAfkIntervalMins ?? 12);
        nextAfkAtMs = now + mins * 60_000;
        const label =
          cfg.antiAfkKey === 'w-tap'
            ? 'W micro-tap'
            : cfg.antiAfkKey === 'jump-combo'
              ? 'Jump + turn'
              : 'Space jump';
        flashAfk(`Anti-AFK nudge: ${label}`);
        return;
      }
      if (changed) emitNow();
    }, 1000);
  };

  const stop = (playSound = false) => {
    const wasActive = active;
    active = false;
    stopDeadlineMs = null;
    nextAfkAtMs = null;
    remainingSec = null;
    waitingForWindow = false;
    activePointIdx = null;
    clearTickTimer();
    clearCountdownTimer();
    if (inDesktop && wasActive) {
      void stopNativeEngine();
    }
    if (inDesktop) restartNativePoll();
    emitNow();
    if (playSound && cfg.watchdog?.soundAlert) {
      playChime('stop');
    }
  };

  const runTick = () => {
    if (!active || disposed) return;

    const nowMs = Date.now();
    if (stopDeadlineMs !== null && nowMs >= stopDeadlineMs) {
      stop(true);
      flashAfk('Stopped by timer');
      return;
    }

    const baseInterval = totalIntervalMs(cfg);
    const pts = cfg.cursorMode === 'sequence' ? cfg.clickPoints || [] : [];
    let stepDelay = baseInterval;
    let stepCount = cfg.engineMode === 'clicker' ? cfg.clickType : 1;

    if (cfg.engineMode === 'clicker' && pts.length > 0) {
      const idx = seqIdx % pts.length;
      const pt = pts[idx];
      activePointIdx = idx;
      stepCount = pt.clickCount || 1;
      if (typeof pt.delayMs === 'number' && pt.delayMs > 0) {
        stepDelay = pt.delayMs;
      }
      seqIdx = (idx + 1) % pts.length;
    } else {
      activePointIdx = null;
    }

    // For ultra-fast browser tests (0-4ms), avoid spinning faster than setTimeout clamp while keeping accurate count
    count += stepCount;
    const nowPerf = performance.now();
    const elapsedSec = Math.max(0.05, (nowPerf - runStartedPerf) / 1000);
    rate = count / elapsedSec;
    pulseSeq += 1;

    if (cfg.engineMode === 'key') {
      const ch =
        cfg.keyMode === 'text'
          ? cfg.textPayload + (cfg.pressEnterAfterText ? '↵' : '')
          : vkToCharOutput(cfg.vkCode, cfg.keyLabel);
      const nextOut = out + ch;
      out = nextOut.length > OUTPUT_BUFFER_LIMIT ? nextOut.slice(-OUTPUT_BUFFER_LIMIT) : nextOut;
    }

    if (cfg.repeatMode === 'count' && cfg.repeatCount > 0 && count >= cfg.repeatCount) {
      stop(true);
      return;
    }

    scheduleFlush();

    // Drift-compensated next deadline
    const targetDelay = computeJitteredDelay(stepDelay, cfg.jitterPct ?? 0);
    const candidateDue = nextDuePerf + targetDelay;
    // Clamp catch-up if tab was throttled so it never emits a runaway burst
    nextDuePerf = candidateDue < nowPerf - Math.max(16, targetDelay) ? nowPerf + targetDelay : candidateDue;
    const waitMs = Math.max(0, nextDuePerf - nowPerf);
    tickTimerId = window.setTimeout(runTick, waitMs);
  };

  const start = () => {
    if (active || disposed) return;
    active = true;
    count = 0;
    rate = 0;
    pulseSeq = 0;
    seqIdx = 0;
    waitingForWindow = false;
    targetClosed = false;
    activePointIdx = null;
    lastNativeCount = 0;
    lastAfkNote = '';
    runStartedPerf = performance.now();
    nextDuePerf = runStartedPerf;

    const stopMins = cfg.stopAfterMins ?? 0;
    if (stopMins > 0) {
      stopDeadlineMs = Date.now() + stopMins * 60_000;
      remainingSec = stopMins * 60;
    } else {
      stopDeadlineMs = null;
      remainingSec = null;
    }

    if (cfg.antiAfkEnabled) {
      const mins = Math.max(1, cfg.antiAfkIntervalMins ?? 12);
      nextAfkAtMs = Date.now() + mins * 60_000;
    } else {
      nextAfkAtMs = null;
    }

    startCountdownTimer();
    emitNow();

    if (inDesktop) {
      restartNativePoll();
      void startNativeEngine(cfg).then((ok) => {
        if (!ok && !disposed) {
          active = false;
          stopDeadlineMs = null;
          nextAfkAtMs = null;
          remainingSec = null;
          clearCountdownTimer();
          restartNativePoll();
          emitNow();
        }
      });
      return;
    }

    const delay = Math.max(0, cfg.startDelayMs);
    if (delay > 0) {
      nextDuePerf = performance.now() + delay;
      tickTimerId = window.setTimeout(runTick, delay);
    } else {
      runTick();
    }
  };

  const toggle = () => (active ? stop(false) : start());

  const reset = () => {
    stop(false);
    count = 0;
    rate = 0;
    pulseSeq = 0;
    out = '';
    lastAfkNote = '';
    targetClosed = false;
    lastNativeCount = 0;
    emitNow();
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (inDesktop) return;
    const tag = (e.target as HTMLElement)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    const m = mapKeyboardEventToVk(e);
    if (m.vk === cfg.killVk) {
      stop(false);
    } else if (m.vk === cfg.hotkeyVk && !e.repeat) {
      e.preventDefault();
      if (cfg.triggerMode === 'hold') start();
      else toggle();
    }
  };

  const onKeyUp = (e: KeyboardEvent) => {
    if (inDesktop) return;
    if (cfg.triggerMode === 'hold' && mapKeyboardEventToVk(e).vk === cfg.hotkeyVk) {
      stop(false);
    }
  };

  if (typeof window !== 'undefined' && !inDesktop) {
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
  } else if (inDesktop) {
    restartNativePoll();
  }

  return {
    inDesktop,
    getSnapshot: () => snapshot,
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    start,
    stop,
    toggle,
    reset,
    updateConfig: (next) => {
      cfg = next;
    },
    dispose: () => {
      disposed = true;
      clearTickTimer();
      clearCountdownTimer();
      if (nativePollId !== null) {
        window.clearInterval(nativePollId);
        nativePollId = null;
      }
      if (afkNoteTimerId !== null) {
        window.clearTimeout(afkNoteTimerId);
        afkNoteTimerId = null;
      }
      if (rafId !== null) {
        window.cancelAnimationFrame(rafId);
        rafId = null;
      }
      if (flushTimerId !== null) {
        window.clearTimeout(flushTimerId);
        flushTimerId = null;
      }
      if (typeof window !== 'undefined' && !inDesktop) {
        window.removeEventListener('keydown', onKeyDown);
        window.removeEventListener('keyup', onKeyUp);
      }
      if (inDesktop && active) {
        void stopNativeEngine();
      }
      listeners.clear();
    },
  };
}

/**
 * Root-safe runner controller hook.
 * Holds zero React state so ticking at high CPS never re-renders the App shell.
 */
export function useLiveRunnerController(config: SpammerConfig): LiveRunnerController {
  const controllerRef = useRef<LiveRunnerController | null>(null);
  if (!controllerRef.current) {
    controllerRef.current = createLiveRunnerController(config);
  }
  const controller = controllerRef.current;
  controller.updateConfig(config);

  useEffect(() => {
    return () => {
      controller.dispose();
    };
  }, [controller]);

  return controller;
}

/**
 * Subscribe a leaf readout component (LiveTesterPanel) to coalesced runner updates.
 */
export function useLiveRunnerSnapshot(controller: LiveRunnerController): LiveRunnerSnapshot {
  return useSyncExternalStore(controller.subscribe, controller.getSnapshot, controller.getSnapshot);
}
