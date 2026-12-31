# Changelog

## v1.3 (unreleased)

### Added
- **Controller support:** move, play, open the game menu, switch tabs and use menus, dialogs and the theme window with a gamepad. Not yet tried with a real controller.
- **macOS version (experimental):** a universal `.dmg` for macOS 13 or later, not notarized. Not tested on real hardware.

### Fixed
- The Cancel button in Settings did nothing.

## v1.2 (2026-12-29)

### Added
- **3DS games** with Azahar, including their own tab and box art. Azahar support is not yet tested.
- **Mod folders:** right-click a Switch or 3DS game to open its mods folder, or a GBA game to open its patch folder.

### Changed
- Ctrl+1 to Ctrl+5 switch tabs (3DS is Ctrl+4, Switch is Ctrl+5).

### Fixed
- Switch cartridge images (`.xci`) with a bundled update were hidden.
- Ryubing is started with `--fullscreen`.

## v1.1 (2026-12-28)

Themes overhaul.

### Added
- **Light and dark switch:** every color set now has both versions.
- **Eight new styles:** Glass, Aero, Soft, Brutalist, Neon, Editorial, Sidebar and Big Screen.
- **More color sets** (at least seven per style), with a small preview of each style and set in Settings.

### Changed
- All covers are now the same square size. Art is never cropped: black bars fill the difference.
- Appearance moved from Settings into its own **Customize themes** window.
- The Daylight set is now the light version of Slate (formerly Midnight). OLED is now called Contrast.

## v1.0 (2026-12-28)

First release.

### Added
- **One library** for GBA, DS and Switch games, with system tabs, search and a "Recently played" row.
- **One click to play:** the right emulator starts in fullscreen.
- **Box art** for GBA and DS games, downloaded automatically, with your own image as an override.
- **Play time and last played** for each game.
- **Four styles** (Clean, Tactile, Bubbly, Retro) with several color sets each, plus a custom accent and cover size.

### Not yet tested
- Switch games and Ryubing.
- Windows 10.
- Libraries with hundreds of games.
