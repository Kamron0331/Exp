import {ArrowDown, ArrowUp, Camera, Crosshair, LayoutGrid, Plus, Trash2} from 'lucide-react';
import {memo, useCallback, useEffect, useRef, useState} from 'react';
import {
  CaptureRect,
  NativeCapturedSpot,
  captureNativeSequenceSpots,
  getNativeCursorPos,
  isDesktopApp,
} from '../desktop/bridge';
import {ClickPoint, ClickType, DEFAULT_WINDOW_RULE, MouseButton, WindowRule} from '../types/spammer';
import {LiveRunnerController, useLiveRunnerSnapshot} from '../utils/useLiveRunner';
import {
  FrozenSnapshot,
  ScreenSpotPickerOverlay,
  captureBrowserSnapshot,
} from './ScreenSpotPickerOverlay';
import {SharePickerSelection, WindowSharePickerModal} from './WindowSharePickerModal';

interface ClickSequencePanelProps {
  points: ClickPoint[];
  driftPx: number;
  defaultButton: MouseButton;
  defaultClickType: ClickType;
  windowRule?: WindowRule;
  activePointIdx?: number | null;
  onChangePoints: (points: ClickPoint[]) => void;
  onChangeDrift: (px: number) => void;
  onChangeWindowRule?: (rule: WindowRule) => void;
}

const PAD_VIRTUAL_W = 1920;
const PAD_VIRTUAL_H = 1080;

