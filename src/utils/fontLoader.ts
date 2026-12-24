const OPTIONAL_FONT_URLS: Record<string, string> = {
  chakra: 'https://fonts.googleapis.com/css2?family=Chakra+Petch:wght@500;600;700&display=swap',
  spacemono: 'https://fonts.googleapis.com/css2?family=Space+Mono:wght@400;700&display=swap',
  syne: 'https://fonts.googleapis.com/css2?family=Syne:wght@500;600;700&display=swap',
  playfair: 'https://fonts.googleapis.com/css2?family=Playfair+Display:wght@500;600;700&display=swap',
  vt323: 'https://fonts.googleapis.com/css2?family=VT323&display=swap',
  pressstart: 'https://fonts.googleapis.com/css2?family=Press+Start+2P&display=swap',
};

const loadedFonts = new Set<string>();

/**
 * Lazily injects a Google Font stylesheet only when a user activates an optional theme font.
 * Keeps initial HTML paint free of 6 unused font families.
 */
export function ensureFontLoaded(fontId: string): void {
  if (typeof document === 'undefined') return;
  const href = OPTIONAL_FONT_URLS[fontId];
  if (!href || loadedFonts.has(fontId)) return;
  loadedFonts.add(fontId);

  const link = document.createElement('link');
  link.rel = 'stylesheet';
  link.href = href;
  link.dataset.exFont = fontId;
  document.head.appendChild(link);
}
