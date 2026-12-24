import {AppWindow, Crosshair, LayoutGrid, RefreshCw} from 'lucide-react';
import {memo, useEffect, useRef, useState} from 'react';
import {
  NativeWindowInfo,
  getNativeForegroundWindow,
  isDesktopApp,
  listNativeOpenWindows,
} from '../desktop/bridge';
import {DEFAULT_WINDOW_RULE, SpammerConfig, WindowMatchKind, WindowRule} from '../types/spammer';
import {SharePickerSelection, WindowSharePickerModal} from './WindowSharePickerModal';

interface WindowLockPanelProps {
  config: SpammerConfig;
  profileName: string;
  onPatch: (patch: Partial<SpammerConfig>) => void;
}

export const WindowLockPanel = memo(function WindowLockPanel({
  config,
  profileName,
  onPatch,
}: WindowLockPanelProps) {
  const inDesktop = isDesktopApp();
  const rule: WindowRule = {...DEFAULT_WINDOW_RULE, ...(config.windowRule || {})};
  const [windows, setWindows] = useState<NativeWindowInfo[]>([]);
  const [countdown, setCountdown] = useState<number | null>(null);
  const [note, setNote] = useState('');
  const [pickerOpen, setPickerOpen] = useState(false);
  const timerRef = useRef<number | null>(null);

  const patchRule = (rp: Partial<WindowRule>) => {
    onPatch({windowRule: {...rule, ...rp}});
  };

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearInterval(timerRef.current);
    };
  }, []);

  const refreshWindows = async () => {
    if (!inDesktop) return;
    const list = await listNativeOpenWindows();
    setWindows(list);
    setNote(list.length > 0 ? `Found ${list.length} open windows.` : 'No titled windows found.');
  };

  const pickActiveWindow = () => {
    if (countdown !== null) {
      if (timerRef.current !== null) window.clearInterval(timerRef.current);
      timerRef.current = null;
      setCountdown(null);
      return;
    }
    setNote('Focus your target app or game window…');
    let left = 3;
    setCountdown(left);
    timerRef.current = window.setInterval(async () => {
      left -= 1;
      if (left <= 0) {
        if (timerRef.current !== null) window.clearInterval(timerRef.current);
        timerRef.current = null;
        setCountdown(null);
        const fg = await getNativeForegroundWindow();
        if (fg && (fg.title || fg.exe)) {
          const val = rule.matchKind === 'exe' ? fg.exe || fg.title : fg.title || fg.exe;
          patchRule({enabled: true, matchText: val});
          setNote(`Bound to "${val}".`);
        } else {
          setNote('Could not detect active window.');
        }
      } else {
        setCountdown(left);
      }
    }, 1000);
  };

  return (
    <div className="ex-divider-t space-y-3 pt-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <AppWindow className="h-3.5 w-3.5" style={{color: 'var(--ex-accent)'}} aria-hidden="true" />
          <span className="text-[12px] font-semibold" style={{color: 'var(--ex-title-text)'}}>
            Target window lock &amp; auto-switch
          </span>
        </div>
        <label className="flex cursor-pointer items-center gap-2 text-[11px]" style={{color: 'var(--ex-muted)'}}>
          <span>{rule.enabled ? 'Enabled' : 'Off'}</span>
          <input
            type="checkbox"
            checked={rule.enabled}
            onChange={(e) => patchRule({enabled: e.target.checked})}
            className="h-3.5 w-3.5 accent-[var(--ex-accent)]"
          />
        </label>
      </div>

      {rule.enabled && (
        <div className="space-y-3">
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-[132px_1fr]">
            <select
              value={rule.matchKind}
              onChange={(e) => patchRule({matchKind: e.target.value as WindowMatchKind})}
              aria-label="Window match mode"
              className="ex-field ex-select h-9 rounded-lg px-2.5 text-[11.5px] outline-none"
            >
              <option value="title" className="ex-option-dark">Title contains</option>
              <option value="exe" className="ex-option-dark">Process (.exe)</option>
            </select>

            <input
              type="text"
              value={rule.matchText}
              onChange={(e) => patchRule({matchText: e.target.value})}
              placeholder={rule.matchKind === 'exe' ? 'e.g. notepad.exe or RobloxPlayerBeta.exe' : 'e.g. Roblox, Notepad, Minecraft'}
              aria-label="Target window match text"
              className="ex-field h-9 rounded-lg px-3 font-mono text-[11.5px] outline-none placeholder:font-sans placeholder:opacity-55"
              style={{color: 'var(--ex-mono-text)'}}
            />
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => setPickerOpen(true)}
              className="ex-btn-ghost flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[11px] font-medium whitespace-nowrap"
            >
              <LayoutGrid className="h-3.5 w-3.5" style={{color: 'var(--ex-accent)'}} aria-hidden="true" />
              Choose window…
            </button>

            {inDesktop && (
              <>
                <button
                  type="button"
                  onClick={pickActiveWindow}
                  className={`ex-btn-ghost flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[11px] font-medium whitespace-nowrap ${
                    countdown !== null ? '!border-[var(--ex-accent)] text-[var(--ex-accent)]' : ''
                  }`}
                >
                  <Crosshair className="h-3.5 w-3.5" aria-hidden="true" />
                  {countdown !== null ? `Picking in ${countdown}s` : 'Pick active window'}
                </button>
                <button
                  type="button"
                  onClick={() => void refreshWindows()}
                  className="ex-btn-ghost flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[11px] font-medium whitespace-nowrap"
                >
                  <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                  List open windows
                </button>
                {windows.length > 0 && (
                  <select
                    defaultValue=""
                    onChange={(e) => {
                      const hit = windows.find((w) => String(w.hwnd) === e.target.value);
                      if (!hit) return;
                      const val = rule.matchKind === 'exe' ? hit.exe || hit.title : hit.title || hit.exe;
                      patchRule({matchText: val});
                      setNote(`Bound to "${val}".`);
                    }}
                    aria-label="Choose open window"
                    className="ex-field ex-select h-8 max-w-[220px] flex-1 rounded-lg px-2 text-[11px] outline-none"
                  >
                    <option value="" className="ex-option-dark">Select open window…</option>
                    {windows.map((w) => (
                      <option key={w.hwnd} value={w.hwnd} className="ex-option-dark">
                        {rule.matchKind === 'exe' ? `${w.exe || 'unknown'} — ${w.title}` : w.title || w.exe}
                      </option>
                    ))}
                  </select>
                )}
              </>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-x-5 gap-y-2 text-[11.5px]" style={{color: 'var(--ex-text)'}}>
            <label className="flex cursor-pointer items-center gap-2 whitespace-nowrap">
              <input
                type="checkbox"
                checked={rule.lockWhileRunning}
                onChange={(e) => patchRule({lockWhileRunning: e.target.checked})}
                className="h-3.5 w-3.5 accent-[var(--ex-accent)]"
              />
              Pause clicking when unfocused
            </label>
            <label className="flex cursor-pointer items-center gap-2 whitespace-nowrap">
              <input
                type="checkbox"
                checked={rule.stopIfClosed ?? true}
                onChange={(e) => patchRule({stopIfClosed: e.target.checked})}
                className="h-3.5 w-3.5 accent-[var(--ex-accent)]"
              />
              Stop completely if target closes
            </label>
            <label className="flex cursor-pointer items-center gap-2 whitespace-nowrap">
              <input
                type="checkbox"
                checked={rule.autoSwitch}
                onChange={(e) => patchRule({autoSwitch: e.target.checked})}
                className="h-3.5 w-3.5 accent-[var(--ex-accent)]"
              />
              Auto-switch to &ldquo;{profileName}&rdquo; on focus
            </label>
          </div>

          <p className="text-[10.5px]" style={{color: 'var(--ex-muted)'}}>
            {note ||
              (inDesktop
                ? 'Also directs Freeze & pick 3 to this app’s monitor, halts on close, and exports WinActive/WinExist guards to AHK v2.'
                : 'Rules persist with this profile, direct Freeze & pick 3 on Windows desktop, and export WinActive/WinExist guards to AHK v2.')}
          </p>
        </div>
      )}
      <WindowSharePickerModal
        open={pickerOpen}
        mode="lock"
        initialTab="window"
        confirmLabel="Select window"
        onClose={() => setPickerOpen(false)}
        onConfirm={(selection: SharePickerSelection) => {
          setPickerOpen(false);
          if (selection.kind !== 'window') return;
          const val =
            rule.matchKind === 'exe'
              ? selection.exe || selection.title
              : selection.title || selection.exe;
          patchRule({enabled: true, matchText: val});
          setNote(`Bound to "${val}".`);
        }}
      />
    </div>
  );
});
