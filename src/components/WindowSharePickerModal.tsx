import {AppWindow, Camera, Monitor, RefreshCw, X} from 'lucide-react';
import {memo, useCallback, useEffect, useState} from 'react';
import {createPortal} from 'react-dom';
import {
  NativeScreenShareItem,
  NativeWindowShareItem,
  isDesktopApp,
  listNativeShareSources,
} from '../desktop/bridge';
import {FrozenSnapshot, captureBrowserSnapshot} from './ScreenSpotPickerOverlay';

export type SharePickerSelection =
  | {
      kind: 'window';
      hwnd: number;
      title: string;
      exe: string;
      minimized: boolean;
    }
  | {
      kind: 'screen';
      id: string;
      label: string;
      x: number;
      y: number;
      width: number;
      height: number;
    }
  | {
      kind: 'browser-snapshot';
      snapshot: FrozenSnapshot;
    };

type PickerTab = 'window' | 'screen';

interface WindowSharePickerModalProps {
  open: boolean;
  mode: 'lock' | 'capture';
  initialTab?: PickerTab;
  title?: string;
  subtitle?: string;
  confirmLabel?: string;
  showBindCheckbox?: boolean;
  defaultBindLock?: boolean;
  onConfirm: (selection: SharePickerSelection, options: {bindLock: boolean}) => void;
  onClose: () => void;
}

function monogramFor(exe: string, title: string): string {
  const clean = (exe || title || '?').replace(/\.exe$/i, '').trim();
  if (!clean) return '?';
  const words = clean.split(/[\s._-]+/).filter(Boolean);
  if (words.length >= 2) {
    return (words[0][0] + words[1][0]).toUpperCase();
  }
  return clean.slice(0, 2).toUpperCase();
}

function accentForKey(seed: string): string {
  let h = 0;
  for (let i = 0; i < seed.length; i += 1) {
    h = (h * 31 + seed.charCodeAt(i)) | 0;
  }
  const hue = Math.abs(h) % 360;
  return `hsl(${hue} 58% 58%)`;
}

