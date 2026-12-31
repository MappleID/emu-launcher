//! Scanning, settings and persistence.
use crate::model::{Game, Library, Settings, SYSTEMS};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf, MAIN_SEPARATOR};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FILE: &str = "library.json";
/// Folder levels below a rom folder that are scanned.
const ROM_DEPTH: usize = 8;
/// Folder levels below the emulators folder that are searched for executables.
const EMU_DEPTH: usize = 2;

pub struct Store {
    pub data_dir: PathBuf,
    pub settings: Settings,
    pub games: Vec<Game>,
    /// Game id -> title typed by the user.
    custom_titles: BTreeMap<String, String>,
    /// The user's Emulators folder, where emulators and first-run ROMs are looked for.
    emu_root: Option<PathBuf>,
    /// Further places emulators are auto-detected: the Applications folders on macOS.
    app_dirs: Vec<PathBuf>,
    /// Set when the saved file could be neither read nor backed up, so it must not be replaced.
    locked: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Saved {
    settings: Settings,
    games: Vec<Game>,
    custom_titles: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct SavedRef<'a> {
    settings: &'a Settings,
    games: &'a [Game],
    custom_titles: &'a BTreeMap<String, String>,
}

impl Store {
    pub fn load(data_dir: PathBuf) -> Store {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        let root = home.as_ref().map(|home| home.join("Documents").join("Emulators"));
        let app_dirs = if cfg!(target_os = "macos") {
            [Some(PathBuf::from("/Applications")), home.map(|home| home.join("Applications"))].into_iter().flatten().collect()
        } else {
            Vec::new()
        };
        Store::load_from(data_dir, root, app_dirs)
    }

    fn load_from(data_dir: PathBuf, emu_root: Option<PathBuf>, app_dirs: Vec<PathBuf>) -> Store {
        let (saved, locked) = read_saved(&data_dir.join(FILE));
        let first_run = saved.is_none();
        let saved = saved.unwrap_or_default();
        let mut store = Store {
            data_dir,
            settings: saved.settings,
            games: saved.games,
            custom_titles: saved.custom_titles,
            emu_root,
            app_dirs,
            locked,
        };
        if first_run {
            if let Some(roms) = store.emu_root.as_ref().map(|r| r.join("roms")).filter(|r| r.is_dir()) {
                store.settings.rom_dirs.push(roms.to_string_lossy().into_owned());
            }
        }
        if let Err(e) = store.rescan() {
            eprintln!("library: {e}");
        }
        store
    }

    pub fn save(&self) -> Result<(), String> {
        let target = self.data_dir.join(FILE);
        if self.locked {
            return Err(format!("Not saving: {} could not be read. Restart the launcher.", target.display()));
        }
        let saved = SavedRef { settings: &self.settings, games: &self.games, custom_titles: &self.custom_titles };
        let json = serde_json::to_vec_pretty(&saved).map_err(|e| format!("Could not save the library: {e}"))?;
        write_atomic(&target, &json).map_err(|e| format!("Could not save {}: {e}", target.display()))
    }

    pub fn rescan(&mut self) -> Result<(), String> {
        self.detect_emulators();

        let mut scan = Scan::default();
        for dir in &self.settings.rom_dirs {
            if !dir.trim().is_empty() {
                scan.walk(&normalize(Path::new(dir.trim())), ROM_DEPTH);
            }
        }

        let mut old: HashMap<String, Game> = self.games.drain(..).map(|g| (g.id.clone(), g)).collect();
        let mut games: Vec<Game> = Vec::new();
        for (id, found) in scan.games {
            let mut game = old.remove(&id).unwrap_or_default();
            game.id = id;
            game.file_name = found.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            game.path = found.path.to_string_lossy().into_owned();
            game.system = found.system.to_string();
            games.push(game);
        }
        // Keep what we knew about folders that could not be read.
        games.extend(old.into_values().filter(|g| {
            let path = key(Path::new(&g.path));
            scan.unreadable.iter().any(|dir| path.starts_with(dir.as_str()))
        }));

        self.games = games;
        self.retitle();
        self.save()
    }

