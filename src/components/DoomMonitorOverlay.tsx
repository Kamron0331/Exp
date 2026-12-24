import {memo, useCallback, useEffect, useRef, useState} from 'react';
import {createPortal} from 'react-dom';

const JSDOS_BASE = 'https://v8.js-dos.com/latest';
const JSDOS_CSS_URL = `${JSDOS_BASE}/js-dos.css`;
const JSDOS_JS_URL = `${JSDOS_BASE}/js-dos.js`;
const JSDOS_EMULATORS_PREFIX = `${JSDOS_BASE}/emulators/`;
const DOOM_BUNDLE_URL = 'https://v8.js-dos.com/bundles/doom.jsdos';

interface DosProps {
  stop?: () => Promise<void> | void;
  setVolume?: (volume: number) => void;
}

interface DosOptions {
  url: string;
  autoStart?: boolean;
  kiosk?: boolean;
  noCloud?: boolean;
  backendLocked?: boolean;
  theme?: 'dark' | 'light';
  pathPrefix?: string;
  imageRendering?: 'pixelated' | 'smooth';
  renderAspect?: '4/3' | '16/9' | '16/10' | '1/1' | 'fit';
  onEvent?: (event: string, arg?: unknown) => void;
}

type DosFactory = (element: HTMLDivElement, options: DosOptions) => DosProps | Promise<DosProps>;

declare global {
  interface Window {
    Dos?: DosFactory;
    emulators?: {
      pathPrefix?: string;
    };
  }
}

let jsDosLoader: Promise<DosFactory> | null = null;

function ensureJsDosLoaded(): Promise<DosFactory> {
  if (typeof window === 'undefined') {
    return Promise.reject(new Error('Browser environment unavailable'));
  }
  if (window.Dos) {
    return Promise.resolve(window.Dos);
  }
  if (jsDosLoader) {
    return jsDosLoader;
  }

  jsDosLoader = new Promise<DosFactory>((resolve, reject) => {
    if (!document.getElementById('ex-jsdos-css')) {
      const link = document.createElement('link');
      link.id = 'ex-jsdos-css';
      link.rel = 'stylesheet';
      link.href = JSDOS_CSS_URL;
      document.head.appendChild(link);
    }

    const existingScript = document.getElementById('ex-jsdos-script') as HTMLScriptElement | null;
    if (existingScript) {
      existingScript.addEventListener('load', () => {
        if (window.Dos) resolve(window.Dos);
        else reject(new Error('js-dos failed to initialize'));
      });
      existingScript.addEventListener('error', () => {
        jsDosLoader = null;
        reject(new Error('Failed to load DOS emulator runtime'));
      });
      return;
    }

    const script = document.createElement('script');
    script.id = 'ex-jsdos-script';
    script.src = JSDOS_JS_URL;
    script.async = true;
    script.onload = () => {
      if (window.emulators) {
        window.emulators.pathPrefix = JSDOS_EMULATORS_PREFIX;
      }
      if (window.Dos) {
        resolve(window.Dos);
      } else {
        jsDosLoader = null;
        reject(new Error('js-dos global was not registered'));
      }
    };
    script.onerror = () => {
      jsDosLoader = null;
      script.remove();
      reject(new Error('Could not reach DOS emulator runtime'));
    };
    document.head.appendChild(script);
  });

  return jsDosLoader;
}

const DOOM_CONTROLS: Array<[string, string]> = [
  ['ARROWS', 'MOVE'],
  ['CTRL', 'FIRE'],
  ['SPACE', 'USE'],
  ['SHIFT', 'RUN'],
  ['ALT', 'STRAFE'],
  ['1-7', 'WEAPONS'],
  ['ESC', 'MENU'],
  ['SHIFT+ESC', 'CLOSE'],
];

interface DoomMonitorOverlayProps {
  onClose: () => void;
}