export const WindowSharePickerModal = memo(function WindowSharePickerModal({
  open,
  mode,
  initialTab = 'window',
  title,
  subtitle,
  confirmLabel,
  showBindCheckbox = false,
  defaultBindLock = true,
  onConfirm,
  onClose,
}: WindowSharePickerModalProps) {
  const inDesktop = isDesktopApp();
  const [tab, setTab] = useState<PickerTab>(initialTab);
  const [loading, setLoading] = useState(false);
  const [windows, setWindows] = useState<NativeWindowShareItem[]>([]);
  const [screens, setScreens] = useState<NativeScreenShareItem[]>([]);
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [bindLock, setBindLock] = useState(defaultBindLock);
  const [webSnapshot, setWebSnapshot] = useState<FrozenSnapshot | null>(null);
  const [webCapturing, setWebCapturing] = useState(false);
  const [errorNote, setErrorNote] = useState('');

  const allowScreens = mode === 'capture';
  const activeTab: PickerTab = allowScreens ? tab : 'window';

  const loadDesktopSources = useCallback(async () => {
    if (!inDesktop) return;
    setLoading(true);
    setErrorNote('');
    try {
      const res = await listNativeShareSources();
      setWindows(res.windows);
      setScreens(res.screens);
    } catch {
      setErrorNote('Could not refresh open windows right now.');
    } finally {
      setLoading(false);
    }
  }, [inDesktop]);

  useEffect(() => {
    if (!open) return;
    setTab(allowScreens ? initialTab : 'window');
    setSelectedKey(null);
    setBindLock(defaultBindLock);
    setErrorNote('');
    setWebSnapshot(null);
    if (inDesktop) {
      void loadDesktopSources();
    }
  }, [open, allowScreens, initialTab, defaultBindLock, inDesktop, loadDesktopSources]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [open, onClose]);

  const grabBrowserPreview = async () => {
    if (webCapturing) return;
    setErrorNote('');
    setWebCapturing(true);
    try {
      const out = await captureBrowserSnapshot();
      if (!out.ok) {
        if (out.reason !== 'cancelled') {
          setErrorNote(out.message);
        }
        return;
      }
      setWebSnapshot(out.snapshot);
      setSelectedKey('web:snapshot');
    } finally {
      setWebCapturing(false);
    }
  };

  const resolveSelection = useCallback((): SharePickerSelection | null => {
    if (!selectedKey) return null;
    if (selectedKey === 'web:snapshot' && webSnapshot) {
      return {kind: 'browser-snapshot', snapshot: webSnapshot};
    }
    if (selectedKey.startsWith('win:')) {
      const hwnd = Number(selectedKey.slice(4));
      const item = windows.find((w) => w.hwnd === hwnd);
      if (!item) return null;
      return {
        kind: 'window',
        hwnd: item.hwnd,
        title: item.title,
        exe: item.exe,
        minimized: item.minimized,
      };
    }
    if (selectedKey.startsWith('scr:')) {
      const id = selectedKey.slice(4);
      const item = screens.find((s) => s.id === id);
      if (!item) return null;
      return {
        kind: 'screen',
        id: item.id,
        label: item.label,
        x: item.x,
        y: item.y,
        width: item.width,
        height: item.height,
      };
    }
    return null;
  }, [selectedKey, webSnapshot, windows, screens]);

  const handleConfirm = () => {
    const sel = resolveSelection();
    if (!sel) return;
    onConfirm(sel, {bindLock});
  };

  const confirmDirect = (sel: SharePickerSelection) => {
    onConfirm(sel, {bindLock});
  };

  if (!open || typeof document === 'undefined') return null;

  const modalTitle =
    title || (mode === 'capture' ? 'Choose what to target' : 'Choose a target window');
  const modalSubtitle =
    subtitle ||
    (mode === 'capture'
      ? 'Select an app window to freeze its monitor, or choose an entire screen.'
      : 'Select an open window to lock onto it and halt automatically if it closes.');
  const primaryText =
    confirmLabel || (mode === 'capture' ? 'Freeze & pick 3' : 'Select window');

  const canConfirm = Boolean(resolveSelection());

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label={modalTitle}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      className="fixed inset-0 z-[9998] flex items-center justify-center bg-black/68 p-2.5 backdrop-blur-[2px]"
    >
      <div
        className="flex max-h-[calc(100vh-20px)] w-[min(680px,calc(100vw-20px))] flex-col overflow-hidden rounded-2xl border shadow-2xl"
        style={{
          backgroundColor: 'var(--ex-surface, #1a151c)',
          borderColor: 'var(--ex-border, rgba(255,255,255,0.12))',
          color: 'var(--ex-text, #f1f5f9)',
        }}
      >
        {/* Header */}
        <div className="flex items-start justify-between gap-3 px-5 pt-4 pb-3">
          <div className="min-w-0">
            <h2
              className="ex-display truncate text-[16px] font-semibold leading-snug"
              style={{color: 'var(--ex-title-text, #ffffff)'}}
            >
              {modalTitle}
            </h2>
            <p className="mt-0.5 text-[12px] leading-snug" style={{color: 'var(--ex-muted, #9aa4b2)'}}>
              {modalSubtitle}
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            {inDesktop && (
              <button
                type="button"
                onClick={() => void loadDesktopSources()}
                disabled={loading}
                aria-label="Refresh open windows and screens"
                title="Refresh"
                className="flex h-8 w-8 items-center justify-center rounded-lg transition-colors hover:bg-white/10 disabled:opacity-40"
                style={{color: 'var(--ex-muted)'}}
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} aria-hidden="true" />
              </button>
            )}
            <button
              type="button"
              onClick={onClose}
              aria-label="Close picker"
              className="flex h-8 w-8 items-center justify-center rounded-lg transition-colors hover:bg-white/10"
              style={{color: 'var(--ex-muted)'}}
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          </div>
        </div>

        {/* Underline Tabs — matches Discord/Chrome screen-share modal */}
        <div
          className="grid shrink-0 border-b px-5"
          style={{
            borderColor: 'var(--ex-divider, rgba(255,255,255,0.1))',
            gridTemplateColumns: allowScreens ? '1fr 1fr' : 'auto 1fr',
          }}
          role="tablist"
        >
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'window'}
            onClick={() => {
              setTab('window');
              if (selectedKey?.startsWith('scr:')) setSelectedKey(null);
            }}
            className="relative flex items-center justify-center gap-1.5 px-3 pb-2.5 pt-1 text-[12.5px] font-medium whitespace-nowrap transition-colors"
            style={{
              color:
                activeTab === 'window'
                  ? 'var(--ex-title-text, #ffffff)'
                  : 'var(--ex-muted, #9aa4b2)',
            }}
          >
            <AppWindow className="h-3.5 w-3.5" aria-hidden="true" />
            Window
            {inDesktop && (
              <span className="font-mono text-[10.5px] opacity-65 tabular-nums">
                {windows.length}
              </span>
            )}
            {activeTab === 'window' && (
              <span
                className="absolute right-0 bottom-0 left-0 h-[2px] rounded-full"
                style={{backgroundColor: 'var(--ex-accent)'}}
              />
            )}
          </button>

          {allowScreens ? (
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === 'screen'}
              onClick={() => {
                setTab('screen');
                if (selectedKey?.startsWith('win:')) setSelectedKey(null);
              }}
              className="relative flex items-center justify-center gap-1.5 px-3 pb-2.5 pt-1 text-[12.5px] font-medium whitespace-nowrap transition-colors"
              style={{
                color:
                  activeTab === 'screen'
                    ? 'var(--ex-title-text, #ffffff)'
                    : 'var(--ex-muted, #9aa4b2)',
              }}
            >
              <Monitor className="h-3.5 w-3.5" aria-hidden="true" />
              Entire Screen
              {inDesktop && (
                <span className="font-mono text-[10.5px] opacity-65 tabular-nums">
                  {screens.length}
                </span>
              )}
              {activeTab === 'screen' && (
                <span
                  className="absolute right-0 bottom-0 left-0 h-[2px] rounded-full"
                  style={{backgroundColor: 'var(--ex-accent)'}}
                />
              )}
            </button>
          ) : (
            <div />
          )}
        </div>

        {/* Scrollable Card Grid Body */}
        <div
          className="ex-scroll min-h-[210px] flex-1 overflow-y-auto px-5 py-4"
          style={{backgroundColor: 'color-mix(in srgb, #000 18%, transparent)'}}
        >
          {inDesktop ? (
            loading && windows.length === 0 && screens.length === 0 ? (
              <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2 md:grid-cols-3">
                {[0, 1, 2, 3, 4, 5].map((i) => (
                  <div key={i} className="space-y-2">
                    <div
                      className="aspect-video w-full animate-pulse rounded-lg border"
                      style={{
                        backgroundColor: 'rgba(255,255,255,0.05)',
                        borderColor: 'var(--ex-divider, rgba(255,255,255,0.08))',
                      }}
                    />
                    <div
                      className="h-3 w-3/4 animate-pulse rounded"
                      style={{backgroundColor: 'rgba(255,255,255,0.07)'}}
                    />
                  </div>
                ))}
              </div>
            ) : activeTab === 'window' ? (
              windows.length === 0 ? (
                <div className="flex h-48 flex-col items-center justify-center gap-2 text-center">
                  <AppWindow className="h-7 w-7 opacity-40" style={{color: 'var(--ex-muted)'}} aria-hidden="true" />
                  <p className="text-[12.5px]" style={{color: 'var(--ex-muted)'}}>
                    No open app windows detected.
                  </p>
                  <button
                    type="button"
                    onClick={() => void loadDesktopSources()}
                    className="ex-btn-ghost mt-1 flex h-8 items-center gap-1.5 rounded-lg px-3 text-[11.5px] font-medium whitespace-nowrap"
                  >
                    <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                    Refresh
                  </button>
                </div>
              ) : (
                <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2 md:grid-cols-3">
                  {windows.map((win) => {
                    const key = `win:${win.hwnd}`;
                    const selected = selectedKey === key;
                    const mono = monogramFor(win.exe, win.title);
                    const dotColor = accentForKey(win.exe || win.title);
                    return (
                      <button
                        key={win.hwnd}
                        type="button"
                        onClick={() => setSelectedKey(key)}
                        onDoubleClick={() =>
                          confirmDirect({
                            kind: 'window',
                            hwnd: win.hwnd,
                            title: win.title,
                            exe: win.exe,
                            minimized: win.minimized,
                          })
                        }
                        aria-pressed={selected}
                        className="group flex flex-col gap-1.5 rounded-xl p-1.5 text-left transition-colors focus:outline-none"
                        style={{
                          backgroundColor: selected
                            ? 'color-mix(in srgb, var(--ex-accent) 12%, transparent)'
                            : 'transparent',
                        }}
                      >
                        <div
                          className="relative aspect-video w-full overflow-hidden rounded-lg border transition-all"
                          style={{
                            backgroundColor: '#111318',
                            borderColor: selected
                              ? 'var(--ex-accent)'
                              : 'var(--ex-divider, rgba(255,255,255,0.12))',
                            boxShadow: selected
                              ? '0 0 0 2px color-mix(in srgb, var(--ex-accent) 55%, transparent)'
                              : 'none',
                          }}
                        >
                          {win.thumbDataUrl && !win.minimized ? (
                            <img
                              src={win.thumbDataUrl}
                              alt={win.title || win.exe}
                              draggable={false}
                              className="h-full w-full object-contain"
                            />
                          ) : (
                            <div className="flex h-full w-full flex-col items-center justify-center gap-1.5">
                              <span
                                className="flex h-9 w-9 items-center justify-center rounded-lg font-mono text-[12px] font-bold text-white"
                                style={{backgroundColor: dotColor}}
                              >
                                {mono}
                              </span>
                              <span className="text-[10.5px]" style={{color: 'var(--ex-muted)'}}>
                                {win.minimized ? 'Minimized' : 'No preview'}
                              </span>
                            </div>
                          )}
                        </div>

                        <div className="flex min-w-0 items-center gap-1.5 px-0.5">
                          <span
                            className="flex h-4 w-4 shrink-0 items-center justify-center rounded-[4px] font-mono text-[8.5px] font-bold text-white"
                            style={{backgroundColor: dotColor}}
                            aria-hidden="true"
                          >
                            {mono.slice(0, 1)}
                          </span>
                          <span
                            className="min-w-0 flex-1 truncate text-[11.5px] font-medium"
                            style={{
                              color: selected
                                ? 'var(--ex-title-text, #ffffff)'
                                : 'var(--ex-text, #e2e8f0)',
                            }}
                            title={win.title || win.exe}
                          >
                            {win.title || win.exe}
                          </span>
                        </div>

                        {(win.exe || win.width > 0) && (
                          <div
                            className="flex items-center justify-between gap-2 px-0.5 pl-6 font-mono text-[10px] tabular-nums"
                            style={{color: 'var(--ex-muted, #94a3b8)'}}
                          >
                            <span className="truncate">{win.exe || 'window'}</span>
                            {win.minimized ? (
                              <span className="shrink-0 font-sans">Minimized</span>
                            ) : win.width > 0 && win.height > 0 ? (
                              <span className="shrink-0">
                                {win.width}×{win.height}
                              </span>
                            ) : null}
                          </div>
                        )}
                      </button>
                    );
                  })}
                </div>
              )
            ) : screens.length === 0 ? (
              <div className="flex h-48 flex-col items-center justify-center gap-2 text-center">
                <Monitor className="h-7 w-7 opacity-40" style={{color: 'var(--ex-muted)'}} aria-hidden="true" />
                <p className="text-[12.5px]" style={{color: 'var(--ex-muted)'}}>
                  No displays detected.
                </p>
              </div>
            ) : (
              <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2 md:grid-cols-3">
                {screens.map((scr) => {
                  const key = `scr:${scr.id}`;
                  const selected = selectedKey === key;
                  return (
                    <button
                      key={scr.id}
                      type="button"
                      onClick={() => setSelectedKey(key)}
                      onDoubleClick={() =>
                        confirmDirect({
                          kind: 'screen',
                          id: scr.id,
                          label: scr.label,
                          x: scr.x,
                          y: scr.y,
                          width: scr.width,
                          height: scr.height,
                        })
                      }
                      aria-pressed={selected}
                      className="group flex flex-col gap-1.5 rounded-xl p-1.5 text-left transition-colors focus:outline-none"
                      style={{
                        backgroundColor: selected
                          ? 'color-mix(in srgb, var(--ex-accent) 12%, transparent)'
                          : 'transparent',
                      }}
                    >
                      <div
                        className="relative aspect-video w-full overflow-hidden rounded-lg border transition-all"
                        style={{
                          backgroundColor: '#111318',
                          borderColor: selected
                            ? 'var(--ex-accent)'
                            : 'var(--ex-divider, rgba(255,255,255,0.12))',
                          boxShadow: selected
                            ? '0 0 0 2px color-mix(in srgb, var(--ex-accent) 55%, transparent)'
                            : 'none',
                        }}
                      >
                        {scr.thumbDataUrl ? (
                          <img
                            src={scr.thumbDataUrl}
                            alt={scr.label}
                            draggable={false}
                            className="h-full w-full object-contain"
                          />
                        ) : (
                          <div className="flex h-full w-full items-center justify-center">
                            <Monitor className="h-7 w-7 opacity-50" style={{color: 'var(--ex-muted)'}} aria-hidden="true" />
                          </div>
                        )}
                      </div>

                      <div className="flex min-w-0 items-center gap-1.5 px-0.5">
                        <Monitor className="h-3.5 w-3.5 shrink-0" style={{color: 'var(--ex-accent)'}} aria-hidden="true" />
                        <span
                          className="min-w-0 flex-1 truncate text-[11.5px] font-medium"
                          style={{
                            color: selected
                              ? 'var(--ex-title-text, #ffffff)'
                              : 'var(--ex-text, #e2e8f0)',
                          }}
                        >
                          {scr.label}
                          {scr.isPrimary ? ' · Primary' : ''}
                        </span>
                      </div>

                      <span
                        className="px-0.5 pl-5 font-mono text-[10px] tabular-nums"
                        style={{color: 'var(--ex-muted, #94a3b8)'}}
                      >
                        {scr.width}×{scr.height}
                      </span>
                    </button>
                  );
                })}
              </div>
            )
          ) : (
            /* Web Preview — real browser capture flow (no mock windows) */
            <div className="flex flex-col items-center justify-center gap-4 py-4">
              {webSnapshot ? (
                <button
                  type="button"
                  onClick={() => setSelectedKey('web:snapshot')}
                  onDoubleClick={() =>
                    confirmDirect({kind: 'browser-snapshot', snapshot: webSnapshot})
                  }
                  aria-pressed={selectedKey === 'web:snapshot'}
                  className="flex w-full max-w-[300px] flex-col gap-2 rounded-xl p-2 text-left transition-colors focus:outline-none"
                  style={{
                    backgroundColor:
                      selectedKey === 'web:snapshot'
                        ? 'color-mix(in srgb, var(--ex-accent) 12%, transparent)'
                        : 'transparent',
                  }}
                >
                  <div
                    className="aspect-video w-full overflow-hidden rounded-lg border"
                    style={{
                      backgroundColor: '#111318',
                      borderColor:
                        selectedKey === 'web:snapshot'
                          ? 'var(--ex-accent)'
                          : 'var(--ex-divider, rgba(255,255,255,0.12))',
                      boxShadow:
                        selectedKey === 'web:snapshot'
                          ? '0 0 0 2px color-mix(in srgb, var(--ex-accent) 55%, transparent)'
                          : 'none',
                    }}
                  >
                    <img
                      src={webSnapshot.dataUrl}
                      alt="Captured preview frame"
                      draggable={false}
                      className="h-full w-full object-contain"
                    />
                  </div>
                  <div className="flex items-center justify-between gap-2 px-0.5">
                    <span className="truncate text-[12px] font-medium" style={{color: 'var(--ex-title-text)'}}>
                      Frozen browser snapshot
                    </span>
                    <span className="font-mono text-[10.5px] tabular-nums" style={{color: 'var(--ex-muted)'}}>
                      {webSnapshot.width}×{webSnapshot.height}
                    </span>
                  </div>
                </button>
              ) : (
                <div className="flex max-w-md flex-col items-center gap-3 py-6 text-center">
                  <div
                    className="flex h-12 w-12 items-center justify-center rounded-xl border"
                    style={{
                      borderColor: 'var(--ex-divider, rgba(255,255,255,0.12))',
                      backgroundColor: 'rgba(255,255,255,0.04)',
                    }}
                  >
                    {activeTab === 'screen' ? (
                      <Monitor className="h-5 w-5" style={{color: 'var(--ex-accent)'}} aria-hidden="true" />
                    ) : (
                      <AppWindow className="h-5 w-5" style={{color: 'var(--ex-accent)'}} aria-hidden="true" />
                    )}
                  </div>
                  <div className="space-y-1">
                    <p className="text-[13px] font-medium" style={{color: 'var(--ex-title-text)'}}>
                      {mode === 'capture'
                        ? 'Live window thumbnails run in the Windows desktop app'
                        : 'Window thumbnails run in the Windows desktop app'}
                    </p>
                    <p className="text-[11.5px] leading-relaxed" style={{color: 'var(--ex-muted)'}}>
                      {mode === 'capture'
                        ? 'In browser preview, use your browser’s window/screen chooser to grab one real frozen frame and pick 3 spots.'
                        : 'In browser preview, type a window title or .exe name directly in Target window lock — it saves with your profile and exports to AHK v2.'}
                    </p>
                  </div>
                  {mode === 'capture' && (
                    <button
                      type="button"
                      disabled={webCapturing}
                      onClick={() => void grabBrowserPreview()}
                      className="ex-btn-ghost flex h-9 items-center gap-2 rounded-lg px-3.5 text-[12px] font-medium whitespace-nowrap disabled:opacity-50"
                    >
                      <Camera className="h-3.5 w-3.5" style={{color: 'var(--ex-accent)'}} aria-hidden="true" />
                      {webCapturing ? 'Opening chooser…' : 'Capture live preview'}
                    </button>
                  )}
                </div>
              )}

              {mode === 'capture' && webSnapshot && (
                <button
                  type="button"
                  disabled={webCapturing}
                  onClick={() => void grabBrowserPreview()}
                  className="ex-btn-ghost flex h-8 items-center gap-1.5 rounded-lg px-3 text-[11.5px] font-medium whitespace-nowrap disabled:opacity-50"
                >
                  <RefreshCw className={`h-3 w-3 ${webCapturing ? 'animate-spin' : ''}`} aria-hidden="true" />
                  Recapture preview
                </button>
              )}
            </div>
          )}

          {errorNote && (
            <p className="mt-3 text-center text-[11.5px] text-rose-300">{errorNote}</p>
          )}
        </div>

        {/* Footer */}
        <div
          className="flex flex-wrap items-center justify-between gap-3 border-t px-5 py-3.5"
          style={{borderColor: 'var(--ex-divider, rgba(255,255,255,0.1))'}}
        >
          <div className="min-w-0 flex-1 text-[11.5px]" style={{color: 'var(--ex-muted, #94a3b8)'}}>
            {showBindCheckbox && (inDesktop || !webSnapshot) ? (
              <label className="inline-flex cursor-pointer items-center gap-2 whitespace-nowrap">
                <input
                  type="checkbox"
                  checked={bindLock}
                  onChange={(e) => setBindLock(e.target.checked)}
                  className="h-3.5 w-3.5 accent-[var(--ex-accent)]"
                />
                <span>Also set as Target window lock</span>
              </label>
            ) : (
              <span className="truncate">
                {inDesktop ? 'Double-click a card to select immediately' : 'Uses your real browser screen chooser'}
              </span>
            )}
          </div>

          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              disabled={!canConfirm}
              onClick={handleConfirm}
              className="ex-accent-btn h-9 rounded-full px-5 text-[12.5px] font-semibold whitespace-nowrap transition-opacity disabled:cursor-not-allowed disabled:opacity-35"
            >
              {primaryText}
            </button>
            <button
              type="button"
              onClick={onClose}
              className="ex-btn-ghost h-9 rounded-full px-4 text-[12.5px] font-medium whitespace-nowrap"
            >
              Cancel
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body
  );
});
