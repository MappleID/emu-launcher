'use strict';
// Stand-in backend so the page works in a plain browser. Does nothing inside Tauri.
(() => {
  if (window.__TAURI__) return;

  const hour = 3600;
  const now = Math.floor(Date.now() / 1000);
  const game = (id, system, title, ext, last, seconds) => ({
    id, system, title,
    file_name: `${title}.${ext}`,
    path: `C:\\Games\\roms\\${title}.${ext}`,
    cover: null, custom_cover: false,
    last_played: last, play_seconds: seconds,
  });
  const library = {
    games: [
      game('emerald', 'gba', 'Lantern Isle', 'gba', now - 2 * hour, 45000),
      game('firered', 'gba', 'Copper Comet', 'gba', null, 0),
      game('platinum', 'ds', 'Tide and Timber', 'nds', now - 50 * hour, 7260),
      game('soulsilver', 'ds', 'Paper Kingdom', 'nds', null, 0),
      game('white', 'ds', 'Snowbound Post', 'nds', null, 0),
      game('white2', 'ds', 'Moth Parade', 'nds', null, 0),
      game('ruby', '3ds', 'Harbor of Glass', '3ds', null, 0),
    ],
    settings: {
      rom_dirs: ['C:\\Games\\roms'],
      emulators: { gba: 'C:\\Games\\mGBA\\mGBA.exe', ds: 'C:\\Games\\melonDS\\melonDS.exe' },
      theme: 'dark', accent: '#4f8cff', cover_size: 170,
    },
  };
  const handlers = {};
  const emit = (name, payload) => (handlers[name] || []).forEach(fn => fn({ payload }));
  const copy = () => JSON.parse(JSON.stringify(library));
  const find = id => library.games.find(g => g.id === id);

  // The themes window is a popup here; the two pages talk with postMessage.
  let popup = null;
  const send = (target, name, payload) => target?.postMessage({ mock: name, payload }, '*');
  addEventListener('message', ({ source, data }) => {
    if (!data?.mock || (source !== popup && source !== window.opener)) return;
    if (data.mock === 'save_look') Object.assign(library.settings, data.payload);
    else emit(data.mock, data.payload);
  });
  const passed = new URLSearchParams(location.search).get('look');
  if (passed) Object.assign(library.settings, JSON.parse(passed));

  const commands = {
    open_themes: () => {
      if (popup && !popup.closed) return popup.focus();
      const { theme, accent, cover_size } = library.settings;
      const look = encodeURIComponent(JSON.stringify({ theme, accent, cover_size }));
      popup = window.open(`themes.html?look=${look}`, 'themes', 'width=440,height=700');
      if (!popup) throw 'The browser blocked the themes window.';
      const watch = setInterval(() => {
        if (!popup.closed) return;
        clearInterval(watch);
        emit('themes-closed');
      }, 200);
    },
    save_look: ({ look }) => { Object.assign(library.settings, look); send(window.opener, 'save_look', look); },
    close_themes: () => window.close(),
    get_library: copy,
    rescan: copy,
    fetch_covers: () => null,
    open_mods: () => null,
    save_settings: ({ settings }) => { library.settings = settings; return copy(); },
    rename_game: ({ id, title }) => {
      const g = find(id);
      g.title = title || g.file_name.replace(/\.[^.]+$/, '');
      return copy();
    },
    set_cover: copy,
    reset_cover: ({ id }) => { find(id).cover = null; return copy(); },
    launch_game: ({ id }) => new Promise((resolve, reject) => setTimeout(() => {
      const g = find(id);
      if (!library.settings.emulators[g.system]) return reject(`No emulator set for ${g.system}.`);
      resolve(null);
      setTimeout(() => {
        g.last_played = Math.floor(Date.now() / 1000);
        g.play_seconds += 60;
        emit('game-exited', { id, error: null });
      }, 4000);
    }, 600)),
  };

  window.__MOCK__ = {
    core: {
      invoke: (name, args) => Promise.resolve().then(() => commands[name](args)),
      convertFileSrc: path => path,
    },
    event: {
      emit: (name, payload) => Promise.resolve(send(window.opener, name, payload)),
      listen: (name, fn) => { (handlers[name] ||= []).push(fn); return Promise.resolve(() => {}); },
    },
  };
})();
