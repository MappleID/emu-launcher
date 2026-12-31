//! Opening the folder where a game's emulator looks for mods, in Explorer or Finder.
use crate::model::Game;
#[cfg(windows)]
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Manager};

#[derive(Debug, PartialEq)]
enum Target {
    /// A folder to open, created first if missing.
    Folder(PathBuf),
    /// A file to show selected in its folder.
    Select(PathBuf),
}

#[derive(Debug)]
struct Plan {
    target: Target,
    /// Told to the user when the game's own folder could not be worked out.
    note: Option<String>,
}

/// The `.app` bundle that `emulator` is, or is a program of.
fn bundle_of(emulator: &Path) -> Option<&Path> {
    if crate::launch::is_bundle(emulator) {
        return Some(emulator);
    }
    // bundle/Contents/MacOS/program
    let bundle = emulator.ancestors().nth(3)?;
    (crate::launch::is_bundle(bundle) && emulator.parent() == Some(crate::launch::bundle_programs(bundle).as_path()))
        .then_some(bundle)
}

/// Where the emulator looks for its portable folder, in its order. On macOS that is beside the
/// `.app`; Ryubing (`portable`) looks inside it first, Azahar (`user`) does not.
fn portable_dirs(emulator: &Path, portable: &str, mac: bool) -> Vec<PathBuf> {
    let beside = |path: &Path| path.parent().filter(|dir| !dir.as_os_str().is_empty()).map(|dir| dir.join(portable));
    match bundle_of(emulator).filter(|_| mac) {
        Some(bundle) => {
            let inside = (portable == "portable").then(|| crate::launch::bundle_programs(bundle).join(portable));
            inside.into_iter().chain(beside(bundle)).collect()
        }
        None => beside(emulator).into_iter().collect(),
    }
}

/// The emulator's data folder: its portable folder if that exists, else `appdata/name`.
fn data_dir(emulator: Option<&Path>, portable: &str, appdata: Option<&Path>, name: &str) -> Result<PathBuf, String> {
    let mac = cfg!(target_os = "macos");
    let found = emulator.and_then(|emulator| portable_dirs(emulator, portable, mac).into_iter().find(|dir| dir.is_dir()));
    match found {
        Some(dir) => Ok(dir),
        None => appdata
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(|dir| dir.join(name))
            .ok_or_else(|| {
                let folder = if mac { "Application Support" } else { "AppData" };
                format!("Could not find your {folder} folder.")
            }),
    }
}

/// Where emulators keep their data when not portable: `%APPDATA%`, or on macOS
/// `~/Library/Application Support`.
fn app_data() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let home = std::env::var_os("HOME").filter(|home| !home.is_empty())?;
        Some(PathBuf::from(home).join("Library").join("Application Support"))
    } else {
        std::env::var_os("APPDATA").map(PathBuf::from)
    }
}

/// The base game's title id from a `[0100...]` tag; an update's or DLC's low 13 bits are cleared.
fn switch_title_id(file_name: &str) -> Option<u64> {
    crate::library::split_title(file_name).1.iter().find_map(|tag| {
        let tag = tag.trim();
        if tag.len() != 16 || !tag.starts_with("01") || !tag.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u64::from_str_radix(tag, 16).ok().map(|id| id & !0x1FFF)
    })
}

fn read_at<const N: usize>(file: &mut (impl Read + Seek), offset: u64) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

/// The program id in a 3DS ROM header: a cartridge image (NCSD) or a single partition (NCCH).
/// `None` for anything else, including compressed and truncated files.
fn three_ds_title_id(rom: &mut (impl Read + Seek)) -> Option<u64> {
    let start = match &read_at::<4>(rom, 0x100)? {
        // Partition 0, counted in 0x200-byte units.
        b"NCSD" => u64::from(u32::from_le_bytes(read_at(rom, 0x120)?)) * 0x200,
        _ => 0,
    };
    if &read_at::<4>(rom, start + 0x100)? != b"NCCH" {
        return None;
    }
    Some(u64::from_le_bytes(read_at(rom, start + 0x118)?)).filter(|&id| id != 0)
}

