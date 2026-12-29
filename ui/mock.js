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

  const commands = {
    get_library: copy,
    rescan: copy,
    fetch_covers: () => null,
    save_settings: ({ settings }) => { library.settings = settings; return copy(); },
    rename_game: ({ id, title }) => { find(id).title = title; return copy(); },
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
      listen: (name, fn) => { (handlers[name] ||= []).push(fn); return Promise.resolve(() => {}); },
    },
  };
})();