    /// An empty title restores the one derived from the file name.
    pub fn rename(&mut self, id: &str, title: &str) -> Result<(), String> {
        if !self.games.iter().any(|g| g.id == id) {
            return Err("That game is no longer in the library.".into());
        }
        let title = title.trim();
        if title.is_empty() {
            self.custom_titles.remove(id);
        } else {
            self.custom_titles.insert(id.to_string(), title.to_string());
        }
        self.retitle();
        self.save()
    }

    pub fn game(&mut self, id: &str) -> Option<&mut Game> {
        self.games.iter_mut().find(|g| g.id == id)
    }

    pub fn library(&self) -> Library {
        Library { games: self.games.clone(), settings: self.settings.clone() }
    }

    /// Fills in emulators that have no path yet; configured ones are left alone.
    fn detect_emulators(&mut self) {
        for system in SYSTEMS {
            if self.settings.emulators.get(system.id).is_some_and(|p| !p.trim().is_empty()) {
                continue;
            }
            let bundles = cfg!(target_os = "macos");
            let mut roots = self.emu_root.iter().chain(&self.app_dirs);
            if let Some(exe) = roots.find_map(|root| find_file(root, system.emulator_exe, EMU_DEPTH, bundles)) {
                self.settings.emulators.insert(system.id.to_string(), exe.to_string_lossy().into_owned());
            }
        }
    }

    /// Sets every title and sorts by it. Games of one system that would share a derived
    /// title get the bracketed tags that tell them apart.
    fn retitle(&mut self) {
        let parts: Vec<(String, Vec<String>)> = self.games.iter().map(|g| split_title(&g.file_name)).collect();
        let mut groups: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for (i, (base, _)) in parts.iter().enumerate() {
            groups.entry((self.games[i].system.clone(), base.to_lowercase())).or_default().push(i);
        }
        for members in groups.values() {
            for &i in members {
                let (base, tags) = &parts[i];
                let mut title = base.clone();
                if members.len() > 1 {
                    for tag in tags {
                        if !members.iter().all(|&m| parts[m].1.contains(tag)) {
                            title.push_str(&format!(" ({tag})"));
                        }
                    }
                }
                let game = &mut self.games[i];
                game.title = self.custom_titles.get(&game.id).cloned().unwrap_or(title);
            }
        }
        self.games.sort_by_cached_key(|g| (g.title.to_lowercase(), g.path.to_lowercase()));
    }
}

/// Splits a No-Intro style file name into the clean title and its bracketed tags.
pub(crate) fn split_title(file_name: &str) -> (String, Vec<String>) {
    let stem = Path::new(file_name).file_stem().unwrap_or_default().to_string_lossy().replace('_', " ");
    let mut base = String::new();
    let mut tags = Vec::new();
    let mut tag = String::new();
    let mut depth = 0usize;
    for c in stem.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    tags.push(std::mem::take(&mut tag));
                    base.push(' ');
                }
            }
            _ if depth > 0 => tag.push(c),
            _ => base.push(c),
        }
    }
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = if base.is_empty() { stem.trim().to_string() } else { base };
    (base, tags)
}

/// Switch updates and DLC, recognised by their tags or title id (a base game's id ends in 000
/// with an even digit before it). A `[BASE]` tag outranks the id: a base game with its update
/// bundled can carry the update's id. An `.xci` is a cartridge image, so it always holds a game.
fn is_switch_extra(file_name: &str) -> bool {
    if Path::new(file_name).extension().is_some_and(|e| e.eq_ignore_ascii_case("xci")) {
        return false;
    }
    let tags = split_title(file_name).1;
    let tagged = |names: &[&str]| tags.iter().any(|tag| names.iter().any(|n| tag.trim().eq_ignore_ascii_case(n)));
    if tagged(&["upd", "update", "dlc"]) {
        return true;
    }
    !tagged(&["base"])
        && tags.iter().any(|tag| {
            let tag = tag.trim();
            tag.len() == 16
                && tag.starts_with("01")
                && u64::from_str_radix(tag, 16).is_ok_and(|id| id & 0x1FFF != 0)
        })
}