/// Decides what to show for `game`. Only reads from disk.
fn plan(game: &Game, emulator: Option<&Path>, appdata: Option<&Path>) -> Result<Plan, String> {
    let rom = Path::new(&game.path);
    if !rom.is_file() {
        return Err(format!("The game file for \"{}\" is missing: {}", game.title, rom.display()));
    }
    // The folder for one game, or the folder above it and why.
    let folder = |mods: PathBuf, id: Option<u64>, why: &str| match id {
        Some(id) => Plan { target: Target::Folder(mods.join(format!("{id:016X}"))), note: None },
        None => Plan {
            target: Target::Folder(mods),
            note: Some(format!("{why}, so the folder for all mods was opened. Mods go in a folder named after the game's title id.")),
        },
    };
    match game.system.as_str() {
        "switch" => {
            let data = data_dir(emulator, "portable", appdata, "Ryujinx")?;
            let id = switch_title_id(&game.file_name);
            Ok(folder(data.join("mods").join("contents"), id, "This file name has no title id"))
        }
        "3ds" => {
            let data = data_dir(emulator, "user", appdata, "Azahar")?;
            let id = File::open(rom).ok().and_then(|mut file| three_ds_title_id(&mut file));
            Ok(folder(data.join("load").join("mods"), id, "Could not read a title id from this file"))
        }
        // mGBA applies a patch with the game's name from the ROM's own folder.
        "gba" => Ok(Plan { target: Target::Select(rom.to_path_buf()), note: None }),
        _ => Err(format!("There is no mod folder for \"{}\".", game.title)),
    }
}

fn create(target: &Target) -> Result<(), String> {
    match target {
        Target::Folder(dir) => {
            fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))
        }
        Target::Select(_) => Ok(()),
    }
}

/// Explorer's command line. It splits on commas and wants the quotes around the path only, not
/// around `/select,` as `Command::arg` would put them, so this is passed through unescaped.
/// A Windows path cannot contain a quote.
#[cfg(windows)]
fn explorer_arg(target: &Target) -> Result<OsString, String> {
    let (prefix, path) = match target {
        Target::Folder(path) => ("\"", path),
        Target::Select(path) => ("/select,\"", path),
    };
    // Explorer needs a full path with backslashes.
    let path = std::path::absolute(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    let mut arg = OsString::from(prefix);
    arg.push(path);
    arg.push("\"");
    Ok(arg)
}

#[cfg(windows)]
fn reveal(target: &Target) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // Not waited for: Explorer's exit code is non-zero even when it works.
    Command::new("explorer")
        .raw_arg(explorer_arg(target)?)
        .spawn()
        .map_err(|e| format!("Could not open Explorer: {e}"))?;
    Ok(())
}

/// `open <folder>` shows a folder in Finder; `open -R <file>` shows a file selected in its folder.
#[cfg(not(windows))]
fn open_command(target: &Target) -> Command {
    let mut command = Command::new("open");
    match target {
        Target::Folder(path) => command.arg(path),
        Target::Select(path) => command.arg("-R").arg(path),
    };
    command
}

#[cfg(not(windows))]
fn reveal(target: &Target) -> Result<(), String> {
    // `open` returns as soon as Finder has been asked.
    let status = open_command(target).status().map_err(|e| format!("Could not open Finder: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Could not open Finder.".into())
    }
}