function makePoint(x: number, y: number, button: MouseButton, clickCount: ClickType): ClickPoint {
  return {
    id: `cp-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
    x: Math.round(x),
    y: Math.round(y),
    button,
    clickCount,
  };
}

export const ClickSequencePanel = memo(function ClickSequencePanel({
  points,
  driftPx,
  defaultButton,
  defaultClickType,
  windowRule,
  activePointIdx = null,
  onChangePoints,
  onChangeDrift,
  onChangeWindowRule,
}: ClickSequencePanelProps) {
  const inDesktop = isDesktopApp();
  const [countdown, setCountdown] = useState<number | null>(null);
  const [capturing, setCapturing] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [snapshot, setSnapshot] = useState<FrozenSnapshot | null>(null);
  const [note, setNote] = useState('');
  const timerRef = useRef<number | null>(null);
  const pointsRef = useRef(points);
  pointsRef.current = points;

  const lockActive = Boolean(windowRule?.enabled && windowRule.matchText.trim());
  const lockText = lockActive ? windowRule!.matchText.trim() : '';
  const lockKind = windowRule?.matchKind === 'exe' ? 'exe' : 'title';

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearInterval(timerRef.current);
    };
  }, []);

  const addPoint = (x = 960, y = 540) => {
    if (points.length >= 64) {
      setNote('Maximum of 64 points reached.');
      return;
    }
    setNote('');
    onChangePoints([...points, makePoint(x, y, defaultButton, defaultClickType)]);
  };

  const appendCapturedSpots = useCallback(
    (spots: NativeCapturedSpot[]) => {
      if (spots.length === 0) return;
      const cur = pointsRef.current;
      const room = Math.max(0, 64 - cur.length);
      if (room <= 0) {
        setNote('Sequence is already at the 64-point limit.');
        return;
      }
      const slice = spots.slice(0, room);
      const added = slice.map((s) => makePoint(s.x, s.y, defaultButton, defaultClickType));
      onChangePoints([...cur, ...added]);
      if (slice.length < spots.length) {
        setNote(`Added ${slice.length} spots (reached 64-point limit).`);
      } else {
        setNote(`Added ${slice.length} ${slice.length === 1 ? 'spot' : 'spots'} from screen snapshot.`);
      }
    },
    [defaultButton, defaultClickType, onChangePoints]
  );

  const runNativeCapture = useCallback(
    async (opts: {
      lockEnabled: boolean;
      lockKind: 'title' | 'exe';
      lockText: string;
      targetHwnd?: number;
      monitorRect?: CaptureRect;
      label?: string;
    }) => {
      setNote('');
      setCapturing(true);
      try {
        const res = await captureNativeSequenceSpots({
          count: 3,
          driftPx,
          lockEnabled: opts.lockEnabled,
          lockKind: opts.lockKind,
          lockText: opts.lockText,
          targetHwnd: opts.targetHwnd,
          monitorRect: opts.monitorRect,
        });
        if (!res) {
          setNote('Screen capture is unavailable right now.');
          return;
        }
        const label = res.targetLabel || opts.label || opts.lockText || 'target window';
        if (res.status === 'picked' && res.points.length > 0) {
          appendCapturedSpots(res.points);
        } else if (res.status === 'cancelled') {
          setNote('Screen capture cancelled.');
        } else if (res.status === 'not_found') {
          setNote(`Target window "${label}" is not open.`);
        } else if (res.status === 'minimized') {
          setNote(`Target window "${label}" is minimized — restore it first.`);
        } else if (res.status === 'target_closed') {
          setNote(`Stopped — ${label} closed.`);
        } else {
          setNote('Could not capture screen snapshot.');
        }
      } finally {
        setCapturing(false);
      }
    },
    [appendCapturedSpots, driftPx]
  );

  const startFreezePick = async () => {
    if (capturing) return;
    if (pointsRef.current.length >= 64) {
      setNote('Maximum of 64 points reached. Remove a point first.');
      return;
    }

    if (inDesktop) {
      if (lockActive) {
        await runNativeCapture({
          lockEnabled: true,
          lockKind,
          lockText,
          label: lockText,
        });
        return;
      }
      setPickerOpen(true);
      return;
    }

    setNote('');
    setCapturing(true);
    const outcome = await captureBrowserSnapshot();
    if (!outcome.ok) {
      setNote(outcome.message);
      setCapturing(false);
      return;
    }
    setSnapshot(outcome.snapshot);
  };

  const handlePickerConfirm = useCallback(
    (selection: SharePickerSelection, options: {bindLock: boolean}) => {
      setPickerOpen(false);
      if (pointsRef.current.length >= 64) {
        setNote('Maximum of 64 points reached. Remove a point first.');
        return;
      }
      if (selection.kind === 'browser-snapshot') {
        setNote('');
        setCapturing(true);
        setSnapshot(selection.snapshot);
        return;
      }
      if (selection.kind === 'window') {
        const nextKind: 'title' | 'exe' = selection.exe ? 'exe' : 'title';
        const nextText = selection.exe || selection.title;
        if (options.bindLock && onChangeWindowRule && nextText) {
          const base: WindowRule = {...DEFAULT_WINDOW_RULE, ...(windowRule || {})};
          onChangeWindowRule({
            ...base,
            enabled: true,
            matchKind: nextKind,
            matchText: nextText,
            stopIfClosed: true,
          });
        }
        void runNativeCapture({
          lockEnabled: true,
          lockKind: nextKind,
          lockText: nextText,
          targetHwnd: selection.hwnd,
          label: selection.title || nextText,
        });
        return;
      }
      if (selection.kind === 'screen') {
        void runNativeCapture({
          lockEnabled: false,
          lockKind: 'title',
          lockText: selection.label,
          monitorRect: {
            x: selection.x,
            y: selection.y,
            width: selection.width,
            height: selection.height,
          },
          label: selection.label,
        });
      }
    },
    [onChangeWindowRule, runNativeCapture, windowRule]
  );

  const handleOverlayComplete = useCallback(
    (spots: NativeCapturedSpot[]) => {
      setSnapshot(null);
      setCapturing(false);
      appendCapturedSpots(spots);
    },
    [appendCapturedSpots]
  );

  const handleOverlayCancel = useCallback(() => {
    setSnapshot(null);
    setCapturing(false);
    setNote('Screen capture cancelled.');
  }, []);

  const startCursorPick = () => {
    if (countdown !== null) {
      if (timerRef.current !== null) window.clearInterval(timerRef.current);
      timerRef.current = null;
      setCountdown(null);
      return;
    }
    setNote('Move your cursor over the target spot…');
    let left = 3;
    setCountdown(left);
    timerRef.current = window.setInterval(async () => {
      left -= 1;
      if (left <= 0) {
        if (timerRef.current !== null) window.clearInterval(timerRef.current);
        timerRef.current = null;
        setCountdown(null);
        const pos = await getNativeCursorPos();
        if (pos) {
          onChangePoints([
            ...pointsRef.current,
            makePoint(pos.x, pos.y, defaultButton, defaultClickType),
          ].slice(0, 64));
          setNote(`Picked (${pos.x}, ${pos.y}).`);
        } else {
          setNote('Cursor pick unavailable outside Windows desktop.');
        }
      } else {
        setCountdown(left);
      }
    }, 1000);
  };

  const updatePoint = (id: string, patch: Partial<ClickPoint>) => {
    onChangePoints(points.map((p) => (p.id === id ? {...p, ...patch} : p)));
  };

  const movePoint = (idx: number, delta: number) => {
    const target = idx + delta;
    if (target < 0 || target >= points.length) return;
    const next = points.slice();
    const [item] = next.splice(idx, 1);
    next.splice(target, 0, item);
    onChangePoints(next);
  };

  const removePoint = (id: string) => {
    onChangePoints(points.filter((p) => p.id !== id));
  };

  const handlePadClick = (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const nx = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const ny = Math.max(0, Math.min(1, (e.clientY - rect.top) / rect.height));
    addPoint(nx * PAD_VIRTUAL_W, ny * PAD_VIRTUAL_H);
  };

  return (
    <div className="space-y-3 pt-1">
      {/* Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="text-[11px]" style={{color: 'var(--ex-muted)'}}>
          {points.length} {points.length === 1 ? 'point' : 'points'}
          {driftPx > 0 ? ` · ±${driftPx} px drift` : ' · exact spot'}
        </span>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={capturing}
            onClick={() => void startFreezePick()}
            className="ex-btn-ghost flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[11px] font-medium whitespace-nowrap disabled:opacity-50"
          >
            <Camera className="h-3.5 w-3.5" style={{color: 'var(--ex-accent)'}} aria-hidden="true" />
            {capturing ? 'Capturing…' : 'Freeze & pick 3'}
          </button>
          <button
            type="button"
            disabled={capturing}
            onClick={() => setPickerOpen(true)}
            className="ex-btn-ghost flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[11px] font-medium whitespace-nowrap disabled:opacity-50"
          >
            <LayoutGrid className="h-3.5 w-3.5" aria-hidden="true" />
            Choose source…
          </button>
          {inDesktop && (
            <button
              type="button"
              onClick={startCursorPick}
              className={`ex-btn-ghost flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[11px] font-medium whitespace-nowrap ${
                countdown !== null ? '!border-[var(--ex-accent)] text-[var(--ex-accent)]' : ''
              }`}
            >
              <Crosshair className="h-3.5 w-3.5" aria-hidden="true" />
              {countdown !== null ? `Picking in ${countdown}s` : 'Pick cursor'}
            </button>
          )}
          <button
            type="button"
            onClick={() => addPoint()}
            className="ex-btn-ghost flex h-8 items-center gap-1 rounded-lg px-2.5 text-[11px] font-medium whitespace-nowrap"
          >
            <Plus className="h-3.5 w-3.5" style={{color: 'var(--ex-accent)'}} aria-hidden="true" />
            Add point
          </button>
        </div>
      </div>

      {/* Subtle target monitor hint */}
      <p className="text-[10.5px]" style={{color: 'var(--ex-muted)'}}>
        {inDesktop
          ? lockActive
            ? `Targets monitor with: ${lockText}`
            : 'Targets ExpieTask’s monitor · set Target window lock to follow a specific app'
          : lockActive
            ? `Web snapshot fallback · desktop builds target the monitor with ${lockText}`
            : 'Web snapshot grabs one frozen frame and appends 3 clicked spots'}
      </p>

      {/* Interactive coordinate pad */}
      <div
        role="button"
        tabIndex={0}
        onClick={handlePadClick}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            addPoint();
          }
        }}
        aria-label="Click anywhere on the sequence pad to add a target point"
        className="ex-field relative h-28 w-full cursor-crosshair overflow-hidden rounded-lg select-none"
        style={{
          backgroundImage:
            'radial-gradient(color-mix(in srgb, var(--ex-text) 12%, transparent) 1px, transparent 1px)',
          backgroundSize: '18px 18px',
        }}
      >
        <span
          className="pointer-events-none absolute bottom-1.5 right-2 font-mono text-[9.5px] opacity-60 tabular-nums"
          style={{color: 'var(--ex-muted)'}}
        >
          Tap pad to add · 1920×1080 map
        </span>

        {points.length === 0 && (
          <div className="pointer-events-none flex h-full items-center justify-center text-[11px]" style={{color: 'var(--ex-muted)'}}>
            Click anywhere here to place your first target
          </div>
        )}

        {points.map((pt, i) => {
          const leftPct = Math.max(2, Math.min(98, (pt.x / PAD_VIRTUAL_W) * 100));
          const topPct = Math.max(6, Math.min(94, (pt.y / PAD_VIRTUAL_H) * 100));
          const isActive = activePointIdx === i;
          const ringPx = driftPx > 0 ? Math.max(14, Math.min(48, Math.round(driftPx * 0.72))) : 0;
          return (
            <span
              key={pt.id}
              className="pointer-events-none absolute -translate-x-1/2 -translate-y-1/2"
              style={{left: `${leftPct}%`, top: `${topPct}%`}}
            >
              {ringPx > 0 && (
                <span
                  className="block rounded-full border border-dashed"
                  style={{
                    width: `${ringPx}px`,
                    height: `${ringPx}px`,
                    borderColor: isActive ? 'var(--ex-accent)' : 'var(--ex-muted)',
                    opacity: isActive ? 0.85 : 0.45,
                  }}
                />
              )}
              <span
                className="absolute left-1/2 top-1/2 flex h-5 w-5 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full font-mono text-[10px] font-semibold tabular-nums shadow-sm"
                style={{
                  backgroundColor: isActive ? 'var(--ex-accent)' : 'var(--ex-surface)',
                  color: isActive ? 'var(--ex-accent-ink)' : 'var(--ex-text)',
                  border: '1.5px solid var(--ex-accent)',
                }}
              >
                {i + 1}
              </span>
            </span>
          );
        })}
      </div>

      {/* Point list */}
      {points.length > 0 && (
        <div className="ex-scroll max-h-48 space-y-1.5 overflow-y-auto pr-1">
          {points.map((pt, idx) => {
            const isActive = activePointIdx === idx;
            return (
              <div
                key={pt.id}
                className={`ex-field flex flex-wrap items-center gap-1.5 rounded-lg px-2 py-1.5 sm:flex-nowrap ${
                  isActive ? '!border-[var(--ex-accent)]' : ''
                }`}
              >
                <span
                  className="w-5 shrink-0 font-mono text-[10.5px] font-semibold tabular-nums"
                  style={{color: isActive ? 'var(--ex-accent)' : 'var(--ex-muted)'}}
                >
                  {idx + 1}.
                </span>

                <label className="flex items-center gap-1 text-[10px]" style={{color: 'var(--ex-muted)'}}>
                  <span>X</span>
                  <input
                    type="number"
                    value={pt.x}
                    onChange={(e) => updatePoint(pt.id, {x: Math.round(Number(e.target.value) || 0)})}
                    aria-label={`Point ${idx + 1} X coordinate`}
                    className="no-spin h-7 w-14 rounded-md border border-[var(--ex-divider)] bg-transparent px-1.5 text-right font-mono text-[11px] tabular-nums outline-none"
                    style={{color: 'var(--ex-mono-text)'}}
                  />
                </label>

                <label className="flex items-center gap-1 text-[10px]" style={{color: 'var(--ex-muted)'}}>
                  <span>Y</span>
                  <input
                    type="number"
                    value={pt.y}
                    onChange={(e) => updatePoint(pt.id, {y: Math.round(Number(e.target.value) || 0)})}
                    aria-label={`Point ${idx + 1} Y coordinate`}
                    className="no-spin h-7 w-14 rounded-md border border-[var(--ex-divider)] bg-transparent px-1.5 text-right font-mono text-[11px] tabular-nums outline-none"
                    style={{color: 'var(--ex-mono-text)'}}
                  />
                </label>

                <select
                  value={pt.button}
                  onChange={(e) => updatePoint(pt.id, {button: e.target.value as MouseButton})}
                  aria-label={`Point ${idx + 1} mouse button`}
                  className="ex-select h-7 min-w-[68px] flex-1 rounded-md border border-[var(--ex-divider)] bg-transparent px-1.5 text-[10.5px] outline-none"
                >
                  <option value="left" className="ex-option-dark">Left</option>
                  <option value="right" className="ex-option-dark">Right</option>
                  <option value="middle" className="ex-option-dark">Middle</option>
                  <option value="x1" className="ex-option-dark">X1</option>
                  <option value="x2" className="ex-option-dark">X2</option>
                </select>

                <input
                  type="number"
                  min={0}
                  max={600000}
                  value={pt.delayMs ?? ''}
                  onChange={(e) => {
                    const raw = e.target.value.trim();
                    updatePoint(pt.id, {
                      delayMs: raw === '' ? undefined : Math.max(0, Math.min(600_000, Math.round(Number(raw) || 0))),
                    });
                  }}
                  placeholder="auto"
                  title="Optional delay override in ms (blank uses main interval)"
                  aria-label={`Point ${idx + 1} delay ms`}
                  className="no-spin h-7 w-14 rounded-md border border-[var(--ex-divider)] bg-transparent px-1.5 text-right font-mono text-[10.5px] tabular-nums outline-none placeholder:font-sans placeholder:opacity-55"
                  style={{color: 'var(--ex-mono-text)'}}
                />

                <div className="flex shrink-0 items-center gap-0.5">
                  <button
                    type="button"
                    disabled={idx === 0}
                    onClick={() => movePoint(idx, -1)}
                    aria-label={`Move point ${idx + 1} up`}
                    className="rounded p-1 hover:bg-white/10 disabled:opacity-25"
                  >
                    <ArrowUp className="h-3 w-3" aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    disabled={idx === points.length - 1}
                    onClick={() => movePoint(idx, 1)}
                    aria-label={`Move point ${idx + 1} down`}
                    className="rounded p-1 hover:bg-white/10 disabled:opacity-25"
                  >
                    <ArrowDown className="h-3 w-3" aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    onClick={() => removePoint(pt.id)}
                    aria-label={`Delete point ${idx + 1}`}
                    className="rounded p-1 text-rose-400/80 hover:bg-rose-500/15 hover:text-rose-300"
                  >
                    <Trash2 className="h-3 w-3" aria-hidden="true" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {note && (
        <p className="text-[10.5px]" style={{color: 'var(--ex-muted)'}}>
          {note}
        </p>
      )}

      <WindowSharePickerModal
        open={pickerOpen}
        mode="capture"
        initialTab="window"
        confirmLabel="Freeze & pick 3"
        showBindCheckbox={Boolean(onChangeWindowRule)}
        defaultBindLock={true}
        onClose={() => setPickerOpen(false)}
        onConfirm={handlePickerConfirm}
      />

      {snapshot && (
        <ScreenSpotPickerOverlay
          snapshot={snapshot}
          targetCount={3}
          driftPx={driftPx}
          targetLabel={lockText}
          onComplete={handleOverlayComplete}
          onCancel={handleOverlayCancel}
        />
      )}
    </div>
  );
});

interface CursorDriftSliderProps {
  driftPx: number;
  onChange: (px: number) => void;
}

export const CursorDriftSlider = memo(function CursorDriftSlider({
  driftPx,
  onChange,
}: CursorDriftSliderProps) {
  return (
    <div className="space-y-1.5 pt-1">
      <div className="flex items-center justify-between text-[11px]">
        <span style={{color: 'var(--ex-muted)'}}>Cursor drift radius</span>
        <span className="font-mono tabular-nums" style={{color: 'var(--ex-mono-text)'}}>
          {driftPx === 0 ? 'Off (exact pixel)' : `±${driftPx} px`}
        </span>
      </div>
      <input
        type="range"
        min={0}
        max={50}
        step={1}
        value={driftPx}
        onChange={(e) => onChange(Number(e.target.value))}
        aria-label="Cursor drift radius in pixels"
        className="ex-slider w-full"
      />
    </div>
  );
});

export const LiveClickSequencePanel = memo(function LiveClickSequencePanel(
  props: Omit<ClickSequencePanelProps, 'activePointIdx'> & {runner: LiveRunnerController}
) {
  const {runner, ...rest} = props;
  const {activePointIdx, active} = useLiveRunnerSnapshot(runner);
  return <ClickSequencePanel {...rest} activePointIdx={active ? activePointIdx : null} />;
});
