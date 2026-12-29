'use strict';
// Each style (shape and feel, see themes.css) has its own colour sets.
// Order: bg, surface, raised, hover, line, text, muted, accent.
window.THEMES = (() => {
  const colors = (label, dark, list) => {
    const [bg, surface, raised, hover, line, text, muted, accent] = list.split(' ');
    return { label, dark, accent, vars: { bg, surface, raised, hover, line, text, muted } };
  };
  return {
    clean: { label: 'Clean', palettes: {
      midnight: colors('Midnight', true, '#111318 #181b22 #22262f #2b303b #2a2f39 #e8eaf0 #949bab #4f8cff'),
      daylight: colors('Daylight', false, '#f3f4f7 #ffffff #e9ebf0 #dfe2e9 #dadde4 #191c23 #5d6474 #4f8cff'),
      oled: colors('OLED', true, '#000000 #08090b #14161a #1f2228 #1d2026 #eef0f4 #8b919e #2dd4bf'),
      nord: colors('Nord', true, '#242933 #2e3440 #3b4252 #434c5e #434c5e #eceff4 #a3acbd #88c0d0'),
    } },
    tactile: { label: 'Tactile', palettes: {
      graphite: colors('Graphite', true, '#1c1d1f #27292c #35383d #40444a #101113 #eceae6 #a19e98 #ff8a3d'),
      console: colors('Console grey', false, '#cfccc4 #dedbd4 #ebe9e3 #f5f3ee #a9a59b #26241f #5f5b52 #b8325a'),
      walnut: colors('Walnut', true, '#221a15 #2e231c #3f3026 #4b3a2e #140f0c #f2e6d8 #b59f8a #d9a441'),
      forest: colors('Forest', true, '#141c18 #1d2822 #2a3a31 #34483d #0b100d #e3eee6 #94ab9c #5fc27e'),
    } },
    bubbly: { label: 'Bubbly', palettes: {
      bubblegum: colors('Bubblegum', false, '#ffe8f3 #fff7fb #ffd9eb #ffc7e1 #f6bbd8 #4a2040 #8c5a7d #ff5fa8'),
      mint: colors('Mint soda', false, '#e3f8f1 #f6fffc #ccf0e4 #b8e9d9 #a9dfcd #123d33 #497a6d #12b58c'),
      grape: colors('Grape', true, '#1f1633 #2a1f45 #3a2b5e #473673 #4a3878 #f3ecff #b6a5dc #b47cff'),
      peach: colors('Peach', false, '#fff0e4 #fffaf5 #ffe0c9 #ffd2b0 #f8c5a0 #4d2a15 #8f6248 #ff7a45'),
    } },
    retro: { label: 'Retro', palettes: {
      pocket: colors('Pocket', false, '#b9c77a #cbd690 #dbe4a8 #e6edbc #3f5a2a #1d2e14 #45602f #2f5d32'),
      arcade: colors('Arcade', true, '#0d0221 #170a33 #241250 #321a6b #7b2ff7 #f5f0ff #a999d6 #ff2e88'),
      terminal: colors('Terminal', true, '#050b06 #0a140c #102015 #17301f #1f5c33 #b6ffc8 #5fae77 #33ff77'),
    } },
  };
})();
