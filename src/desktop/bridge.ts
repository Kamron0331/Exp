import {SpammerConfig, totalIntervalMs} from '../types/spammer';

interface TauriInternals {
  invoke?: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: TauriInternals;
    __TAURI__?: {
      core?: {
        invoke?: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
      };
    };
  }
}

/**
 * True only when ExpieTask is running inside the native Tauri v2 Windows (.exe) shell.
 * In a regular web browser this returns false, so web-only UI (like Download) stays visible
 * while the desktop .exe automatically hides it and enables real Win32 OS features.
 */
export function isDesktopApp(): boolean {
  if (typeof window === 'undefined') return false;
  return Boolean(window.__TAURI_INTERNALS__?.invoke || window.__TAURI__?.core?.invoke);
}

async function tauriInvoke<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
  if (typeof window === 'undefined') return null;
  const invoker = window.__TAURI_INTERNALS__?.invoke || window.__TAURI__?.core?.invoke;
  if (!invoker) return null;
  return invoker<T>(cmd, args);
}

export async function setNativeAlwaysOnTop(pinned: boolean): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('set_always_on_top', {pinned});
  } catch {
    // Ignore outside desktop shell
  }
}

export async function resizeNativeWindow(width: number, height: number): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('resize_window', {width: Math.round(width), height: Math.round(height)});
  } catch {
    // Ignore outside desktop shell
  }
}

export async function minimizeNativeWindow(): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('minimize_window');
  } catch {
    // Ignore outside desktop shell
  }
}

export async function closeNativeWindow(): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('close_window');
  } catch {
    // Ignore outside desktop shell
  }
}

export async function startNativeDrag(): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('start_dragging');
  } catch {
    // Ignore outside desktop shell
  }
}

export interface NativeEngineStatus {
  running: boolean;
  count: number;
  actionReq: number; // 0 = none, 1 = hotkey start requested, 2 = hotkey stop requested
  waitingForWindow?: boolean;
  targetClosed?: boolean;
  activePointIdx?: number;
}

export interface NativeWindowInfo {
  hwnd: number;
  title: string;
  exe: string;
}

export interface NativeRecordedEvent {
  kind: 'click' | 'key';
  value: string;
  x?: number;
  y?: number;
  delayMs: number;
}

export interface NativeRecorderStatus {
  recording: boolean;
  elapsedMs: number;
  events: NativeRecordedEvent[];
}

function mouseBtnToIndex(btn: SpammerConfig['mouseButton']): number {
  if (btn === 'right') return 1;
  if (btn === 'middle') return 2;
  if (btn === 'x1') return 3;
  if (btn === 'x2') return 4;
  return 0;
}

export async function syncNativeHotkeys(config: SpammerConfig, blocked = false): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('sync_hotkeys', {
      hotVk: config.hotkeyVk,
      killVk: config.killVk,
      holdMode: config.triggerMode === 'hold',
      blocked,
    });
  } catch {
    // Ignore
  }
}

