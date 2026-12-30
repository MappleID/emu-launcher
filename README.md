<p align="center">
  <img src="docs/icon.png" alt="Emu Launcher icon" width="128">
</p>

<h1 align="center">Emu Launcher</h1>

<p align="center">A small game library for your emulators on Windows.<br>Click a game and the right emulator starts it.</p>

![The library](docs/screenshots/library.png)

Emu Launcher is not an emulator. It starts the ones you already have. No games, emulators, BIOS files or keys are included.

## Download

Get [**emu-launcher.exe**](https://github.com/MappleID/emu-launcher/releases/latest/download/emu-launcher.exe) and run it. No installer. It uses Microsoft Edge WebView2, which Windows 11 includes.

The exe is not code-signed, so SmartScreen will likely warn you. If you trust it, choose **More info**, then **Run anyway**.

To check the download, save the [.sha256 file](https://github.com/MappleID/emu-launcher/releases/latest/download/emu-launcher.exe.sha256) next to it and run this (it should print `True`):

```powershell
(Get-FileHash .\emu-launcher.exe -Algorithm SHA256).Hash -eq (-split (Get-Content .\emu-launcher.exe.sha256))[0]
```

## Setup

| System | Emulator | Game files | Status |
|---|---|---|---|
| Game Boy Advance | [mGBA](https://mgba.io) | `.gba` | Tested |
| Nintendo DS | [melonDS](https://melonds.kuribo64.net) | `.nds` `.dsi` `.srl` | Should work |
| Nintendo 3DS | [Azahar](https://azahar-emu.org) | `.3ds` `.cci` `.cxi` `.zcci` `.zcxi` `.3dsx` (decrypted) | Not tested |
| Switch | [Ryubing](https://ryujinx.app) | `.nsp` `.xci` | Not tested |

This layout needs no setup:

```
Documents\Emulators\
  mGBA\mGBA.exe
  melonDS\melonDS.exe
  roms\
```

Otherwise, open **Settings** and add your ROM folders and emulator paths. Subfolders are searched.

## Using it

| Action | Input |
|---|---|
| Play | Click, or Enter |
| Move | Arrows, Home, End |
| Search | Just type (Esc clears) |
| Switch tabs | Ctrl+1 to Ctrl+5 |
| Rename | F2 |
| Rename, change cover, open mod folder | Right-click |

Titles come from file names, without the bracketed tags. GBA, DS and 3DS box art is downloaded from [libretro thumbnails](https://thumbnails.libretro.com), so [No-Intro](https://no-intro.org) style names work best. Switch games need your own cover.

## Mods

Right-click a game:

- **Switch and 3DS:** *Open mods folder* opens that game's folder in Ryubing or Azahar.
- **GBA:** *Open patch folder* shows the game file. Put a `.bps`, `.ups` or `.ips` patch with the same name next to it and mGBA applies it.
- **DS:** melonDS has no mod folder.

## Themes

**Settings > Customize themes** opens a separate window and previews changes live.

- **Light or dark** for every color set
- **12 styles:** Clean, Tactile, Bubbly, Retro, Glass, Aero, Soft, Brutalist, Neon, Editorial, Sidebar, Big Screen
- **7 or 8 color sets** per style, plus your own accent color and cover size

| Glass | Editorial |
|---|---|
| ![Glass style](docs/screenshots/glass.png) | ![Editorial style](docs/screenshots/editorial.png) |
| **Retro** | **Customize themes** |
| ![Retro style](docs/screenshots/retro.png) | <img src="docs/screenshots/themes.png" alt="Theme window" width="300"> |

## Build from source

You need a recent stable [Rust toolchain](https://rustup.rs) and the Visual Studio C++ Build Tools.

```powershell
git clone https://github.com/MappleID/emu-launcher.git
cd emu-launcher\src-tauri
cargo run --release
```

Backend code is in `src-tauri\src`, the interface in `ui`.

- **New color set:** add a `set(...)` line in [`ui/themes.js`](ui/themes.js).
- **New system:** add it to `SYSTEMS` in [`model.rs`](src-tauri/src/model.rs), a tab and path field in [`ui/index.html`](ui/index.html), and its names in [`ui/app.js`](ui/app.js).

## Your data

Settings, play time and covers are in `%APPDATA%\local.emulauncher`. To uninstall, delete the exe, that folder and `%LOCALAPPDATA%\local.emulauncher`. The only network use is downloading box art.

## License

[MIT](LICENSE). Not affiliated with Nintendo, mGBA, melonDS, Azahar or Ryubing. Box art belongs to its owners. Use games you have the right to use.
