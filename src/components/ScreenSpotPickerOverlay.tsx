import {Undo2, X} from 'lucide-react';
import {memo, useCallback, useEffect, useRef, useState} from 'react';
import {createPortal} from 'react-dom';
import {NativeCapturedSpot} from '../desktop/bridge';

export interface FrozenSnapshot {
  dataUrl: string;
  width: number;
  height: number;
}

export type BrowserCaptureOutcome =
  | {ok: true; snapshot: FrozenSnapshot}
  | {ok: false; reason: 'unsupported' | 'cancelled' | 'error'; message: string};

/**
 * Grabs a single frozen video frame via getDisplayMedia and immediately stops
 * all media tracks so the browser's live screen-sharing indicator disappears.
 */
export async function captureBrowserSnapshot(): Promise<BrowserCaptureOutcome> {
  if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getDisplayMedia) {
    return {
      ok: false,
      reason: 'unsupported',
      message: 'Screen snapshot is unavailable in this browser. Use the grid pad or Windows desktop app.',
    };
  }

  let stream: MediaStream | null = null;
  try {
    stream = await navigator.mediaDevices.getDisplayMedia({
      video: true,
      audio: false,
    });
    const video = document.createElement('video');
    video.muted = true;
    video.playsInline = true;
    video.srcObject = stream;

    await new Promise<void>((resolve, reject) => {
      const timeout = window.setTimeout(() => reject(new Error('Frame timeout')), 4000);
      video.onloadedmetadata = () => {
        void video.play().then(() => {
          window.clearTimeout(timeout);
          resolve();
        }, (err) => {
          window.clearTimeout(timeout);
          reject(err);
        });
      };
      video.onerror = () => {
        window.clearTimeout(timeout);
        reject(new Error('Video load failed'));
      };
    });

    // Wait one animation frame so the compositor has decoded real frame pixels
    await new Promise<void>((resolve) => window.requestAnimationFrame(() => resolve()));

    const width = Math.max(1, video.videoWidth || 1920);
    const height = Math.max(1, video.videoHeight || 1080);
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext('2d');
    if (!ctx) {
      throw new Error('Canvas unavailable');
    }
    ctx.drawImage(video, 0, 0, width, height);
    const dataUrl = canvas.toDataURL('image/png');
    video.srcObject = null;

    return {ok: true, snapshot: {dataUrl, width, height}};
  } catch (err) {
    const name = err instanceof Error ? err.name : '';
    if (name === 'NotAllowedError' || name === 'AbortError') {
      return {
        ok: false,
        reason: 'cancelled',
        message: 'Screen capture cancelled.',
      };
    }
    return {
      ok: false,
      reason: 'error',
      message: 'Could not capture a screen snapshot in this browser.',
    };
  } finally {
    if (stream) {
      stream.getTracks().forEach((track) => track.stop());
    }
  }
}

interface ScreenSpotPickerOverlayProps {
  snapshot: FrozenSnapshot;
  targetCount?: number;
  driftPx?: number;
  targetLabel?: string;
  onComplete: (spots: NativeCapturedSpot[]) => void;
  onCancel: () => void;
}

interface ImgBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

function computeContainedBox(containerW: number, containerH: number, imgW: number, imgH: number): ImgBox {
  if (containerW <= 0 || containerH <= 0 || imgW <= 0 || imgH <= 0) {
    return {left: 0, top: 0, width: Math.max(1, containerW), height: Math.max(1, containerH)};
  }
  const scale = Math.min(containerW / imgW, containerH / imgH);
  const width = imgW * scale;
  const height = imgH * scale;
  return {
    left: (containerW - width) / 2,
    top: (containerH - height) / 2,
    width,
    height,
  };
}