export async function startNativeEngine(config: SpammerConfig): Promise<boolean> {
  if (!isDesktopApp()) return false;
  let flags = 0;
  if (config.engineMode === 'key') flags |= 1 << 0;
  if (config.keyMode === 'text') flags |= 1 << 1;
  if (config.pressEnterAfterText) flags |= 1 << 2;
  if (config.cursorMode === 'fixed') flags |= 1 << 3;
  if (config.modifiers.ctrl) flags |= 1 << 4;
  if (config.modifiers.shift) flags |= 1 << 5;
  if (config.modifiers.alt) flags |= 1 << 6;
  if (config.modifiers.win) flags |= 1 << 7;
  if (config.cursorMode === 'sequence') flags |= 1 << 8;

  const wr = config.windowRule;
  const hasLockTarget = Boolean(wr?.enabled && wr.matchText.trim());
  const lockEnabled = Boolean(hasLockTarget && wr?.lockWhileRunning);
  const stopIfClosed = Boolean(hasLockTarget && (wr?.stopIfClosed ?? true));
  const clickPoints = (config.clickPoints || []).map((pt) => ({
    x: Math.round(pt.x),
    y: Math.round(pt.y),
    mouseBtn: mouseBtnToIndex(pt.button),
    clickCount: pt.clickCount,
    delayMs: typeof pt.delayMs === 'number' && pt.delayMs > 0 ? Math.round(pt.delayMs) : -1,
  }));

  const res = await tauriInvoke<boolean>('start_engine', {
    payload: {
      intervalMs: Math.max(0, totalIntervalMs(config)),
      holdMs: Math.max(0, config.holdMs),
      startDelayMs: Math.max(0, config.startDelayMs),
      repeatMax: config.repeatMode === 'count' ? Math.max(1, Math.round(config.repeatCount)) : 0,
      flags,
      mouseBtn: mouseBtnToIndex(config.mouseButton),
      clickCount: config.clickType,
      fixedX: Math.round(config.fixedX),
      fixedY: Math.round(config.fixedY),
      targetVk: config.vkCode,
      textPayload: config.textPayload,
      legacyApi: config.inputMethod === 'legacy',
      cursorDriftPx: Math.max(0, Math.min(50, Math.round(config.cursorDriftPx ?? 0))),
      clickPoints,
      lockEnabled,
      stopIfClosed,
      lockKind: wr?.matchKind === 'exe' ? 'exe' : 'title',
      lockText: hasLockTarget ? wr!.matchText.trim() : '',
    },
  });
  return Boolean(res);
}

export interface NativeCapturedSpot {
  x: number;
  y: number;
}

export type SequenceCaptureStatus =
  | 'picked'
  | 'cancelled'
  | 'not_found'
  | 'minimized'
  | 'target_closed'
  | 'error';

export interface NativeSequenceCaptureResult {
  status: SequenceCaptureStatus;
  points: NativeCapturedSpot[];
  targetLabel?: string;
}

export interface CaptureRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface NativeWindowShareItem {
  hwnd: number;
  title: string;
  exe: string;
  minimized: boolean;
  width: number;
  height: number;
  thumbDataUrl: string;
}

export interface NativeScreenShareItem {
  id: string;
  label: string;
  x: number;
  y: number;
  width: number;
  height: number;
  isPrimary: boolean;
  thumbDataUrl: string;
}

export interface NativeShareSourcesResult {
  windows: NativeWindowShareItem[];
  screens: NativeScreenShareItem[];
}

export async function captureNativeSequenceSpots(options: {
  count: number;
  driftPx: number;
  lockEnabled: boolean;
  lockKind: 'title' | 'exe';
  lockText: string;
  targetHwnd?: number;
  monitorRect?: CaptureRect;
}): Promise<NativeSequenceCaptureResult | null> {
  if (!isDesktopApp()) return null;
  try {
    return await tauriInvoke<NativeSequenceCaptureResult>('capture_sequence_spots', {
      payload: {
        count: Math.max(1, Math.min(12, Math.round(options.count))),
        driftPx: Math.max(0, Math.min(50, Math.round(options.driftPx))),
        lockEnabled: options.lockEnabled,
        lockKind: options.lockKind,
        lockText: options.lockText.trim(),
        targetHwnd: options.targetHwnd ?? null,
        monitorRect: options.monitorRect ?? null,
      },
    });
  } catch {
    return null;
  }
}

export async function getNativeCursorPos(): Promise<{x: number; y: number} | null> {
  if (!isDesktopApp()) return null;
  try {
    return await tauriInvoke<{x: number; y: number}>('get_cursor_pos');
  } catch {
    return null;
  }
}

export async function getNativeForegroundWindow(): Promise<NativeWindowInfo | null> {
  if (!isDesktopApp()) return null;
  try {
    return await tauriInvoke<NativeWindowInfo>('get_foreground_window');
  } catch {
    return null;
  }
}

export async function listNativeOpenWindows(): Promise<NativeWindowInfo[]> {
  if (!isDesktopApp()) return [];
  try {
    return (await tauriInvoke<NativeWindowInfo[]>('list_open_windows')) || [];
  } catch {
    return [];
  }
}

