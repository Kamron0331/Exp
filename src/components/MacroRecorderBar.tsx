import {Circle, Square} from 'lucide-react';
import {memo, useEffect, useRef, useState} from 'react';
import {
  isDesktopApp,
  pollNativeRecorder,
  startNativeRecorder,
  stopNativeRecorder,
} from '../desktop/bridge';
import {MacroStep} from '../types/spammer';

interface MacroRecorderBarProps {
  onCommitSteps: (steps: MacroStep[], mode: 'replace' | 'append') => void;
}

function makeRecordedId(i: number): string {
  return `rec-${Date.now().toString(36)}-${i}-${Math.random().toString(36).slice(2, 5)}`;
}

function trimDelay(ms: number, capLong: boolean): number {
  const clean = Math.max(30, Math.round(ms));
  return capLong ? Math.min(2000, clean) : Math.min(600_000, clean);
}

function normalizeBrowserKey(e: React.KeyboardEvent): string {
  if (e.key === ' ') return 'Space';
  if (e.key === 'Escape') return 'Escape';
  if (e.key === 'Control') return 'Ctrl';
  if (e.key === 'Meta') return 'LWin';
  if (e.key.length === 1) return e.key.toLowerCase();
  return e.key;
}

export const MacroRecorderBar = memo(function MacroRecorderBar({
  onCommitSteps,
}: MacroRecorderBarProps) {
  const inDesktop = isDesktopApp();
  const [recording, setRecording] = useState(false);
  const [captureClicks, setCaptureClicks] = useState(true);
  const [captureKeys, setCaptureKeys] = useState(true);
  const [trimLongPauses, setTrimLongPauses] = useState(true);
  const [elapsedMs, setElapsedMs] = useState(0);
  const [pendingSteps, setPendingSteps] = useState<MacroStep[] | null>(null);
  const [capturedCount, setCapturedCount] = useState(0);
  const [note, setNote] = useState('');

  const startedAtRef = useRef(0);
  const lastEventAtRef = useRef(0);
  const webStepsRef = useRef<MacroStep[]>([]);
  const tickRef = useRef<number | null>(null);
  const padRef = useRef<HTMLDivElement>(null);

  const clearTimer = () => {
    if (tickRef.current !== null) {
      window.clearInterval(tickRef.current);
      tickRef.current = null;
    }
  };

  useEffect(() => {
    return () => {
      clearTimer();
    };
  }, []);

  const finishRecording = async () => {
    clearTimer();
    setRecording(false);
    if (inDesktop) {
      const res = await stopNativeRecorder();
      const events = res?.events || [];
      if (events.length === 0) {
        setPendingSteps(null);
        setCapturedCount(0);
        setNote('No clicks or keys were captured.');
        return;
      }
      const mapped: MacroStep[] = events.slice(0, 200).map((ev, i) => ({
        id: makeRecordedId(i),
        kind: ev.kind,
        value: ev.value,
        x: ev.kind === 'click' ? ev.x : undefined,
        y: ev.kind === 'click' ? ev.y : undefined,
        delayMs: trimDelay(ev.delayMs, trimLongPauses),
      }));
      setPendingSteps(mapped);
      setCapturedCount(mapped.length);
      setNote(`Captured ${mapped.length} steps. Replace or append below.`);
      return;
    }

    const webSteps = webStepsRef.current.slice(0, 200);
    if (webSteps.length === 0) {
      setPendingSteps(null);
      setCapturedCount(0);
      setNote('Click or press keys inside the capture pad while recording.');
      return;
    }
    setPendingSteps(webSteps);
    setCapturedCount(webSteps.length);
    setNote(`Captured ${webSteps.length} steps from the pad.`);
  };

  const startRecording = async () => {
    if (!captureClicks && !captureKeys) {
      setNote('Enable clicks or keys before recording.');
      return;
    }
    setPendingSteps(null);
    setCapturedCount(0);
    setElapsedMs(0);
    setNote('');

    if (inDesktop) {
      const ok = await startNativeRecorder({
        captureClicks,
        captureKeys,
        stopVk: 0x77, // F8
      });
      if (!ok) {
        setNote('Could not start Windows recorder.');
        return;
      }
      startedAtRef.current = performance.now();
      setRecording(true);
      setNote('Recording globally… press F8 or Stop to finish.');
      tickRef.current = window.setInterval(async () => {
        const st = await pollNativeRecorder();
        if (!st) return;
        setElapsedMs(st.elapsedMs);
        setCapturedCount(st.events.length);
        if (!st.recording) {
          clearTimer();
          setRecording(false);
          if (st.events.length === 0) {
            setNote('No clicks or keys were captured.');
          } else {
            const mapped: MacroStep[] = st.events.slice(0, 200).map((ev, i) => ({
              id: makeRecordedId(i),
              kind: ev.kind,
              value: ev.value,
              x: ev.kind === 'click' ? ev.x : undefined,
              y: ev.kind === 'click' ? ev.y : undefined,
              delayMs: trimDelay(ev.delayMs, trimLongPauses),
            }));
            setPendingSteps(mapped);
            setNote(`Captured ${mapped.length} steps. Replace or append below.`);
          }
        }
      }, 180);
      return;
    }

    webStepsRef.current = [];
    startedAtRef.current = performance.now();
    lastEventAtRef.current = startedAtRef.current;
    setRecording(true);
    setNote('Pad active — click or press keys inside the area below.');
    tickRef.current = window.setInterval(() => {
      setElapsedMs(Math.round(performance.now() - startedAtRef.current));
    }, 150);
    window.setTimeout(() => padRef.current?.focus(), 20);
  };

  const pushWebStep = (kind: 'click' | 'key', value: string, x?: number, y?: number) => {
    if (!recording || webStepsRef.current.length >= 200) return;
    const now = performance.now();
    const delayMs = trimDelay(now - lastEventAtRef.current, trimLongPauses);
    lastEventAtRef.current = now;
    webStepsRef.current.push({
      id: makeRecordedId(webStepsRef.current.length),
      kind,
      value,
      x,
      y,
      delayMs,
    });
    setCapturedCount(webStepsRef.current.length);
  };

  const handlePadMouseDown = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!captureClicks) return;
    e.preventDefault();
    padRef.current?.focus();
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.round(Math.max(0, Math.min(1920, ((e.clientX - rect.left) / Math.max(1, rect.width)) * 1920)));
    const y = Math.round(Math.max(0, Math.min(1080, ((e.clientY - rect.top) / Math.max(1, rect.height)) * 1080)));
    const btn = e.button === 2 ? 'right' : e.button === 1 ? 'middle' : 'left';
    pushWebStep('click', btn, x, y);
  };

  const handlePadKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key === 'F8') {
      e.preventDefault();
      void finishRecording();
      return;
    }
    if (!captureKeys || e.repeat) return;
    e.preventDefault();
    pushWebStep('key', normalizeBrowserKey(e));
  };

  const commit = (mode: 'replace' | 'append') => {
    if (!pendingSteps || pendingSteps.length === 0) return;
    onCommitSteps(pendingSteps, mode);
    setPendingSteps(null);
    setNote(mode === 'replace' ? 'Replaced macro steps with recording.' : 'Appended recording to macro steps.');
  };

  return (
    <div className="ex-divider-b space-y-2.5 pb-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => (recording ? void finishRecording() : void startRecording())}
            className={`flex h-8 items-center gap-1.5 rounded-lg px-3 text-[11.5px] font-semibold whitespace-nowrap transition-colors ${
              recording
                ? 'bg-rose-500 text-white hover:bg-rose-400'
                : 'ex-btn-ghost'
            }`}
          >
            {recording ? (
              <Square className="h-3 w-3 fill-current" aria-hidden="true" />
            ) : (
              <Circle className="h-3 w-3 fill-rose-400 text-rose-400" aria-hidden="true" />
            )}
            <span>{recording ? 'Stop recording' : inDesktop ? 'Record (F8)' : 'Record macro'}</span>
          </button>

          {recording && (
            <span className="font-mono text-[11px] tabular-nums" style={{color: 'var(--ex-mono-text)'}}>
              {capturedCount} steps · {(elapsedMs / 1000).toFixed(1)}s
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-3 text-[11px]" style={{color: 'var(--ex-muted)'}}>
          <label className="flex cursor-pointer items-center gap-1.5 whitespace-nowrap">
            <input
              type="checkbox"
              checked={captureClicks}
              disabled={recording}
              onChange={(e) => setCaptureClicks(e.target.checked)}
              className="accent-[var(--ex-accent)]"
            />
            Clicks
          </label>
          <label className="flex cursor-pointer items-center gap-1.5 whitespace-nowrap">
            <input
              type="checkbox"
              checked={captureKeys}
              disabled={recording}
              onChange={(e) => setCaptureKeys(e.target.checked)}
              className="accent-[var(--ex-accent)]"
            />
            Keys
          </label>
          <label className="flex cursor-pointer items-center gap-1.5 whitespace-nowrap">
            <input
              type="checkbox"
              checked={trimLongPauses}
              disabled={recording}
              onChange={(e) => setTrimLongPauses(e.target.checked)}
              className="accent-[var(--ex-accent)]"
            />
            Cap pauses &gt;2s
          </label>
        </div>
      </div>

      {/* Browser capture pad */}
      {!inDesktop && recording && (
        <div
          ref={padRef}
          tabIndex={0}
          onMouseDown={handlePadMouseDown}
          onContextMenu={(e) => e.preventDefault()}
          onKeyDown={handlePadKeyDown}
          className="ex-field flex h-20 w-full flex-col items-center justify-center rounded-lg border-dashed text-center outline-none focus:ring-2 focus:ring-[var(--ex-focus-ring)]"
        >
          <span className="text-[11.5px] font-medium" style={{color: 'var(--ex-title-text)'}}>
            Click here or press keys to capture steps
          </span>
          <span className="font-mono text-[10px] tabular-nums" style={{color: 'var(--ex-muted)'}}>
            {capturedCount} captured · press F8 or Stop recording when done
          </span>
        </div>
      )}

      {/* Review bar after stop */}
      {pendingSteps && pendingSteps.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
          <span className="text-[11px]" style={{color: 'var(--ex-title-text)'}}>
            Ready to insert {pendingSteps.length} recorded {pendingSteps.length === 1 ? 'step' : 'steps'}
          </span>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => commit('append')}
              className="ex-btn-ghost h-7 rounded-md px-2.5 text-[11px] font-medium whitespace-nowrap"
            >
              Append
            </button>
            <button
              type="button"
              onClick={() => commit('replace')}
              className="ex-accent-btn h-7 rounded-md px-2.5 text-[11px] font-semibold whitespace-nowrap"
            >
              Replace steps
            </button>
            <button
              type="button"
              onClick={() => {
                setPendingSteps(null);
                setNote('Discarded recording.');
              }}
              className="h-7 px-2 text-[11px] opacity-70 hover:opacity-100 whitespace-nowrap"
              style={{color: 'var(--ex-muted)'}}
            >
              Discard
            </button>
          </div>
        </div>
      )}

      {note && !pendingSteps && (
        <p className="text-[10.5px]" style={{color: 'var(--ex-muted)'}}>
          {note}
        </p>
      )}
    </div>
  );
});
