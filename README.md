<p align="center">
  <img src="docs/icon.png" alt="Emu Launcher icon" width="128">
</p>

<h1 align="center">Emu Launcher</h1>

<p align="center">A small game library for your emulators on Windows and macOS (experimental).<br>Click a game and the right emulator starts it.</p>

![The library](docs/screenshots/library.png)

Emu Launcher is not an emulator. It starts the ones you already have. No games, emulators, BIOS files or keys are included.

## Download

### Windows

Get [**emu-launcher.exe**](https://github.com/MappleID/emu-launcher/releases/latest/download/emu-launcher.exe) and run it. No installer. It uses Microsoft Edge WebView2, which Windows 11 includes.

The exe is not code-signed, so SmartScreen will likely warn you. If you trust it, choose **More info**, then **Run anyway**.

To check the download, save the [.sha256 file](https://github.com/MappleID/emu-launcher/releases/latest/download/emu-launcher.exe.sha256) next to it and run this (it should print `True`):

```powershell
(Get-FileHash .\emu-launcher.exe -Algorithm SHA256).Hash -eq (-split (Get-Content .\emu-launcher.exe.sha256))[0]
```

### macOS (experimental)

**The Mac version has not been tested on real hardware.** It is built and unit-tested on GitHub's Mac machines only, so the window, dialogs, emulator launching and controllers may not work. It needs macOS 13 or later and runs on Apple silicon and Intel.

1. Get [**emu-launcher-macos-universal.dmg**](https://github.com/MappleID/emu-launcher/releases/latest/download/emu-launcher-macos-universal.dmg) (available from the v1.3 release).
2. Open it and drag **Emu Launcher** to Applications.
3. Open the app. It is not signed with an Apple developer certificate or notarized, so macOS will block it. If you trust it, go to **System Settings > Privacy & Security** and choose **Open Anyway**.

To check the download, save the [.sha256 file](https://github.com/MappleID/emu-launcher/releases/latest/download/emu-launcher-macos-universal.dmg.sha256) next to it and run this in that folder (it should print `OK`):

```sh
shasum -a 256 -c emu-launcher-macos-universal.dmg.sha256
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

On a Mac, emulators (`mGBA.app`, `melonDS.app`, `Azahar.app`, `Ryujinx.app`) are looked for in `~/Documents/Emulators`, then `/Applications`, then `~/Applications`. Put games in `~/Documents/Emulators/roms`. The statuses above are for Windows; none of these emulators has been tested on a Mac.

Otherwise, open **Settings** and add your ROM folders and emulator paths (on a Mac, the `.app` path works). Subfolders are searched.

## Using it

| Action | Input |
|---|---|
| Play | Click, or Enter |
| Move | Arrows, Home, End |
| Search | Just type (Esc clears) |
| Switch tabs | Ctrl+1 to Ctrl+5 |
| Rename (save an empty title to restore the original) | F2 |
| Rename, change cover, open mod folder | Right-click |

On a Mac, use Cmd instead of Ctrl, Return for Enter, and fn+F2 to rename.

Closing the window while a game runs keeps the launcher in the system tray so it can still record play time. Click the tray icon, open the launcher again, or (on a Mac) click its Dock icon to get the window back. If it is still hidden when the game ends, the launcher exits, unless the emulator failed or play time could not be saved: then the window comes back with the error. **Quit** in the tray menu saves the time played so far and exits; the emulator stays open. With no game running, closing the window quits. Only one copy of the launcher runs at a time.

Titles come from file names, without the bracketed tags. GBA, DS and 3DS box art is downloaded from [libretro thumbnails](https://thumbnails.libretro.com), so [No-Intro](https://no-intro.org) style names work best. Art that is not found is not looked for again until you press Rescan. Switch games need your own cover.

If you move a ROM to another folder, its play time, cover and title follow it, as long as one scan sees both the old file gone and the new one there, the file name and size are unchanged, and no other game could be the same one. They do not follow if the launcher scans while both copies exist (say you copy the file, switch to the launcher, then delete the original), or if the new copy is found while the old folder cannot be read.

## Controller

| Action | Button |
|---|---|
| Move | D-pad or left stick |
| Play, confirm | A (bottom button) |
| Back | B: dismisses a message, else clears the search. Closes menus and dialogs |
| Game menu | X (left button) |
| Switch tabs | LB, RB |
| Settings | Start |

In **Customize themes**, B cancels and closes the window. The controller is ignored while a game is running or the window is not focused. Typing, file dialogs and the accent color picker still need a mouse or keyboard.

Controller support has not yet been tried with a real controller.

## Mods

Right-click a game:

- **Switch and 3DS:** *Open mods folder* opens that game's folder in Ryubing or Azahar.
- **GBA:** *Open patch folder* shows the game file. Put a `.bps`, `.ups` or `.ips` patch with the same name next to it and mGBA applies it.
- **DS:** melonDS has no mod folder.

Folders open in Explorer, or Finder on a Mac. A portable emulator's own data folder is used if it has one. Otherwise the folder is under `%APPDATA%` on Windows and `~/Library/Application Support` on a Mac (`Ryujinx` or `Azahar`).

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

You need a recent stable [Rust toolchain](https://rustup.rs), plus the Visual Studio C++ Build Tools on Windows or the Xcode Command Line Tools (`xcode-select --install`) on a Mac.

```powershell
git clone https://github.com/MappleID/emu-launcher.git
cd emu-launcher/src-tauri
cargo run --release
```

Backend code is in `src-tauri\src`, the interface in `ui`.

- **New color set:** add a `set(...)` line in [`ui/themes.js`](ui/themes.js).
- **New system:** add it to `SYSTEMS` in [`model.rs`](src-tauri/src/model.rs), a tab and path field in [`ui/index.html`](ui/index.html), and its names in [`ui/app.js`](ui/app.js).

## Your data

Settings, play time and covers are in `%APPDATA%\local.emulauncher` on Windows and `~/Library/Application Support/local.emulauncher` on a Mac.

To uninstall:

- **Windows:** delete the exe, that folder and `%LOCALAPPDATA%\local.emulauncher`.
- **macOS:** delete the app from Applications, that folder, and any `local.emulauncher` folders in `~/Library/Caches` and `~/Library/WebKit`.

The only network use is downloading box art.

## License

[MIT](LICENSE). Not affiliated with Nintendo, mGBA, melonDS, Azahar or Ryubing. Box art belongs to its owners. Use games you have the right to use.