struct Found {
    path: PathBuf,
    system: &'static str,
}

#[derive(Default)]
struct Scan {
    games: BTreeMap<String, Found>,
    /// `key` of each folder that could not be listed, with a trailing separator.
    unreadable: Vec<String>,
    visited: HashSet<PathBuf>,
}

impl Scan {
    fn walk(&mut self, dir: &Path, depth: usize) {
        let entries = fs::read_dir(dir).and_then(|entries| entries.collect::<Result<Vec<_>, _>>());
        let Ok(entries) = entries else {
            self.unreadable.push(format!("{}{MAIN_SEPARATOR}", key(dir).trim_end_matches(MAIN_SEPARATOR)));
            return;
        };
        // Guards against links that point back up the tree.
        if !self.visited.insert(fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())) {
            return;
        }
        for entry in entries {
            let path = entry.path();
            // `metadata` follows links, unlike `DirEntry::file_type`.
            let is_dir = match fs::metadata(&path) {
                Ok(meta) => meta.is_dir(),
                // A broken link to a folder: treat it like an unreadable folder.
                Err(_) if entry.file_type().is_ok_and(|t| t.is_symlink()) => true,
                Err(_) => false,
            };
            if is_dir {
                if depth > 0 {
                    self.walk(&path, depth - 1);
                }
                continue;
            }
            // macOS leaves a `._name` metadata file beside each file it copies to some drives.
            if cfg!(target_os = "macos") && entry.file_name().to_string_lossy().starts_with("._") {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else { continue };
            let Some(system) = SYSTEMS.iter().find(|s| s.extensions.iter().any(|x| x.eq_ignore_ascii_case(ext))) else {
                continue;
            };
            if system.id == "switch" && is_switch_extra(&entry.file_name().to_string_lossy()) {
                continue;
            }
            self.games.insert(game_id(&path), Found { path, system: system.id });
        }
    }
}

/// Same separators everywhere and no trailing one, however the folder was typed.
fn normalize(path: &Path) -> PathBuf {
    path.components().collect()
}

/// Case-insensitive form of a path, as Windows and (by default) macOS compare them.
fn key(path: &Path) -> String {
    normalize(path).to_string_lossy().to_lowercase()
}

/// FNV-1a of the path: unlike std's hasher it never changes between builds.
fn game_id(path: &Path) -> String {
    let hash = key(path)
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{hash:016x}")
}

/// Shallowest match first. With `bundles`, a `.app` folder is not searched like any other:
/// only the program of that name inside it can match.
fn find_file(root: &Path, name: &str, depth: usize, bundles: bool) -> Option<PathBuf> {
    let mut level = vec![root.to_path_buf()];
    for _ in 0..=depth {
        let mut next = Vec::new();
        for dir in level {
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for path in paths {
                if path.is_dir() {
                    if bundles && crate::launch::is_bundle(&path) {
                        let program = crate::launch::bundle_programs(&path).join(name);
                        if program.is_file() {
                            return Some(program);
                        }
                    } else {
                        next.push(path);
                    }
                } else if path.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(name)) {
                    return Some(path);
                }
            }
        }
        level = next;
    }
    None
}

/// Returns the saved data, if usable, and whether saving must be blocked to protect the file.
fn read_saved(path: &Path) -> (Option<Saved>, bool) {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return (None, false),
        Err(e) => {
            eprintln!("library: could not read {}: {e}", path.display());
            return (None, true);
        }
    };
    // Editors such as Notepad may add a byte order mark.
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    match serde_json::from_slice(json) {
        Ok(saved) => (Some(saved), false),
        Err(e) => {
            let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let mut backup = path.with_extension(format!("corrupt-{secs}.json"));
            let mut n = 1;
            while backup.exists() {
                backup = path.with_extension(format!("corrupt-{secs}-{n}.json"));
                n += 1;
            }
            let moved = fs::rename(path, &backup);
            eprintln!("library: {} is damaged ({e}); backup {}: {moved:?}", path.display(), backup.display());
            (None, moved.is_err())
        }
    }
}

