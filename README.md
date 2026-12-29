<p align="center">
  <img src="docs/icon.png" alt="Emu Launcher icon" width="128">
</p>

<h1 align="center">Emu Launcher</h1>

<p align="center">A small game library for your emulators on Windows.<br>Click a game and the right emulator starts it.</p>

![The library in the Clean style](docs/screenshots/library.png)

<sub>Screenshots use made-up game names with placeholder covers. With real GBA and DS games, box art is downloaded for you.</sub>

Emu Launcher is not an emulator. It starts the ones you already have. No games, emulators, BIOS files or keys are included.

## Download

Get [**emu-launcher.exe**](https://github.com/MappleID/emu-launcher/releases/latest/download/emu-launcher.exe) from the latest release and run it. There is no installer. It uses Microsoft Edge WebView2, which Windows 11 includes.

To check the download, save [emu-launcher.exe.sha256](https://github.com/MappleID/emu-launcher/releases/latest/download/emu-launcher.exe.sha256) in the same folder and run this in PowerShell there. It should print `True`:

```powershell
(Get-FileHash .\emu-launcher.exe -Algorithm SHA256).Hash -eq (-split (Get-Content .\emu-launcher.exe.sha256))[0]
```

The exe is not code-signed, so Windows SmartScreen will likely warn you the first time. If you trust the download, choose **More info**, then **Run anyway**.

## Supported systems

| System | Emulator | Game files | Status |
|---|---|---|---|
| Game Boy Advance | [mGBA](https://mgba.io) | `.gba` | Tested |
| Nintendo DS | [melonDS](https://melonds.kuribo64.net) | `.nds` `.dsi` `.srl` | Should work |
| Switch | [Ryubing](https://ryujinx.app) | `.nsp` `.xci` | Not tested |

Tested on Windows 11, 64-bit.

## Set up

On first run it looks in `Documents\Emulators`. A layout like this needs no setup:

```
Documents\Emulators\
  mGBA\mGBA.exe
  melonDS\melonDS.exe
  roms\
    My Game (USA).gba
    Another Game (Europe).nds
```

Anywhere else works too: open **Settings** (top right), add your ROM folders and set the path to each emulator. For example:

| Setting | Example |
|---|---|
| ROM folder | `D:\Games\ROMs` |
| Game Boy Advance | `D:\Games\mGBA\mGBA.exe` |
| Nintendo DS | `D:\Games\melonDS\melonDS.exe` |

Folders are searched including subfolders. New games appear when you return to the window.

## Names and box art

Titles come from the file name, without the bracketed tags:

| File | Shown as |
|---|---|
| `My Game (USA).gba` | My Game |
| `My Game 2 (USA, Europe) (NDSi Enhanced).nds` | My Game 2 |

GBA and DS box art comes from [libretro thumbnails](https://thumbnails.libretro.com), matched by name, so [No-Intro](https://no-intro.org) style file names work best. Right-click a game to **Rename** it, **Change cover** or **Reset cover**. Switch games have no automatic art; pick your own with **Change cover**.

## Keys

| Action | Input |
|---|---|
| Play | Click, or Enter |
| Move | Arrows, Home, End |
| Search | Just type |
| Clear search | Esc |
| All / GBA / DS / Switch | Ctrl+1 to Ctrl+4 |
| Rename | F2 |
| Rename or change cover | Right-click |

## Themes

Pick a style and a color set in Settings. It previews as you click.

| Style | Feel | Colors |
|---|---|---|
| Clean | Flat and quiet | Midnight, Daylight, OLED, Nord |
| Tactile | Raised buttons that press down | Graphite, Console grey, Walnut, Forest |
| Bubbly | Round shapes and bouncy hover | Bubblegum, Mint soda, Grape, Peach |
| Retro | Square corners and hard shadows | Pocket, Arcade, Terminal |

| Tactile (Console grey) | Bubbly (Bubblegum) |
|---|---|
| ![Tactile style](docs/screenshots/tactile.png) | ![Bubbly style](docs/screenshots/bubbly.png) |
| **Retro (Arcade)** | **Settings** |
| ![Retro style](docs/screenshots/retro.png) | ![Settings panel](docs/screenshots/settings.png) |

## Build from source

You need Windows, a recent stable [Rust toolchain](https://rustup.rs) and the Visual Studio C++ Build Tools. Node.js is not needed.

```powershell
git clone https://github.com/MappleID/emu-launcher.git
cd emu-launcher\src-tauri
cargo run --release
```

The built program is `src-tauri\target\release\emu-launcher.exe`.

### Project layout

```
src-tauri\src\
  model.rs     systems, settings and game types
  library.rs   folder scanning and saved data
  launch.rs    starting emulators, play time
  art.rs       box art
ui\            the window: HTML, CSS and JavaScript
```

### Adding a color set

Add one line to a style in [`ui/themes.js`](ui/themes.js). The colors are background, surface, raised, hover, line, text, muted text and accent:

```js
sunset: colors('Sunset', true, '#1e1420 #2a1c2e #3a2740 #483250 #4a3352 #ffeef2 #c3a0b4 #ff7e5f'),
```

### Adding a system

1. Add an entry to `SYSTEMS` in [`model.rs`](src-tauri/src/model.rs):

   ```rust
   System { id: "snes", extensions: &["sfc"], emulator_exe: "snes9x-x64.exe", launch_args: &["-fullscreen"], libretro_name: Some("Nintendo - Super Nintendo Entertainment System") },
   ```

2. Add its tab and settings field in [`ui/index.html`](ui/index.html).
3. Add its name to `TABS`, `SYSTEM_NAMES`, `SHORT_NAMES` and `DEFAULT_RATIOS` in [`ui/app.js`](ui/app.js).

This example is untested; check your emulator's command-line options.

## Your data

Settings, play time and covers are saved in `%APPDATA%\local.emulauncher`. To remove Emu Launcher, delete the exe, that folder and `%LOCALAPPDATA%\local.emulauncher`.

The only network use is downloading box art from libretro thumbnails.

## License

Emu Launcher is released under the [MIT License](LICENSE). Each release also has an `emu-launcher-licenses.txt` with the notices for the libraries built into the exe.

This project is not affiliated with Nintendo or with the mGBA, melonDS or Ryubing projects. Box art belongs to its owners. Use games you have the right to use.
