'use strict';
// Turns saved appearance settings into page styling. Used by both windows.
window.LOOK = (() => {
  const THEMES = window.THEMES;

  // Colour sets that were light-only before every set had both variants.
  const WAS_LIGHT = ['daylight', 'console', 'bubblegum', 'mint', 'peach', 'pocket'];

  // Saved as "style:palette:mode". The older "dark", "light" and "style:palette" values still work.
  function parseTheme(value) {
    let [style, palette, mode] = String(value).split(':');
    if (!Object.hasOwn(THEMES, style)) [style, palette, mode] = ['clean', 'midnight', value === 'light' ? 'light' : 'dark'];
    if (mode !== 'light' && mode !== 'dark') mode = WAS_LIGHT.includes(palette) ? 'light' : 'dark';
    // "Daylight" is now the light side of the first Clean set.
    if (style === 'clean' && palette === 'daylight') palette = 'midnight';
    if (!Object.hasOwn(THEMES[style].palettes, palette)) palette = Object.keys(THEMES[style].palettes)[0];
    const set = THEMES[style].palettes[palette];
    return { style, palette, mode, accent: set.accent, vars: set[mode] };
  }

  function applyAppearance(s) {
    const root = document.documentElement;
    const theme = parseTheme(s.theme);
    root.dataset.style = theme.style;
    root.dataset.theme = theme.mode;
    Object.entries(theme.vars).forEach(([name, value]) => root.style.setProperty(`--${name}`, value));
    const accent = /^#[0-9a-f]{6}$/i.test(s.accent) ? s.accent : theme.accent;
    const [r, g, b] = [1, 3, 5].map(i => parseInt(accent.slice(i, i + 2), 16));
    root.style.setProperty('--accent', accent);
    root.style.setProperty('--accent-text', (r * 299 + g * 587 + b * 114) / 1000 > 150 ? '#10131a' : '#fff');
    root.style.setProperty('--cover', `${clampSize(s.cover_size)}px`);
  }

  const clampSize = n => Math.min(300, Math.max(110, Number(n) || 170));

  return { parseTheme, applyAppearance, clampSize };
})();
