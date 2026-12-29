'use strict';
(() => {
  const backend = window.__TAURI__ || window.__MOCK__;
  const invoke = (name, args) => backend.core.invoke(name, args);
  const $ = id => document.getElementById(id);

  const TABS = ['all', 'gba', 'ds', 'switch'];
  const SYSTEM_NAMES = { gba: 'Game Boy Advance', ds: 'Nintendo DS', switch: 'Switch' };
  const SHORT_NAMES = { all: 'All', gba: 'GBA', ds: 'DS', switch: 'Switch' };
  // Width / height, used until real art has loaded.
  const DEFAULT_RATIOS = { gba: 1, ds: 1.1, switch: 0.62 };

  const scroller = $('scroller');
  const search = $('search');
  const grids = { recent: $('recent-grid'), main: $('main-grid') };

  let games = [];
  let settings = { rom_dirs: [], emulators: {}, theme: 'dark', accent: '#4f8cff', cover_size: 170 };
  let loaded = false;
  let loadError = '';
  let tab = 'all';
  let selected = null;               // key "section:id"
  const running = new Map();         // id -> { state: 'launching' | 'running' }
  const coverRevision = new Map();   // id -> number, busts the image cache
  const ratios = new Map();          // cover path -> { system, ratio }

  // ---------- Library data ----------

  let requestNumber = 0;
  let appliedNumber = 0;

  // Runs a command that returns a Library; a slow older reply never replaces a newer one.
  async function libraryCommand(name, args) {
    const number = ++requestNumber;
    const library = await invoke(name, args);
    if (number > appliedNumber) {
      appliedNumber = number;
      apply(library);
    }
    return library;
  }

  function apply(library) {
    games = library.games || [];
    settings = Object.assign({}, settings, library.settings);
    loaded = true;
    loadError = '';
    if (!$('settings-dialog').open) applyAppearance(settings);
    render();
  }

  const knownIds = () => new Set(games.map(g => g.id));
  const fetchCovers = () => invoke('fetch_covers').catch(e => toast(`Could not fetch covers: ${e}`));

  let scanning = null;
  let coversWanted = false;
  function rescan({ covers = false } = {}) {
    // A request made while a scan is in flight still gets its covers fetched.
    coversWanted ||= covers;
    if (scanning) return scanning;
    const before = knownIds();
    $('rescan').classList.add('busy');
    scanning = libraryCommand('rescan')
      .then(library => {
        if (coversWanted || library.games.some(g => !before.has(g.id))) fetchCovers();
      })
      .catch(e => {
        if (!loaded) { loadError = String(e); render(); }
        toast(`Rescan failed: ${e}`);
      })
      .finally(() => {
        scanning = null;
        coversWanted = false;
        $('rescan').classList.remove('busy');
        // The empty state depends on whether a scan is running.
        if (!games.length) render();
      });
    return scanning;
  }

  let refreshTimer = 0;
  function refreshSoon() {
    clearTimeout(refreshTimer);
    refreshTimer = setTimeout(() => {
      libraryCommand('get_library').catch(e => toast(String(e)));
    }, 80);
  }

  // ---------- Appearance ----------

  const THEMES = window.THEMES;

  // Saved as "style:palette". The older "dark" and "light" values still work.
  function parseTheme(value) {
    let [style, palette] = String(value).split(':');
    if (!Object.hasOwn(THEMES, style)) [style, palette] = ['clean', value === 'light' ? 'daylight' : 'midnight'];
    if (!Object.hasOwn(THEMES[style].palettes, palette)) palette = Object.keys(THEMES[style].palettes)[0];
    return { style, palette, colors: THEMES[style].palettes[palette] };
  }

  function applyAppearance(s) {
    const root = document.documentElement;
    const { style, colors } = parseTheme(s.theme);
    root.dataset.style = style;
    root.dataset.theme = colors.dark ? 'dark' : 'light';
    Object.entries(colors.vars).forEach(([name, value]) => root.style.setProperty(`--${name}`, value));
    const accent = /^#[0-9a-f]{6}$/i.test(s.accent) ? s.accent : colors.accent;
    const [r, g, b] = [1, 3, 5].map(i => parseInt(accent.slice(i, i + 2), 16));
    root.style.setProperty('--accent', accent);
    root.style.setProperty('--accent-text', (r * 299 + g * 587 + b * 114) / 1000 > 150 ? '#10131a' : '#fff');
    root.style.setProperty('--cover', `${clampSize(s.cover_size)}px`);
  }

  function choice(name, value, label, checked, swatch) {
    const wrapper = element('label');
    const input = element('input');
    Object.assign(input, { type: 'radio', name, value, checked });
    const chip = element('span');
    if (swatch) swatch.forEach(color => { const dot = element('i'); dot.style.background = color; chip.append(dot); });
    chip.append(label);
    wrapper.append(input, chip);
    return wrapper;
  }

  function fillPalettes(style, current) {
    $('palettes').replaceChildren(...Object.entries(THEMES[style].palettes).map(([key, p]) =>
      choice('palette', key, p.label, key === current, [p.vars.bg, p.accent])));
  }

  function fillThemePicker(value) {
    const { style, palette } = parseTheme(value);
    $('styles').replaceChildren(...Object.entries(THEMES).map(([key, t]) => choice('style', key, t.label, key === style)));
    fillPalettes(style, palette);
  }

  const clampSize = n => Math.min(300, Math.max(110, Number(n) || 170));

  function ratioFor(system) {
    const values = [...ratios.values()].filter(r => r.system === system).map(r => r.ratio).sort((a, b) => a - b);
    return values.length ? values[Math.floor(values.length / 2)] : DEFAULT_RATIOS[system];
  }

  const applyRatio = () => {
    const ratio = tab === 'all' ? 1 : ratioFor(tab);
    grids.recent.style.setProperty('--ratio', ratio);
    grids.main.style.setProperty('--ratio', ratio);
  };

  // ---------- Rendering ----------

  const element = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  };

  function createCard(key) {
    const card = element('button', 'card');
    card.type = 'button';
    card.dataset.key = key;
    card.append(element('span', 'art'));
    return card;
  }

  function updateCard(card, game) {
    card.dataset.id = game.id;
    card.dataset.system = game.system;
    const state = running.get(game.id)?.state;
    card.classList.toggle('launching', state === 'launching');
    const label = state === 'launching' ? 'Launching' : state === 'running' ? 'Running' : '';
    card.setAttribute('aria-label', [game.title, SYSTEM_NAMES[game.system], label].filter(Boolean).join(', '));

    let badge = card.querySelector('.state');
    if (!label) badge?.remove();
    else {
      if (!badge) card.append(badge = element('span', 'state'));
      badge.textContent = label;
    }

    // Only rebuild the art when it changes, so images never flicker on rescan.
    const signature = JSON.stringify([game.cover, coverRevision.get(game.id) || 0, game.title, game.system]);
    if (card.dataset.art === signature) return;
    card.dataset.art = signature;

    const art = card.querySelector('.art');
    const placeholder = element('span', 'placeholder');
    placeholder.append(element('span', 'name', game.title), element('span', 'tag', SHORT_NAMES[game.system] || game.system));
    art.replaceChildren(placeholder);
    if (!game.cover) return;

    const image = element('img', 'loading');
    image.alt = '';
    image.loading = 'lazy';
    image.decoding = 'async';
    image.draggable = false;
    image.addEventListener('load', () => {
      // Size the box from the art itself so it is as large as the cell allows.
      const ratio = image.naturalWidth / image.naturalHeight || 1;
      image.style.width = `min(100cqw, calc(100cqh * ${ratio}))`;
      image.style.height = 'auto';
      image.classList.remove('loading');
      ratios.set(game.cover, { system: game.system, ratio });
      applyRatio();
    });
    image.addEventListener('error', () => image.remove());
    const revision = coverRevision.get(game.id);
    image.src = backend.core.convertFileSrc(game.cover) + (revision ? `?v=${revision}` : '');
    art.prepend(image);
  }

  // Keyed update: existing cards stay in place, which keeps focus and scroll position.
  function fillGrid(section, list) {
    const grid = grids[section];
    const existing = new Map([...grid.children].map(c => [c.dataset.key, c]));
    list.forEach((game, index) => {
      const key = `${section}:${game.id}`;
      const card = existing.get(key) || createCard(key);
      existing.delete(key);
      updateCard(card, game);
      if (grid.children[index] !== card) grid.insertBefore(card, grid.children[index] || null);
    });
    existing.forEach(card => card.remove());
  }

  const byTitle = (a, b) => a.title.localeCompare(b.title, undefined, { numeric: true, sensitivity: 'base' });
  const fold = text => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

  function visibleGames() {
    const words = fold(search.value).split(/\s+/).filter(Boolean);
    return games
      .filter(g => tab === 'all' || g.system === tab)
      .filter(g => words.every(w => fold(g.title).includes(w)))
      .sort(byTitle);
  }

  function recentGames() {
    if (tab !== 'all' || search.value.trim()) return [];
    const columns = Math.max(1, Math.floor((scroller.clientWidth - 40 + 18) / (clampSize(currentSettings().cover_size) + 18)));
    return games.filter(g => g.last_played).sort((a, b) => b.last_played - a.last_played).slice(0, Math.min(6, columns));
  }

  const cards = () => [...scroller.querySelectorAll('.card')];
  const cardFor = key => cards().find(c => c.dataset.key === key);
  const gameById = id => games.find(g => g.id === id);
  const selectedGame = () => gameById(cardFor(selected)?.dataset.id);

  function render() {
    const top = scroller.scrollTop;
    const focused = document.activeElement?.closest?.('.card')?.dataset.key;

    document.querySelectorAll('.tab').forEach(button => {
      const id = button.dataset.tab;
      button.setAttribute('aria-current', id === tab ? 'page' : 'false');
      const count = id === 'all' ? games.length : games.filter(g => g.system === id).length;
      button.querySelector('.count').textContent = loaded ? count : '';
    });

    const list = visibleGames();
    const recent = recentGames();
    applyRatio();
    fillGrid('recent', recent);
    fillGrid('main', list);
    $('recent-section').hidden = !recent.length;
    $('main-section').hidden = !list.length;
    $('main-heading').textContent = search.value.trim() ? `Results (${list.length})`
      : tab === 'all' ? 'All games' : SYSTEM_NAMES[tab];
    $('search-clear').hidden = !search.value;

    renderNotice(list);
    renderEmpty(list);

    // Keep the selection; if its card is gone, follow the game, else take the first.
    if (!cardFor(selected)) {
      const id = selected?.slice(selected.indexOf(':') + 1);
      selected = (cardFor(`main:${id}`) || cards()[0])?.dataset.key || (loaded ? null : selected);
    }
    renderSelection();

    if (focused) (cardFor(focused) || cardFor(selected))?.focus({ preventScroll: true });
    scroller.scrollTop = top;
  }

  function renderNotice(list) {
    const missing = tab !== 'all' && list.length && !settings.emulators?.[tab];
    $('notice').hidden = !missing;
    $('notice').textContent = !missing ? ''
      : tab === 'switch' ? 'No Switch emulator is set. Install Ryubing, then add its path in Settings.'
      : `No ${SHORT_NAMES[tab]} emulator is set. Add its path in Settings.`;
  }

  let emptyAction = null;
  function renderEmpty(list) {
    $('empty').hidden = list.length > 0;
    if (list.length) return;
    let title, text, label = '';
    emptyAction = null;
    if (loadError) {
      [title, text, label] = ['Could not load your library', loadError, 'Try again'];
      emptyAction = () => rescan({ covers: true });
    } else if (!loaded || (!games.length && scanning)) {
      [title, text] = ['Loading your library', 'Looking for games.'];
    } else if (search.value.trim()) {
      [title, text, label] = ['No matches', `Nothing here matches "${search.value.trim()}".`, 'Clear search'];
      emptyAction = clearSearch;
    } else if (tab === 'switch') {
      [title, label] = ['No Switch games yet', 'Open settings'];
      text = settings.emulators?.switch
        ? 'Put .nsp or .xci files in one of your ROM folders. They appear here automatically.'
        : 'Switch needs Ryubing, which is not set up. Once installed, set its path in Settings and put .nsp or .xci files in a ROM folder.';
      emptyAction = openSettings;
    } else if (!settings.rom_dirs?.length) {
      [title, text, label] = ['Add your games', 'Choose the folder where your ROMs are kept.', 'Open settings'];
      emptyAction = openSettings;
    } else {
      title = tab === 'all' ? 'No games found' : `No ${SHORT_NAMES[tab]} games found`;
      text = `Put games in ${settings.rom_dirs.join(', ')} or add another folder. New files appear automatically.`;
      label = 'Open settings';
      emptyAction = openSettings;
    }
    $('empty-title').textContent = title;
    $('empty-text').textContent = text;
    $('empty-action').textContent = label;
    $('empty-action').hidden = !label;
  }

  function formatPlayTime(seconds) {
    if (!seconds) return 'Not played yet';
    if (seconds < 60) return 'Less than a minute played';
    const hours = Math.floor(seconds / 3600);
    const minutes = Math.floor((seconds % 3600) / 60);
    return `${hours ? `${hours} h ` : ''}${minutes} min played`;
  }

  function formatLastPlayed(unix) {
    if (!unix) return 'Never played';
    const date = new Date(unix * 1000);
    const midnight = d => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    const days = Math.round((midnight(new Date()) - midnight(date)) / 86400000);
    const when = days <= 0 ? 'today' : days === 1 ? 'yesterday'
      : date.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
    return `Last played ${when}`;
  }

  function renderSelection() {
    cards().forEach(c => {
      const on = c.dataset.key === selected;
      c.classList.toggle('selected', on);
      c.tabIndex = on ? 0 : -1;
    });
    const game = selectedGame();
    $('info-title').textContent = game?.title || '';
    $('info-meta').textContent = game
      ? [SYSTEM_NAMES[game.system] || game.system, formatPlayTime(game.play_seconds), formatLastPlayed(game.last_played)].join('  ·  ')
      : '';
    const state = game && running.get(game.id)?.state;
    const play = $('play');
    play.hidden = !game;
    play.disabled = !!state;
    play.textContent = state === 'launching' ? 'Launching…' : state === 'running' ? 'Running' : 'Play';
  }

  function select(key, { focus = false } = {}) {
    selected = key;
    renderSelection();
    const card = cardFor(key);
    if (card && focus) {
      card.focus({ preventScroll: true });
      card.scrollIntoView({ block: 'nearest' });
    }
  }

  // ---------- Actions ----------

  async function launch(id) {
    if (!gameById(id) || running.has(id) || [...running.values()].some(r => r.state === 'launching')) return;
    const entry = { state: 'launching' };
    running.set(id, entry);
    render();
    try {
      await invoke('launch_game', { id });
      // The game may already have exited, in which case the entry is gone.
      if (running.get(id) === entry) entry.state = 'running';
    } catch (e) {
      if (running.get(id) === entry) running.delete(id);
      toast(String(e));
    }
    render();
  }

  let coverBusy = false;
  async function changeCover(id, command) {
    if (coverBusy) return;
    coverBusy = true;
    try {
      await libraryCommand(command, { id });
      coverRevision.set(id, (coverRevision.get(id) || 0) + 1);
      render();
    } catch (e) {
      if (!/cancel/i.test(String(e))) toast(String(e));
    } finally {
      coverBusy = false;
    }
  }

  function toast(message) {
    const host = $('toasts');
    if ([...host.children].some(t => t.firstChild.textContent === message)) return;
    const node = element('div', 'toast');
    const close = element('button', '', '×');
    close.type = 'button';
    close.setAttribute('aria-label', 'Dismiss');
    close.addEventListener('click', () => node.remove());
    node.append(element('span', '', message), close);
    host.append(node);
    while (host.children.length > 3) host.firstChild.remove();
    setTimeout(() => node.remove(), 7000);
  }

  function setTab(next) {
    if (next === tab) return;
    const hadFocus = !!document.activeElement?.closest?.('.card');
    tab = next;
    selected = null;
    scroller.scrollTop = 0;
    render();
    scroller.scrollTop = 0;
    if (hadFocus) select(selected, { focus: true });
  }

  function searchChanged() {
    selected = null;
    render();
    scroller.scrollTop = 0;
  }

  function clearSearch() {
    search.value = '';
    searchChanged();
    select(selected, { focus: true });
  }

  // ---------- Context menu ----------

  const menuLayer = $('menu-layer');
  const menu = $('menu');
  let menuId = null;
  const menuItems = () => [...menu.querySelectorAll('button:enabled')];

  function openMenu(card, x, y) {
    const game = gameById(card.dataset.id);
    if (!game) return;
    menuId = game.id;
    select(card.dataset.key, { focus: true });
    menu.querySelector('[data-action="reset-cover"]').disabled = !game.cover;
    menuLayer.hidden = false;
    const box = card.getBoundingClientRect();
    if (!x && !y) [x, y] = [box.left + 20, box.top + 20];
    menu.style.left = `${Math.max(8, Math.min(x, innerWidth - menu.offsetWidth - 8))}px`;
    menu.style.top = `${Math.max(8, Math.min(y, innerHeight - menu.offsetHeight - 8))}px`;
    menuItems()[0].focus();
  }

  function closeMenu() {
    if (menuLayer.hidden) return;
    menuLayer.hidden = true;
    cardFor(selected)?.focus({ preventScroll: true });
  }

  menu.addEventListener('click', event => {
    const action = event.target.closest('button')?.dataset.action;
    if (!action) return;
    const id = menuId;
    closeMenu();
    if (action === 'rename') openRename(id);
    else changeCover(id, action === 'set-cover' ? 'set_cover' : 'reset_cover');
  });
  menuLayer.addEventListener('click', event => { if (event.target === menuLayer) closeMenu(); });

  function menuKey(event) {
    const items = menuItems();
    const index = items.indexOf(document.activeElement);
    const step = { ArrowDown: 1, ArrowUp: -1, Tab: event.shiftKey ? -1 : 1 }[event.key];
    if (step) items[(index + step + items.length) % items.length].focus();
    else if (event.key === 'Home') items[0].focus();
    else if (event.key === 'End') items[items.length - 1].focus();
    else if (event.key === 'Escape') closeMenu();
    else return;
    event.preventDefault();
  }

  // ---------- Rename dialog ----------

  const renameDialog = $('rename-dialog');
  let renameId = null;

  function openRename(id) {
    const game = gameById(id);
    if (!game) return;
    renameId = id;
    $('rename-input').value = game.title;
    $('rename-file').textContent = game.file_name;
    $('rename-error').textContent = '';
    renameDialog.showModal();
    $('rename-input').select();
  }

  $('rename-form').addEventListener('submit', async event => {
    event.preventDefault();
    const title = $('rename-input').value.trim();
    if (!title) { $('rename-error').textContent = 'Enter a title.'; return; }
    try {
      await libraryCommand('rename_game', { id: renameId, title });
      renameDialog.close();
    } catch (e) {
      $('rename-error').textContent = String(e);
    }
  });
  $('rename-cancel').addEventListener('click', () => renameDialog.close());
  renameDialog.addEventListener('close', () => select(selected, { focus: true }));

  // ---------- Settings panel ----------

  const settingsDialog = $('settings-dialog');
  const emulatorInputs = [...document.querySelectorAll('[data-emulator]')];
  let draftLook = null;
  const currentSettings = () => draftLook || settings;

  function addDirRow(path = '') {
    const row = element('div', 'dir');
    const input = element('input');
    input.type = 'text';
    input.value = path;
    input.placeholder = 'Full folder path';
    input.spellcheck = false;
    input.setAttribute('aria-label', 'ROM folder');
    const remove = element('button', 'btn small', 'Remove');
    remove.type = 'button';
    remove.addEventListener('click', () => { row.remove(); $('add-dir').focus(); });
    row.append(input, remove);
    $('rom-dirs').append(row);
    return input;
  }

  function openSettings() {
    if (settingsDialog.open) return;
    $('rom-dirs').replaceChildren();
    (settings.rom_dirs?.length ? settings.rom_dirs : ['']).forEach(addDirRow);
    emulatorInputs.forEach(i => { i.value = settings.emulators?.[i.dataset.emulator] || ''; });
    fillThemePicker(settings.theme);
    $('accent').value = /^#[0-9a-f]{6}$/i.test(settings.accent) ? settings.accent : parseTheme(settings.theme).colors.accent;
    $('cover-size').value = clampSize(settings.cover_size);
    $('cover-size-value').textContent = `${$('cover-size').value} px`;
    $('settings-error').textContent = '';
    $('settings-save').disabled = false;
    settingsDialog.showModal();
    $('rom-dirs').querySelector('input').focus();
  }

  const readLook = () => ({
    theme: `${settingsDialog.querySelector('[name="style"]:checked').value}:${settingsDialog.querySelector('[name="palette"]:checked').value}`,
    accent: $('accent').value,
    cover_size: Number($('cover-size').value),
  });

  // Live preview of appearance; Cancel restores the saved values.
  function preview(event) {
    if (!event.target.matches('[name="style"], [name="palette"], #accent, #cover-size')) return;
    // A new style or colour set brings its own accent; the picker can still override it.
    const style = settingsDialog.querySelector('[name="style"]:checked').value;
    if (event.target.name === 'style') fillPalettes(style, Object.keys(THEMES[style].palettes)[0]);
    if (event.target.name === 'style' || event.target.name === 'palette') {
      $('accent').value = THEMES[style].palettes[settingsDialog.querySelector('[name="palette"]:checked').value].accent;
    }
    draftLook = readLook();
    $('cover-size-value').textContent = `${draftLook.cover_size} px`;
    applyAppearance(draftLook);
    render();
  }
  $('settings-form').addEventListener('input', preview);

  $('add-dir').addEventListener('click', () => addDirRow().focus());

  $('settings-form').addEventListener('submit', async event => {
    event.preventDefault();
    // "Copy as path" in Explorer wraps the path in quotes.
    const clean = value => value.trim().replace(/^"(.*)"$/, '$1');
    const emulators = Object.assign({}, settings.emulators);
    emulatorInputs.forEach(input => {
      const path = clean(input.value);
      if (path) emulators[input.dataset.emulator] = path;
      else delete emulators[input.dataset.emulator];
    });
    const next = Object.assign({}, settings, readLook(), {
      rom_dirs: [...$('rom-dirs').querySelectorAll('input')].map(i => clean(i.value)).filter(Boolean),
      emulators,
    });
    const before = knownIds();
    $('settings-save').disabled = true;
    $('settings-error').textContent = '';
    try {
      const library = await libraryCommand('save_settings', { settings: next });
      draftLook = null;
      settingsDialog.close();
      if (library.games.some(g => !before.has(g.id))) fetchCovers();
    } catch (e) {
      $('settings-error').textContent = String(e);
      if (!settingsDialog.open) toast(String(e));
    } finally {
      $('settings-save').disabled = false;
    }
  });
  function revertPreview() {
    draftLook = null;
    applyAppearance(settings);
    render();
  }
  // Revert straight away on Cancel; the close event (also Esc) arrives a frame later.
  $('settings-cancel').addEventListener('click', () => { settingsDialog.close(); revertPreview(); });
  settingsDialog.addEventListener('close', revertPreview);

  // ---------- Input ----------

  scroller.addEventListener('click', event => {
    const card = event.target.closest('.card');
    if (!card) return;
    select(card.dataset.key);
    // The second click of a double click must not start anything.
    if (event.detail <= 1) launch(card.dataset.id);
  });
  scroller.addEventListener('focusin', event => {
    const card = event.target.closest('.card');
    if (card && card.dataset.key !== selected) select(card.dataset.key);
  });
  document.addEventListener('contextmenu', event => {
    if (event.target.matches('input[type="text"]')) return;
    event.preventDefault();
    if (!menuLayer.hidden) {
      if (event.target === menuLayer) closeMenu();
      return;
    }
    if (renameDialog.open || settingsDialog.open) return;
    const card = event.target.closest('.card') || (event.clientX || event.clientY ? null : cardFor(selected));
    if (card) openMenu(card, event.clientX, event.clientY);
  });

  $('play').addEventListener('click', event => {
    const game = selectedGame();
    if (game && event.detail <= 1) launch(game.id);
  });
  $('tabs').addEventListener('click', event => {
    const button = event.target.closest('.tab');
    if (button) setTab(button.dataset.tab);
  });
  search.addEventListener('input', searchChanged);
  $('search-clear').addEventListener('click', () => { clearSearch(); search.focus(); });
  $('rescan').addEventListener('click', () => rescan({ covers: true }));
  $('open-settings').addEventListener('click', openSettings);
  $('empty-action').addEventListener('click', () => emptyAction?.());

  // Up and down go to the nearest card in the adjacent row, across both sections.
  function move(direction) {
    const all = cards();
    if (!all.length) return;
    const index = all.findIndex(c => c.dataset.key === selected);
    let target = all[0];
    if (index >= 0) {
      if (direction === 'ArrowLeft') target = all[Math.max(0, index - 1)];
      else if (direction === 'ArrowRight') target = all[Math.min(all.length - 1, index + 1)];
      else if (direction === 'Home') target = all[0];
      else if (direction === 'End') target = all[all.length - 1];
      else {
        const rows = [];
        all.forEach(card => {
          const last = rows[rows.length - 1];
          const previous = last?.[last.length - 1];
          if (previous && previous.parentNode === card.parentNode && previous.offsetTop === card.offsetTop) last.push(card);
          else rows.push([card]);
        });
        const row = rows.findIndex(r => r.includes(all[index]));
        const next = rows[row + (direction === 'ArrowDown' ? 1 : -1)];
        const x = all[index].offsetLeft;
        target = next
          ? next.reduce((a, b) => Math.abs(b.offsetLeft - x) < Math.abs(a.offsetLeft - x) ? b : a)
          : all[index];
      }
    }
    select(target.dataset.key, { focus: true });
    // At the first row, show the heading above it too.
    if (target === all[0]) scroller.scrollTop = 0;
  }

  const NAVIGATION = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'];

  document.addEventListener('keydown', event => {
    const { key } = event;
    if (!menuLayer.hidden) return menuKey(event);
    if (renameDialog.open || settingsDialog.open) return;

    if (event.ctrlKey && !event.altKey) {
      const next = TABS[Number(key) - 1];
      if (next) { event.preventDefault(); setTab(next); }
      else if (key.toLowerCase() === 'f') { event.preventDefault(); search.select(); }
      return;
    }
    if (event.altKey || event.metaKey) return;

    const inSearch = event.target === search;
    const onCard = !!event.target.closest?.('.card');
    const onControl = !onCard && !inSearch && !!event.target.closest?.('button');

    if (key === 'Escape') {
      event.preventDefault();
      if (search.value) clearSearch();
      else if (inSearch) select(selected, { focus: true });
    } else if (key === 'F2') {
      event.preventDefault();
      const game = selectedGame();
      if (game) openRename(game.id);
    } else if (key === 'Enter') {
      // A focused toolbar button keeps its own Enter behaviour.
      if (onControl) return;
      event.preventDefault();
      const game = selectedGame();
      if (game && !event.repeat) launch(game.id);
    } else if (NAVIGATION.includes(key)) {
      if (inSearch) {
        if (key !== 'ArrowDown') return;
        event.preventDefault();
        select(selected, { focus: true });
        return;
      }
      event.preventDefault();
      move(key);
    } else if (!inSearch && key.length === 1 && key !== ' ') {
      // Focusing during keydown sends the character into the search box.
      search.focus();
      search.setSelectionRange(search.value.length, search.value.length);
    }
  });

  window.addEventListener('focus', () => { if (loaded) rescan(); });
  window.addEventListener('blur', closeMenu);
  window.addEventListener('resize', () => { closeMenu(); render(); });
  scroller.addEventListener('wheel', closeMenu, { passive: true });

  // ---------- Start ----------

  async function listen() {
    await backend.event.listen('game-exited', ({ payload }) => {
      running.delete(payload.id);
      if (payload.error) toast(payload.error);
      render();
      refreshSoon();
    });
    await backend.event.listen('cover-updated', ({ payload }) => {
      coverRevision.set(payload.id, (coverRevision.get(payload.id) || 0) + 1);
      refreshSoon();
    });
  }

  async function start() {
    render();
    await listen().catch(e => toast(`Live updates unavailable: ${e}`));
    try {
      await libraryCommand('get_library');
    } catch (e) {
      toast(String(e));
    }
    await rescan({ covers: true });
    if (document.activeElement === document.body && !settingsDialog.open) select(selected, { focus: true });
  }

  start();
})();