/// Writes beside the target, then renames over it (`fs::rename` replaces files on Windows).
fn write_atomic(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = target.with_extension("json.tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    let mut tries = 0;
    loop {
        match fs::rename(&tmp, target) {
            // Virus scanners and indexers can hold the target for a moment.
            Err(_) if tries < 5 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20 * tries));
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Temp {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("emu-library-test-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
        fn file(&self, rel: &str) -> PathBuf {
            let path = normalize(&self.0.join(rel));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"x").unwrap();
            path
        }
        fn store(&self) -> Store {
            Store::load_from(self.0.join("data"), Some(self.0.join("Emulators")), Vec::new())
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The platform's program name for a system's emulator.
    fn exe(id: &str) -> &'static str {
        SYSTEMS.iter().find(|s| s.id == id).unwrap().emulator_exe
    }

    fn titles(store: &Store) -> Vec<&str> {
        store.games.iter().map(|g| g.title.as_str()).collect()
    }

    #[test]
    fn first_run_detects_defaults_and_scans_recursively() {
        let t = Temp::new();
        let mgba = t.file(&format!("Emulators/mGBA/{}", exe("gba")));
        let melon = t.file(&format!("Emulators/melonDS/{}", exe("ds")));
        t.file("Emulators/roms/Pokemon - Emerald Version (USA, Europe).gba");
        t.file("Emulators/roms/Pokemon - Emerald Version (USA, Europe).sav");
        t.file("Emulators/roms/ds/deeper/Pokemon - White Version 2 (USA, Europe) (NDSi Enhanced).NDS");
        t.file("Emulators/roms/Other (USA) (Rev 2).cia");
        let s = t.store();
        assert_eq!(s.settings.rom_dirs, [t.0.join("Emulators").join("roms").to_string_lossy()]);
        assert_eq!(s.settings.emulators["gba"], mgba.to_string_lossy());
        assert_eq!(s.settings.emulators["ds"], melon.to_string_lossy());
        assert!(!s.settings.emulators.contains_key("switch"));
        assert_eq!(titles(&s), ["Pokemon - Emerald Version", "Pokemon - White Version 2"]);
        assert_eq!(s.games[1].system, "ds");
        assert!(t.0.join("data").join(FILE).is_file());
    }

    #[test]
    fn missing_emulators_folder_is_fine() {
        let t = Temp::new();
        let s = t.store();
        assert!(s.games.is_empty() && s.settings.rom_dirs.is_empty() && s.settings.emulators.is_empty());
    }

    #[test]
    fn new_emulator_found_on_rescan_and_configured_one_kept() {
        let t = Temp::new();
        t.file(&format!("Emulators/mGBA/{}", exe("gba")));
        let mut s = t.store();
        s.settings.emulators.insert("gba".into(), "D:\\mine\\mGBA.exe".into());
        let ryujinx = t.file(&format!("Emulators/ryubing/publish/{}", exe("switch")));
        s.rescan().unwrap();
        assert_eq!(s.settings.emulators["switch"], ryujinx.to_string_lossy());
        assert_eq!(s.settings.emulators["gba"], "D:\\mine\\mGBA.exe");
    }

    #[test]
    fn rescan_and_reload_keep_user_data() {
        let t = Temp::new();
        t.file("Emulators/roms/Game (USA).gba");
        let mut s = t.store();
        let id = s.games[0].id.clone();
        let g = s.game(&id).unwrap();
        g.cover = Some("c.png".into());
        g.custom_cover = true;
        g.last_played = Some(5);
        g.play_seconds = 60;
        s.save().unwrap();
        s.rename(&id, "  My Name ").unwrap();
        t.file("Emulators/roms/Another.gba");
        s.settings.theme = "light".into();
        s.rescan().unwrap();

        let mut s = t.store();
        assert_eq!(s.settings.theme, "light");
        assert_eq!(titles(&s), ["Another", "My Name"]);
        let g = s.game(&id).unwrap();
        assert_eq!(g.cover.as_deref(), Some("c.png"));
        assert!(g.custom_cover);
        assert_eq!((g.last_played, g.play_seconds), (Some(5), 60));

        s.rename(&id, " ").unwrap();
        assert_eq!(titles(&t.store()), ["Another", "Game"]);
        assert!(s.rename("nope", "x").is_err());
    }

    #[test]
    fn id_ignores_how_the_folder_was_typed() {
        let t = Temp::new();
        t.file("Emulators/roms/a.gba");
        let mut s = t.store();
        let id = s.games[0].id.clone();
        s.settings.rom_dirs = vec![format!("{}/", s.settings.rom_dirs[0].to_uppercase().replace('\\', "/"))];
        s.settings.rom_dirs.push(t.0.join("Emulators").to_string_lossy().into_owned());
        s.rescan().unwrap();
        assert_eq!(s.games.len(), 1);
        assert_eq!(s.games[0].id, id);
    }

    #[test]
    fn unreachable_dir_keeps_games_but_deleted_and_removed_ones_go() {
        let t = Temp::new();
        let a = t.file("Emulators/roms/a.gba");
        t.file("Emulators/roms/b.gba");
        let mut s = t.store();
        fs::remove_file(a).unwrap();
        s.rescan().unwrap();
        assert_eq!(titles(&s), ["b"]);

        let roms = t.0.join("Emulators").join("roms");
        let away = t.0.join("away");
        fs::rename(&roms, &away).unwrap();
        s.rescan().unwrap();
        assert_eq!(titles(&s), ["b"]);
        assert_eq!(titles(&t.store()), ["b"]);

        s.settings.rom_dirs.clear();
        s.rescan().unwrap();
        assert!(s.games.is_empty());
    }

    #[test]
    fn duplicate_titles_get_distinguishing_tags() {
        let t = Temp::new();
        t.file("Emulators/roms/Game (USA) (En) (Disc 1).gba");
        t.file("Emulators/roms/Game (Europe) (En).gba");
        t.file("Emulators/roms/Game (USA).nds");
        assert_eq!(titles(&t.store()), ["Game", "Game (Europe)", "Game (USA) (Disc 1)"]);
    }

    #[test]
    fn title_cleaning() {
        let clean = |f: &str| split_title(f).0;
        assert_eq!(clean("Pokemon - SoulSilver Version (USA, Australia).nds"), "Pokemon - SoulSilver Version");
        assert_eq!(clean("Mr. Driller 2 (USA) [b].gba"), "Mr. Driller 2");
        assert_eq!(clean("Some_Game [0100ABCDEF012000][v0].nsp"), "Some Game");
        assert_eq!(clean("(Proto).gba"), "(Proto)");
    }

    #[test]
    fn base_game_with_bundled_update_is_listed() {
        let t = Temp::new();
        t.file("Emulators/roms/The Legend of Zelda Breath of the Wild [01007EF00011E800][BASE][v1.5.0](axekin.fr).xci");
        assert_eq!(titles(&t.store()), ["The Legend of Zelda Breath of the Wild"]);
    }

    #[test]
    fn switch_updates_and_dlc_are_hidden() {
        let t = Temp::new();
        t.file("Emulators/roms/Base [0100ABCDEF012000][v0].nsp");
        t.file("Emulators/roms/Base [0100ABCDEF012800][v65536].nsp");
        t.file("Emulators/roms/Base [0100ABCDEF013001][v0].nsp");
        t.file("Emulators/roms/Base Extra [DLC].nsp");
        t.file("Emulators/roms/Card.xci");
        t.file("Emulators/roms/Update [UPD].nsp");
        t.file("Emulators/roms/Patch [update].NSP");
        t.file("Emulators/roms/Tagged [0100ABCDEF014800][BASE][UPD].nsp");
        assert_eq!(titles(&t.store()), ["Base", "Card"]);
    }

    #[test]
    fn xci_is_never_hidden_and_a_base_tag_outranks_the_id() {
        let t = Temp::new();
        t.file("Emulators/roms/Card [0100ABCDEF012800][UPD].XCI");
        t.file("Emulators/roms/Extra [DLC].xci");
        t.file("Emulators/roms/Whole [0100ABCDEF016800][base].nsp");
        assert_eq!(titles(&t.store()), ["Card", "Extra", "Whole"]);
    }

    #[test]
    fn three_ds_games_and_emulator_are_found() {
        let t = Temp::new();
        let azahar = t.file(&format!("Emulators/Azahar/{}", exe("3ds")));
        for name in ["a.3ds", "b.cci", "c.CXI", "d.zcci", "e.zcxi", "f.3dsx", "installer.cia"] {
            t.file(&format!("Emulators/roms/{name}"));
        }
        let s = t.store();
        assert_eq!(titles(&s), ["a", "b", "c", "d", "e", "f"]);
        assert!(s.games.iter().all(|g| g.system == "3ds"));
        assert_eq!(s.settings.emulators["3ds"], azahar.to_string_lossy());
    }

    #[test]
    fn mac_metadata_files_are_not_games() {
        let t = Temp::new();
        t.file("Emulators/roms/Game.gba");
        t.file("Emulators/roms/._Game.gba");
        // Only macOS hides it; elsewhere it is listed as before.
        let expected: &[&str] = if cfg!(target_os = "macos") { &["Game"] } else { &[". Game", "Game"] };
        assert_eq!(titles(&t.store()), expected);
    }

    #[test]
    fn finds_programs_inside_app_bundles() {
        let t = Temp::new();
        let inner = t.file("Apps/Emulators/mGBA.app/Contents/MacOS/mGBA");
        t.file("Apps/Other.app/Contents/Resources/melonDS");
        let apps = t.0.join("Apps");
        assert_eq!(find_file(&apps, "mGBA", EMU_DEPTH, true), Some(inner));
        assert_eq!(find_file(&apps, "melonDS", EMU_DEPTH + 3, true), None, "only a bundle's program can match");
        assert_eq!(find_file(&apps, "mGBA", EMU_DEPTH, false), None, "an ordinary folder is too deep here");
    }

    #[test]
    fn emulators_folder_is_preferred_over_applications() {
        let t = Temp::new();
        let own = t.file(&format!("Emulators/{}", exe("gba")));
        t.file(&format!("Apps/{}", exe("gba")));
        let installed = t.file(&format!("Apps/{}", exe("ds")));
        let s = Store::load_from(t.0.join("data"), Some(t.0.join("Emulators")), vec![t.0.join("Apps")]);
        assert_eq!(s.settings.emulators["gba"], own.to_string_lossy());
        assert_eq!(s.settings.emulators["ds"], installed.to_string_lossy());
    }

    #[test]
    fn corrupt_file_is_backed_up() {
        let t = Temp::new();
        let data = t.0.join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join(FILE), "{ broken").unwrap();
        let s = t.store();
        s.save().unwrap();
        let backup = fs::read_dir(&data)
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().starts_with("library.corrupt-"))
            .expect("backup");
        assert_eq!(fs::read_to_string(backup.path()).unwrap(), "{ broken");
    }

    #[test]
    fn unreadable_file_is_not_replaced() {
        let t = Temp::new();
        // A folder where the file should be: reading fails with something other than "not found".
        fs::create_dir_all(t.0.join("data").join(FILE)).unwrap();
        let s = t.store();
        assert!(s.save().is_err());
        assert!(t.0.join("data").join(FILE).is_dir());
    }

    #[test]
    fn save_replaces_existing_file() {
        let t = Temp::new();
        let mut s = t.store();
        s.settings.cover_size = 222;
        s.save().unwrap();
        s.save().unwrap();
        assert_eq!(t.store().settings.cover_size, 222);
        assert!(!t.0.join("data").join("library.json.tmp").exists());
    }
}
