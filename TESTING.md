# v1.3: what to do next

Build: `cd src-tauri`, then `cargo run --release`.

## Test by hand
- [ ] Close the window during a game, then click the tray icon: the window comes back.
- [ ] Tray **Quit** during a game: the time played so far is saved and the emulator stays open.
- [ ] Play one real game each in mGBA and melonDS, closing the launcher mid-game.
- [ ] Switch (Ryubing) and 3DS (Azahar) games with the real emulators.
- [ ] A real controller.
- [ ] A slow or network ROM folder: the window stays responsive.
- [ ] Move a ROM to another folder: play time and cover stay.
- [ ] macOS: everything. It has not been run on real hardware.

## Already checked in the running app (stand-in emulator)
Closing during a game and reopening the exe, play time saved, exit after a hidden game ends, window returning with the error when the emulator fails, empty rename, themes window open while closing.

## Release when the list passes
1. Date the v1.3 entry in `CHANGELOG.md`.
2. Merge `v1.3` into `main`.
3. `git tag v1.3` and push the tag. GitHub builds and publishes the release.

## Later ideas
- Tests for `ui/` (needs Node.js, which was not installed).
- A move seen across two scans (copy, then delete) does not keep the game's data.