export const ScreenSpotPickerOverlay = memo(function ScreenSpotPickerOverlay({
  snapshot,
  targetCount = 3,
  driftPx = 0,
  targetLabel = '',
  onComplete,
  onCancel,
}: ScreenSpotPickerOverlayProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const finishTimerRef = useRef<number | null>(null);
  const [box, setBox] = useState<ImgBox>(() =>
    computeContainedBox(
      typeof window !== 'undefined' ? window.innerWidth : snapshot.width,
      typeof window !== 'undefined' ? window.innerHeight : snapshot.height,
      snapshot.width,
      snapshot.height
    )
  );
  const [spots, setSpots] = useState<NativeCapturedSpot[]>([]);
  const [hover, setHover] = useState<{vx: number; vy: number; sx: number; sy: number} | null>(null);
  const [finishing, setFinishing] = useState(false);

  const recalcBox = useCallback(() => {
    const el = containerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    setBox(computeContainedBox(rect.width, rect.height, snapshot.width, snapshot.height));
  }, [snapshot.height, snapshot.width]);

  useEffect(() => {
    recalcBox();
    window.addEventListener('resize', recalcBox);
    return () => {
      window.removeEventListener('resize', recalcBox);
      if (finishTimerRef.current !== null) window.clearTimeout(finishTimerRef.current);
    };
  }, [recalcBox]);

  const undoLast = useCallback(() => {
    if (finishing) return;
    setSpots((prev) => (prev.length > 0 ? prev.slice(0, -1) : prev));
  }, [finishing]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onCancel();
      } else if (e.key === 'Backspace') {
        e.preventDefault();
        e.stopPropagation();
        undoLast();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [onCancel, undoLast]);

  const toSnapshotCoords = (clientX: number, clientY: number) => {
    const el = containerRef.current;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    const vx = clientX - rect.left;
    const vy = clientY - rect.top;
    const relX = (vx - box.left) / Math.max(1, box.width);
    const relY = (vy - box.top) / Math.max(1, box.height);
    if (relX < 0 || relX > 1 || relY < 0 || relY > 1) return null;
    return {
      vx,
      vy,
      sx: Math.round(relX * snapshot.width),
      sy: Math.round(relY * snapshot.height),
    };
  };

  const handleMouseMove = (e: React.MouseEvent<HTMLDivElement>) => {
    setHover(toSnapshotCoords(e.clientX, e.clientY));
  };

  const handleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (e.button !== 0 || finishing) return;
    const pt = toSnapshotCoords(e.clientX, e.clientY);
    if (!pt) return;
    const next = [...spots, {x: pt.sx, y: pt.sy}];
    setSpots(next);
    if (next.length >= targetCount) {
      setFinishing(true);
      finishTimerRef.current = window.setTimeout(() => {
        onComplete(next.slice(0, targetCount));
      }, 150);
    }
  };

  const handleContextMenu = (e: React.MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    undoLast();
  };

  const scaleX = box.width / Math.max(1, snapshot.width);
  const scaleY = box.height / Math.max(1, snapshot.height);
  const driftDiameterPx = driftPx > 0 ? Math.max(16, Math.round(driftPx * 2 * ((scaleX + scaleY) / 2))) : 0;

  const readoutFlipX = hover ? hover.vx > (containerRef.current?.clientWidth || 1000) - 130 : false;
  const readoutFlipY = hover ? hover.vy < 48 : false;

  return createPortal(
    <div
      ref={containerRef}
      role="dialog"
      aria-modal="true"
      aria-label={`Frozen screen picker: click ${targetCount} spots`}
      onMouseMove={handleMouseMove}
      onMouseLeave={() => setHover(null)}
      onClick={handleClick}
      onContextMenu={handleContextMenu}
      className="fixed inset-0 z-[9999] cursor-crosshair overflow-hidden bg-black select-none"
    >
      {/* Frozen snapshot image at full clarity */}
      <img
        src={snapshot.dataUrl}
        alt="Frozen screen snapshot for picking click targets"
        draggable={false}
        className="pointer-events-none absolute"
        style={{
          left: `${box.left}px`,
          top: `${box.top}px`,
          width: `${box.width}px`,
          height: `${box.height}px`,
        }}
      />

      {/* Precision crosshair hairlines */}
      {hover && (
        <>
          <div
            className="pointer-events-none absolute top-0 bottom-0 w-px"
            style={{
              left: `${hover.vx}px`,
              backgroundColor: 'rgba(255,255,255,0.72)',
              boxShadow: '0 0 0 1px rgba(0,0,0,0.45)',
            }}
          />
          <div
            className="pointer-events-none absolute left-0 right-0 h-px"
            style={{
              top: `${hover.vy}px`,
              backgroundColor: 'rgba(255,255,255,0.72)',
              boxShadow: '0 0 0 1px rgba(0,0,0,0.45)',
            }}
          />
          <div
            className="pointer-events-none absolute rounded-md border border-white/20 bg-slate-950/88 px-2 py-0.5 font-mono text-[11px] font-medium text-white tabular-nums"
            style={{
              left: `${readoutFlipX ? hover.vx - 98 : hover.vx + 14}px`,
              top: `${readoutFlipY ? hover.vy + 14 : hover.vy - 28}px`,
            }}
          >
            {hover.sx}, {hover.sy}
          </div>
        </>
      )}

      {/* Placed numbered markers */}
      {spots.map((pt, idx) => {
        const px = box.left + (pt.x / Math.max(1, snapshot.width)) * box.width;
        const py = box.top + (pt.y / Math.max(1, snapshot.height)) * box.height;
        return (
          <div
            key={`${idx}-${pt.x}-${pt.y}`}
            className="pointer-events-none absolute -translate-x-1/2 -translate-y-1/2"
            style={{left: `${px}px`, top: `${py}px`}}
          >
            {driftDiameterPx > 0 && (
              <div
                className="rounded-full border border-dashed"
                style={{
                  width: `${driftDiameterPx}px`,
                  height: `${driftDiameterPx}px`,
                  borderColor: 'var(--ex-accent, #5ea8ff)',
                  backgroundColor: 'rgba(0,0,0,0.12)',
                }}
              />
            )}
            <div
              className="absolute left-1/2 top-1/2 flex h-7 w-7 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full font-mono text-[12px] font-bold tabular-nums shadow-lg"
              style={{
                backgroundColor: 'var(--ex-accent, #5ea8ff)',
                color: 'var(--ex-accent-ink, #0b111b)',
                boxShadow: '0 0 0 2px rgba(0,0,0,0.72), 0 4px 12px rgba(0,0,0,0.45)',
              }}
            >
              {idx + 1}
            </div>
          </div>
        );
      })}

      {/* Floating single-line guide bar */}
      <div
        onClick={(e) => e.stopPropagation()}
        onContextMenu={(e) => e.stopPropagation()}
        className="absolute left-1/2 top-4 flex -translate-x-1/2 cursor-default items-center gap-3 rounded-lg border border-white/15 bg-slate-950/88 px-3.5 py-2 text-[12px] text-white shadow-xl backdrop-blur-sm"
      >
        <span className="whitespace-nowrap font-medium">
          {targetLabel ? `${targetLabel} · ` : 'Click 3 spots · '}
          <span className="font-mono tabular-nums" style={{color: 'var(--ex-accent, #5ea8ff)'}}>
            {Math.min(spots.length, targetCount)}/{targetCount}
          </span>
        </span>

        <span className="hidden h-3.5 w-px bg-white/15 sm:block" aria-hidden="true" />

        <button
          type="button"
          onClick={undoLast}
          disabled={spots.length === 0 || finishing}
          className="flex items-center gap-1 whitespace-nowrap rounded-md px-2 py-1 text-[11.5px] font-medium text-white/85 transition-colors hover:bg-white/10 hover:text-white disabled:opacity-35"
        >
          <Undo2 className="h-3.5 w-3.5" aria-hidden="true" />
          Undo
        </button>

        <button
          type="button"
          onClick={onCancel}
          className="flex items-center gap-1 whitespace-nowrap rounded-md px-2 py-1 text-[11.5px] font-medium text-white/85 transition-colors hover:bg-white/10 hover:text-white"
        >
          <X className="h-3.5 w-3.5" aria-hidden="true" />
          Cancel
          <span className="font-mono text-[10.5px] opacity-60">Esc</span>
        </button>
      </div>
    </div>,
    document.body
  );
});
