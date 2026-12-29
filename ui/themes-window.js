'use strict';
// The detached "Customize themes" window. The launcher previews every change; Cancel or closing reverts it.
(() => {
  const backend = window.__TAURI__ || window.__MOCK__;
  const invoke = (name, args) => backend.core.invoke(name, args);
  const $ = id => document.getElementById(id);
  const { parseTheme, applyAppearance, clampSize } = window.LOOK;
  const THEMES = window.THEMES;
  const form = $('look-form');

  const element = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  };

  // A radio button drawn as a card: a miniature of the look, a name and an optional blurb.
  function choice(name, value, checked, preview, label, blurb) {
    const wrapper = element('label');
    const input = element('input');
    Object.assign(input, { type: 'radio', name, value, checked });
    const chip = element('span', 'chip');
    chip.append(preview, element('strong', '', label));
    if (blurb) wrapper.title = blurb;
    wrapper.append(input, chip);
    return wrapper;
  }

  function miniature(style, set, mode) {
    const mini = element('span', 'mini');
    mini.dataset.preview = style;
    mini.setAttribute('aria-hidden', 'true');
    Object.entries({ ...set[mode], accent: set.accent }).forEach(([name, value]) => mini.style.setProperty(`--p-${name}`, value));
    mini.append(element('i'), element('i'), element('i'), element('i'));
    return mini;
  }

  // Draws the style and colour cards in the chosen mode, keeping keyboard focus.
  function fillThemePicker(style, palette, mode) {
    const focused = document.activeElement?.matches?.('.picker input') ? document.activeElement : null;
    $('styles').replaceChildren(...Object.entries(THEMES).map(([key, t]) =>
      choice('style', key, key === style, miniature(key, Object.values(t.palettes)[0], mode), t.label, t.blurb)));
    $('palettes').replaceChildren(...Object.entries(THEMES[style].palettes).map(([key, p]) =>
      choice('palette', key, key === palette, miniature(style, p, mode), p.label)));
    if (focused) form.querySelector(`[name="${focused.name}"][value="${focused.value}"]`)?.focus({ preventScroll: true });
  }

  const picked = name => form.querySelector(`[name="${name}"]:checked`).value;
  const readLook = () => ({
    theme: `${picked('style')}:${picked('palette')}:${picked('mode')}`,
    accent: $('accent').value,
    cover_size: Number($('cover-size').value),
  });

  const fail = error => { $('look-error').textContent = String(error); };

  function show(look) {
    applyAppearance(look);
    $('cover-size-value').textContent = `${look.cover_size} px`;
  }

  form.addEventListener('input', event => {
    const { name } = event.target;
    // A new style or colour set brings its own accent; the picker can still override it.
    // Switching between light and dark leaves the accent alone.
    if (name === 'mode' || name === 'style' || name === 'palette') {
      const style = picked('style');
      const palette = name === 'style' ? Object.keys(THEMES[style].palettes)[0] : picked('palette');
      fillThemePicker(style, palette, picked('mode'));
      if (name !== 'mode') $('accent').value = THEMES[style].palettes[palette].accent;
    }
    const look = readLook();
    show(look);
    backend.event.emit('look-preview', look);
  });

  const close = () => invoke('close_themes').catch(fail);
  form.addEventListener('submit', event => {
    event.preventDefault();
    invoke('save_look', { look: readLook() }).then(close, fail);
  });
  $('look-cancel').addEventListener('click', close);
  document.addEventListener('keydown', event => { if (event.key === 'Escape') close(); });
  document.addEventListener('contextmenu', event => event.preventDefault());

  invoke('get_library').then(({ settings }) => {
    const theme = parseTheme(settings.theme);
    form.querySelector(`[name="mode"][value="${theme.mode}"]`).checked = true;
    fillThemePicker(theme.style, theme.palette, theme.mode);
    $('accent').value = /^#[0-9a-f]{6}$/i.test(settings.accent) ? settings.accent : theme.accent;
    $('cover-size').value = clampSize(settings.cover_size);
    show(readLook());
    $('look-save').disabled = false;
    form.querySelector('[name="mode"]:checked').focus();
  }).catch(fail);
})();