export async function listNativeShareSources(): Promise<NativeShareSourcesResult> {
  if (!isDesktopApp()) return {windows: [], screens: []};
  try {
    const res = await tauriInvoke<NativeShareSourcesResult>('list_share_sources');
    return {
      windows: res?.windows || [],
      screens: res?.screens || [],
    };
  } catch {
    return {windows: [], screens: []};
  }
}

export async function startNativeRecorder(options: {
  captureClicks: boolean;
  captureKeys: boolean;
  stopVk: number;
}): Promise<boolean> {
  if (!isDesktopApp()) return false;
  try {
    return Boolean(await tauriInvoke<boolean>('start_recorder', options));
  } catch {
    return false;
  }
}

export async function stopNativeRecorder(): Promise<NativeRecorderStatus | null> {
  if (!isDesktopApp()) return null;
  try {
    return await tauriInvoke<NativeRecorderStatus>('stop_recorder');
  } catch {
    return null;
  }
}

export async function pollNativeRecorder(): Promise<NativeRecorderStatus | null> {
  if (!isDesktopApp()) return null;
  try {
    return await tauriInvoke<NativeRecorderStatus>('poll_recorder');
  } catch {
    return null;
  }
}

export async function stopNativeEngine(): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('stop_engine');
  } catch {
    // Ignore
  }
}

export async function pollNativeEngine(): Promise<NativeEngineStatus | null> {
  if (!isDesktopApp()) return null;
  try {
    return await tauriInvoke<NativeEngineStatus>('poll_engine');
  } catch {
    return null;
  }
}

export interface NativeAhkStatus {
  alive: boolean;
  pid: number;
  docked: boolean;
  hasWindow: boolean;
  winWidth: number;
  winHeight: number;
  message: string;
  exitCode?: number | null;
  errorDialogText?: string;
  windowHung?: boolean;
}

export async function launchNativeAhk(
  script: string,
  exePath: string,
  rect: {x: number; y: number; width: number; height: number},
  scriptPath = ''
): Promise<NativeAhkStatus | null> {
  if (!isDesktopApp()) return null;
  return tauriInvoke<NativeAhkStatus>('launch_ahk', {
    script,
    exePath,
    scriptPath,
    x: Math.round(rect.x),
    y: Math.round(rect.y),
    width: Math.max(100, Math.round(rect.width)),
    height: Math.max(80, Math.round(rect.height)),
  });
}

export interface AhkClipRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export async function updateNativeAhkDockRect(
  rect: {
    x: number;
    y: number;
    width: number;
    height: number;
  },
  clipRect?: AhkClipRect | null,
  visible?: boolean,
  cornerRadius?: number
): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('move_ahk_dock', {
      x: Math.round(rect.x),
      y: Math.round(rect.y),
      width: Math.max(100, Math.round(rect.width)),
      height: Math.max(80, Math.round(rect.height)),
      clipLeft: clipRect ? Math.round(clipRect.left) : null,
      clipTop: clipRect ? Math.round(clipRect.top) : null,
      clipRight: clipRect ? Math.round(clipRect.right) : null,
      clipBottom: clipRect ? Math.round(clipRect.bottom) : null,
      visible: typeof visible === 'boolean' ? visible : null,
      cornerRadius: typeof cornerRadius === 'number' ? Math.max(0, Math.round(cornerRadius)) : null,
    });
  } catch {
    // Ignore
  }
}

export async function setNativeAhkDockVisible(visible: boolean): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('set_ahk_dock_visible', {visible});
  } catch {
    // Ignore
  }
}

export async function setNativeAhkDocked(
  docked: boolean,
  rect: {x: number; y: number; width: number; height: number}
): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('set_ahk_docked', {
      docked,
      x: Math.round(rect.x),
      y: Math.round(rect.y),
      width: Math.max(100, Math.round(rect.width)),
      height: Math.max(80, Math.round(rect.height)),
    });
  } catch {
    // Ignore
  }
}

export async function stopNativeAhk(): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await tauriInvoke('stop_ahk');
  } catch {
    // Ignore
  }
}

export async function pollNativeAhk(): Promise<NativeAhkStatus | null> {
  if (!isDesktopApp()) return null;
  try {
    return await tauriInvoke<NativeAhkStatus>('poll_ahk');
  } catch {
    return null;
  }
}
