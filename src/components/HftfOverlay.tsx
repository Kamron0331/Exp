import {memo, useEffect} from 'react';
import {createPortal} from 'react-dom';
import {X} from 'lucide-react';

interface HftfOverlayProps {
  onClose: () => void;
}

export const HftfOverlay = memo(function HftfOverlay({onClose}: HftfOverlayProps) {
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [onClose]);

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Heritage for the Future"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      className="fixed inset-0 z-[10000] flex items-center justify-center bg-black/80 p-4"
    >
      <div className="w-full max-w-md rounded-xl border border-[#272c36] bg-[#161a22] p-6 text-[#f2f4f8] shadow-[0_24px_72px_rgba(0,0,0,0.85)]">
        <div className="flex items-start justify-between gap-4">
          <div className="space-y-1">
            <div className="font-mono text-[10.5px] tracking-[0.2em] text-[#5ea8ff]">
              HFTF
            </div>
            <h2 className="text-base font-semibold tracking-tight text-[#f2f4f8]">
              Heritage for the Future
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close"
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md text-zinc-400 transition-colors hover:bg-white/10 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <p className="mt-3 text-[12.5px] leading-relaxed text-zinc-300">
          <em>JoJo&apos;s Bizarre Adventure: Heritage for the Future</em> (1998) is
          copyrighted by Capcom, so the arcade ROM can&apos;t be bundled or streamed
          inside ExpieTask.
        </p>

        <p className="mt-2.5 text-[12px] leading-relaxed text-zinc-400">
          If you have your own legal copy, you can launch it on desktop with an
          arcade emulator such as Fightcade or RetroArch (FinalBurn Neo core).
        </p>

        <div className="mt-5 flex justify-end">
          <button
            type="button"
            onClick={onClose}
            className="h-8 cursor-pointer rounded-md bg-white/10 px-3.5 text-xs font-medium text-white transition-colors hover:bg-white/18"
          >
            Close
          </button>
        </div>
      </div>
    </div>,
    document.body
  );
});