/// Returns a note for the user, if there is something to tell.
pub fn open(app: AppHandle, id: String) -> Result<Option<String>, String> {
    // Copy what is needed so the lock is not held during file work.
    let (game, emulator) = {
        let state = app.state::<crate::AppState>();
        let mut store = state.lock().unwrap_or_else(|e| e.into_inner());
        let game = store
            .game(&id)
            .cloned()
            .ok_or("That game is no longer in the library. Try rescanning.")?;
        let emulator = store.settings.emulators.get(&game.system).cloned();
        (game, emulator)
    };
    let emulator = emulator.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(Path::new);
    let plan = plan(&game, emulator, app_data().as_deref())?;
    create(&plan.target)?;
    reveal(&plan.target)?;
    Ok(plan.note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A temporary folder removed on drop.
    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Temp {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::SeqCst);
            let dir = std::env::temp_dir().join(format!("emu-mods-test-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
        fn file(&self, rel: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const ID: u64 = 0x0004_0000_0011_C400;

    fn put(bytes: &mut [u8], offset: usize, value: &[u8]) {
        bytes[offset..offset + value.len()].copy_from_slice(value);
    }

    fn ncch() -> Vec<u8> {
        let mut bytes = vec![0; 0x200];
        put(&mut bytes, 0x100, b"NCCH");
        put(&mut bytes, 0x118, &ID.to_le_bytes());
        bytes
    }

    /// A cartridge image with partition 0 at `units` x 0x200.
    fn ncsd(units: u32) -> Vec<u8> {
        let mut bytes = vec![0; 0x4000];
        put(&mut bytes, 0x100, b"NCSD");
        put(&mut bytes, 0x120, &units.to_le_bytes());
        bytes.extend(ncch());
        bytes
    }

    fn title_id(bytes: &[u8]) -> Option<u64> {
        three_ds_title_id(&mut Cursor::new(bytes))
    }

    fn game(system: &str, path: &Path) -> Game {
        Game {
            title: "Test".into(),
            system: system.into(),
            file_name: path.file_name().unwrap().to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
            ..Game::default()
        }
    }

    #[test]
    fn switch_id_comes_from_the_tag_with_the_low_bits_cleared() {
        let botw = "Zelda [01007EF00011E800][BASE][v1.5.0].nsp";
        assert_eq!(switch_title_id(botw), Some(0x0100_7EF0_0011_E000));
        assert_eq!(switch_title_id("Game (Europe) [01007ef00011e000].xci"), Some(0x0100_7EF0_0011_E000));
        assert_eq!(switch_title_id("DLC [01007EF00011FFFF].nsp"), Some(0x0100_7EF0_0011_E000));
        for none in ["Game.nsp", "Game [v0].nsp", "Game [01007EF00011E80].nsp", "Game [01007EF00011E80G].nsp",
            "Game [+1007EF00011E800].nsp", "Game 01007EF00011E800.nsp", "[01ééééééé].nsp"]
        {
            assert_eq!(switch_title_id(none), None, "{none}");
        }
    }

    #[test]
    fn reads_the_3ds_id_from_both_header_kinds() {
        assert_eq!(title_id(&ncch()), Some(ID));
        assert_eq!(title_id(&ncsd(0x20)), Some(ID));
    }

    #[test]
    fn rejects_malformed_3ds_headers() {
        assert_eq!(title_id(b""), None);
        assert_eq!(title_id(&[0; 0x200]), None);
        assert_eq!(title_id(&ncch()[..0x11C]), None, "cut off inside the id");
        assert_eq!(title_id(&ncsd(0x20)[..0x123]), None, "cut off inside the partition offset");
        assert_eq!(title_id(&ncsd(0)), None, "partition offset points back at the NCSD header");
        assert_eq!(title_id(&ncsd(0x10)), None, "no NCCH at the partition offset");
        assert_eq!(title_id(&ncsd(u32::MAX)), None, "partition past the end");
        let mut zero = ncch();
        put(&mut zero, 0x118, &[0; 8]);
        assert_eq!(title_id(&zero), None);
        let mut compressed = vec![0x5A; 0x400];
        put(&mut compressed, 0, b"Z3DS");
        assert_eq!(title_id(&compressed), None);
    }

    #[test]
    fn switch_uses_appdata_unless_a_portable_folder_exists() {
        let t = Temp::new();
        let rom = t.file("roms/Game [01007EF00011E800].nsp", b"");
        let exe = t.file("Ryubing/Ryujinx.exe", b"");
        let appdata = t.0.join("appdata");
        let target = |emulator| plan(&game("switch", &rom), emulator, Some(&appdata)).unwrap().target;
        let under = |data: PathBuf| Target::Folder(data.join("mods").join("contents").join("01007EF00011E000"));
        assert_eq!(target(None), under(appdata.join("Ryujinx")));
        assert_eq!(target(Some(exe.as_path())), under(appdata.join("Ryujinx")));
        let portable = t.0.join("Ryubing").join("portable");
        fs::create_dir(&portable).unwrap();
        assert_eq!(target(Some(exe.as_path())), under(portable));
    }

    #[test]
    fn three_ds_uses_appdata_unless_a_user_folder_exists() {
        let t = Temp::new();
        let rom = t.file("roms/Game.3ds", &ncsd(0x20));
        let exe = t.file("Azahar/azahar.exe", b"");
        let appdata = t.0.join("appdata");
        let target = |emulator| plan(&game("3ds", &rom), emulator, Some(&appdata)).unwrap().target;
        let under = |data: PathBuf| Target::Folder(data.join("load").join("mods").join("000400000011C400"));
        assert_eq!(target(Some(exe.as_path())), under(appdata.join("Azahar")));
        let user = t.0.join("Azahar").join("user");
        fs::create_dir(&user).unwrap();
        assert_eq!(target(Some(exe.as_path())), under(user));
    }

    #[test]
    fn without_an_id_opens_the_parent_folder_and_says_so() {
        let t = Temp::new();
        let appdata = t.0.join("appdata");
        for (system, name, mods) in [("switch", "Game.xci", "Ryujinx/mods/contents"), ("3ds", "Game.zcci", "Azahar/load/mods")] {
            let rom = t.file(name, b"not a header");
            let plan = plan(&game(system, &rom), None, Some(&appdata)).unwrap();
            assert_eq!(plan.target, Target::Folder(appdata.join(mods)));
            assert!(plan.note.unwrap().contains("title id"));
            create(&plan.target).unwrap();
            assert!(appdata.join(mods).is_dir());
        }
    }

    #[test]
    fn gba_selects_the_rom_and_other_cases_are_errors() {
        let t = Temp::new();
        let rom = t.file("Game.gba", b"");
        let selected = plan(&game("gba", &rom), None, None).unwrap();
        assert_eq!(selected.target, Target::Select(rom.clone()));
        create(&selected.target).unwrap();

        let error = |game: &Game, appdata| plan(game, None, appdata).unwrap_err();
        assert!(error(&game("ds", &rom), None).contains("no mod folder"));
        let missing = if cfg!(target_os = "macos") { "Application Support" } else { "AppData" };
        assert!(error(&game("switch", &rom), None).contains(missing));
        assert!(error(&game("gba", &t.0.join("gone.gba")), None).contains("is missing"));
        // A file where a folder is needed.
        let blocked = t.file("blocked", b"");
        let message = create(&Target::Folder(blocked.join("mods"))).unwrap_err();
        assert!(message.starts_with("Could not create"), "{message}");
    }

    #[test]
    fn mac_portable_folders_sit_beside_the_app() {
        let apps = Path::new("Apps");
        let bundle = apps.join("Emu.app");
        let program = bundle.join("Contents").join("MacOS").join("Emu");
        for emulator in [&bundle, &program] {
            assert_eq!(portable_dirs(emulator, "user", true), [apps.join("user")]);
            let inside = bundle.join("Contents").join("MacOS").join("portable");
            assert_eq!(portable_dirs(emulator, "portable", true), [inside, apps.join("portable")]);
        }
        let bare = apps.join("Emu");
        assert_eq!(portable_dirs(&bare, "portable", true), [apps.join("portable")]);
        // Elsewhere a bundle-like path means nothing special.
        assert_eq!(portable_dirs(&program, "user", false), [program.with_file_name("user")]);
    }

    #[cfg(not(windows))]
    #[test]
    fn asks_finder_to_open_or_select() {
        let path = PathBuf::from("/Volumes/My Roms/A, B (USA) [!].gba");
        let args = |target| open_command(&target).get_args().map(|a| a.to_os_string()).collect::<Vec<_>>();
        assert_eq!(args(Target::Folder(path.clone())), [path.as_os_str()]);
        assert_eq!(args(Target::Select(path.clone())), ["-R".as_ref(), path.as_os_str()]);
    }

    #[cfg(windows)]
    #[test]
    fn quotes_only_the_path_for_explorer() {
        let path = PathBuf::from(r"C:\My Roms\A, B (USA) [!] & %x%.gba");
        assert_eq!(
            explorer_arg(&Target::Select(path)).unwrap(),
            r#"/select,"C:\My Roms\A, B (USA) [!] & %x%.gba""#
        );
        let typed = PathBuf::from("C:/Emu,Folder/portable");
        assert_eq!(explorer_arg(&Target::Folder(typed)).unwrap(), r#""C:\Emu,Folder\portable""#);
    }
}