export const DoomMonitorOverlay = memo(function DoomMonitorOverlay({
  onClose,
}: DoomMonitorOverlayProps) {
  const screenBoxRef = useRef<HTMLDivElement | null>(null);
  const mountRef = useRef<HTMLDivElement | null>(null);
  const dosRef = useRef<DosProps | null>(null);

  const [phase, setPhase] = useState<'booting' | 'ready' | 'error'>('booting');
  const [statusLine, setStatusLine] = useState('Loading DOSBox runtime...');
  const [muted, setMuted] = useState(false);
  const [showKeys, setShowKeys] = useState(false);
  const [retryKey, setRetryKey] = useState(0);

  const handleClose = useCallback(() => {
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => {});
    }
    onClose();
  }, [onClose]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && e.shiftKey) {
        e.preventDefault();
        e.stopPropagation();
        handleClose();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [handleClose]);

  useEffect(() => {
    if (dosRef.current?.setVolume) {
      try {
        dosRef.current.setVolume(muted ? 0 : 1);
      } catch {
        // Ignore if runtime isn't ready
      }
    }
  }, [muted]);

  useEffect(() => {
    let cancelled = false;
    let instance: DosProps | null = null;

    const boot = async () => {
      setPhase('booting');
      setStatusLine('Loading DOSBox runtime...');

      try {
        const Dos = await ensureJsDosLoaded();
        if (cancelled || !mountRef.current) return;

        if (window.emulators) {
          window.emulators.pathPrefix = JSDOS_EMULATORS_PREFIX;
        }

        mountRef.current.innerHTML = '';
        setStatusLine('Booting DOOM shareware (DOOM1.WAD)...');

        const result = await Promise.resolve(
          Dos(mountRef.current, {
            url: DOOM_BUNDLE_URL,
            autoStart: true,
            kiosk: true,
            noCloud: true,
            backendLocked: true,
            theme: 'dark',
            pathPrefix: JSDOS_EMULATORS_PREFIX,
            imageRendering: 'pixelated',
            renderAspect: '4/3',
            onEvent: (event) => {
              if (cancelled) return;
              if (event === 'ci-ready' || event === 'bnd-play') {
                setPhase('ready');
              } else if (event === 'emu-ready') {
                setStatusLine('Starting DOOM.EXE...');
              }
            },
          })
        );

        if (cancelled) {
          if (result?.stop) void Promise.resolve(result.stop()).catch(() => {});
          return;
        }

        instance = result || null;
        dosRef.current = instance;
        if (muted && instance?.setVolume) {
          instance.setVolume(0);
        }

        window.setTimeout(() => {
          if (!cancelled) {
            setPhase((prev) => (prev === 'booting' ? 'ready' : prev));
          }
        }, 5500);
      } catch (err) {
        if (cancelled) return;
        setPhase('error');
        setStatusLine(
          err instanceof Error ? err.message : 'Unable to reach DOS emulator runtime.'
        );
      }
    };

    void boot();

    return () => {
      cancelled = true;
      if (dosRef.current === instance) dosRef.current = null;
      if (instance?.stop) void Promise.resolve(instance.stop()).catch(() => {});
    };
  }, [retryKey]); // eslint-disable-line react-hooks/exhaustive-deps

  const toggleFullscreen = () => {
    const el = screenBoxRef.current;
    if (!el) return;
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => {});
    } else {
      void el.requestFullscreen?.().catch(() => {});
    }
  };

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label="DOOM 1993"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) handleClose();
      }}
      className="fixed inset-0 z-[10000] flex flex-col items-center justify-center bg-black/82 p-3 sm:p-5"
    >
      <div className="flex w-full max-w-[min(860px,calc(100vw-24px))] flex-col gap-2.5">
        <div
          ref={screenBoxRef}
          className="relative aspect-[4/3] max-h-[calc(100vh-110px)] w-full overflow-hidden rounded-xl border border-[#272c36] bg-black shadow-[0_24px_72px_rgba(0,0,0,0.9)]"
        >
          <div ref={mountRef} className="ex-dos-mount h-full w-full bg-black" />

          {phase !== 'ready' && (
            <div className="absolute inset-0 z-10 flex flex-col items-center justify-center gap-4 bg-[#0c0f14] p-6 text-center">
              <div className="font-mono text-2xl font-bold tracking-[0.18em] text-[#f2f4f8]">
                DOOM
              </div>
              <p
                className={`max-w-md text-xs ${
                  phase === 'error' ? 'text-red-400' : 'text-zinc-400'
                }`}
              >
                {statusLine}
              </p>
              {phase !== 'error' ? (
                <span className="text-[11px] text-zinc-500">
                  Click inside the screen once loaded to capture keyboard controls.
                </span>
              ) : (
                <div className="flex items-center gap-2 pt-2">
                  <button
                    type="button"
                    onClick={() => setRetryKey((k) => k + 1)}
                    className="h-8 cursor-pointer rounded-md bg-white/10 px-3 text-xs font-medium text-white transition-colors hover:bg-white/18"
                  >
                    Retry
                  </button>
                  <button
                    type="button"
                    onClick={handleClose}
                    className="h-8 cursor-pointer rounded-md px-3 text-xs font-medium text-zinc-400 transition-colors hover:bg-white/8 hover:text-zinc-100"
                  >
                    Close
                  </button>
                </div>
              )}
            </div>
          )}
        </div>

        {showKeys && (
          <div className="flex flex-wrap items-center justify-center gap-x-4 gap-y-1.5 rounded-lg border border-[#272c36] bg-[#11141a] px-3 py-2 font-mono text-[10.5px] text-zinc-400">
            {DOOM_CONTROLS.map(([k, desc]) => (
              <span key={k}>
                <span className="text-[#f2f4f8]">{k}</span> {desc}
              </span>
            ))}
          </div>
        )}

        <div className="flex flex-wrap items-center justify-between gap-2 px-0.5">
          <div className="flex items-center gap-2 font-mono text-[11px] tracking-[0.14em] text-zinc-400">
            <span>DOOM 1993</span>
          </div>

          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setShowKeys((v) => !v)}
              aria-pressed={showKeys}
              className={`h-7 cursor-pointer rounded-md px-2.5 text-[11.5px] font-medium whitespace-nowrap transition-colors ${
                showKeys
                  ? 'bg-white/14 text-white'
                  : 'text-zinc-400 hover:bg-white/8 hover:text-zinc-100'
              }`}
            >
              Keys
            </button>
            <button
              type="button"
              onClick={() => setMuted((m) => !m)}
              aria-pressed={muted}
              className="h-7 cursor-pointer rounded-md px-2.5 text-[11.5px] font-medium whitespace-nowrap text-zinc-400 transition-colors hover:bg-white/8 hover:text-zinc-100"
            >
              {muted ? 'Muted' : 'Sound'}
            </button>
            <button
              type="button"
              onClick={() => setRetryKey((k) => k + 1)}
              className="h-7 cursor-pointer rounded-md px-2.5 text-[11.5px] font-medium whitespace-nowrap text-zinc-400 transition-colors hover:bg-white/8 hover:text-zinc-100"
            >
              Restart
            </button>
            <button
              type="button"
              onClick={toggleFullscreen}
              className="h-7 cursor-pointer rounded-md px-2.5 text-[11.5px] font-medium whitespace-nowrap text-zinc-400 transition-colors hover:bg-white/8 hover:text-zinc-100"
            >
              Fullscreen
            </button>
            <button
              type="button"
              onClick={handleClose}
              title="Close (Shift+Esc)"
              className="h-7 cursor-pointer rounded-md bg-white/8 px-2.5 text-[11.5px] font-medium whitespace-nowrap text-zinc-200 transition-colors hover:bg-white/16 hover:text-white"
            >
              Close
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body
  );
});
