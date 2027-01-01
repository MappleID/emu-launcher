//! Starting emulators: one game at a time, with play time recorded when it closes.
use crate::library::Store;
use crate::model::{Game, System, SYSTEMS};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The game being played, until its play time has been recorded.
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

struct Session {
    id: String,
    started: Instant,
}

/// Whether a game is starting or running.
pub fn is_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

/// An exit sooner than this is reported as a failed start.
const QUICK_EXIT: Duration = Duration::from_secs(2);

/// Holds the running flag and releases it when dropped, so no failure path can leave it set.
struct Running(&'static AtomicBool);

impl Running {
    fn acquire(flag: &'static AtomicBool) -> Result<Running, String> {
        match flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => Ok(Running(flag)),
            Err(_) => Err("A game is already running. Close the emulator first.".into()),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, serde::Serialize)]
struct Exited {
    id: String,
    error: Option<String>,
}

fn emulator_name(system: &System) -> &'static str {
    match system.id {
        "switch" => "Ryubing",
        "3ds" => "Azahar",
        _ => system.emulator_exe.trim_end_matches(".exe"),
    }
}

/// Whether `path` is named like a macOS application bundle.
pub(crate) fn is_bundle(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"))
}

/// The folder of a bundle that holds its programs.
pub(crate) fn bundle_programs(bundle: &Path) -> PathBuf {
    bundle.join("Contents").join("MacOS")
}

/// The program to run for a `.app` bundle: the one called `name`, else the only one there is.
/// Any other path is returned as it is.
fn resolve_bundle(path: PathBuf, name: &str) -> PathBuf {
    if !is_bundle(&path) || !path.is_dir() {
        return path;
    }
    let programs = bundle_programs(&path);
    let named = programs.join(name);
    if named.is_file() {
        return named;
    }
    let mut files = std::fs::read_dir(programs).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file());
    match (files.next(), files.next()) {
        (Some(only), None) => only,
        _ => path,
    }
}

/// Checks everything needed to start `game`; `emulator` is the configured exe path, if any.
fn validate(game: &Game, emulator: Option<&str>) -> Result<(&'static System, PathBuf, PathBuf), String> {
    let system = SYSTEMS
        .iter()
        .find(|s| s.id == game.system)
        .ok_or_else(|| format!("\"{}\" belongs to an unsupported system ({}).", game.title, game.system))?;
    let name = emulator_name(system);

    let emulator = match emulator.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => PathBuf::from(p),
        None if system.id == "switch" => {
            return Err("Ryubing (the Switch emulator) is not installed yet. Install it, then set its location in Settings.".into())
        }
        None => return Err(format!("{name} is not set up yet. Set its location in Settings.")),
    };
    let emulator = if cfg!(target_os = "macos") { resolve_bundle(emulator, system.emulator_exe) } else { emulator };
    if !emulator.is_file() {
        return Err(format!("{name} was not found at {}. Check its location in Settings.", emulator.display()));
    }

    let rom = PathBuf::from(&game.path);
    if !rom.is_file() {
        return Err(format!("The game file for \"{}\" is missing: {}", game.title, rom.display()));
    }
    let matches = rom
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| system.extensions.iter().any(|x| x.eq_ignore_ascii_case(e)));
    if !matches {
        return Err(format!("{name} cannot open this file type: {}", rom.display()));
    }
    Ok((system, emulator, rom))
}

/// The emulator with its launch arguments and the ROM, run from the emulator's folder. No shell.
fn build_command(system: &System, emulator: &Path, rom: &Path) -> Command {
    let mut command = Command::new(emulator);
    command.args(system.launch_args).arg(rom);
    if let Some(dir) = emulator.parent().filter(|d| !d.as_os_str().is_empty()) {
        command.current_dir(dir);
    }
    command
}

/// Claims the running flag, validates and spawns. The flag is released on any error.
fn start(flag: &'static AtomicBool, game: &Game, emulator: Option<&str>) -> Result<(Running, Child, &'static str), String> {
    let running = Running::acquire(flag)?;
    let (system, emulator, rom) = validate(game, emulator)?;
    let name = emulator_name(system);
    let child = build_command(system, &emulator, &rom)
        .spawn()
        .map_err(|e| format!("Could not start {name}: {e}"))?;
    Ok((running, child, name))
}

/// Waits for the emulator to close. Returns how long it ran and what went wrong, if anything.
fn wait(mut child: Child, name: &str) -> (Duration, Option<String>) {
    let started = Instant::now();
    let status = child.wait();
    let elapsed = started.elapsed();
    let error = match status {
        Err(e) => Some(format!("Lost track of {name}: {e}")),
        Ok(s) if !s.success() => Some(match s.code() {
            Some(code) => format!("{name} closed with an error (exit code {code})."),
            None => format!("{name} closed with an error."),
        }),
        Ok(_) if elapsed < QUICK_EXIT => {
            Some(format!("{name} closed right after starting. Check that the emulator and game file work."))
        }
        Ok(_) => None,
    };
    (elapsed, error)
}

fn record(game: &mut Game, played: Duration, now: u64) {
    game.play_seconds = game.play_seconds.saturating_add(played.as_secs());
    game.last_played = Some(now);
}

/// Records the session's play time and saves, once: later calls do nothing. `played` defaults to
/// the time since the start. The session stays locked until the save is done, so that quitting
/// cannot cut it off.
fn finish(session: &Mutex<Option<Session>>, store: &Mutex<Store>, played: Option<Duration>) -> Result<(), String> {
    let mut session = session.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Session { id, started }) = session.take() else { return Ok(()) };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut store = store.lock().unwrap_or_else(|e| e.into_inner());
    // The file may have moved while the game was running.
    let Some(game) = store.moved_game(&id) else {
        return Err("The game is no longer in the library.".into());
    };
    record(game, played.unwrap_or_else(|| started.elapsed()), now);
    store.save()
}

/// Saves the time played so far, if a game is running. For when the launcher quits first.
pub fn save_session(app: &AppHandle) {
    if let Some(state) = app.try_state::<crate::AppState>() {
        if let Err(e) = finish(&SESSION, &state, None) {
            eprintln!("launch: could not save play time: {e}");
        }
    }
}

pub fn launch(app: AppHandle, id: String) -> Result<(), String> {
    // Copy what is needed so the lock is not held while checking files or spawning.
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
    let (running, child, name) = start(&RUNNING, &game, emulator.as_deref()).inspect_err(|_| {
        // Closed to the tray while the start was failing: bring the window back to say why.
        // Queued on the main thread, behind the close that may still be hiding it.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if !is_running() && crate::tray::is_hidden() {
                crate::tray::show(&handle);
            }
        });
    })?;
    *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(Session { id: id.clone(), started: Instant::now() });

    std::thread::spawn(move || {
        let (played, mut error) = wait(child, name);
        if let Err(e) = finish(&SESSION, &app.state::<crate::AppState>(), Some(played)) {
            error.get_or_insert(format!("Could not save play time: {e}"));
        }
        // On the main thread, so the window cannot be closed or shown halfway through.
        let handle = app.clone();
        let done = move || {
            // Release before notifying, so the UI can launch again as soon as it hears.
            drop(running);
            let hidden = crate::tray::is_hidden();
            if crate::tray::exit_after_game(hidden, error.is_some()) {
                handle.exit(0);
            } else {
                // Closed to the tray, but there is something to tell.
                if hidden {
                    crate::tray::show(&handle);
                }
                let _ = handle.emit("game-exited", Exited { id, error });
            }
        };
        if let Err(e) = app.run_on_main_thread(done) {
            eprintln!("launch: could not report the end of the game: {e}");
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::AtomicUsize;

    /// A temporary folder removed on drop.
    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Temp {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::SeqCst);
            let dir = std::env::temp_dir().join(format!("emu-launch-test-{}-{n}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
        /// Creates an empty file and returns its path.
        fn file(&self, name: &str) -> String {
            let path = self.0.join(name);
            fs::write(&path, b"").unwrap();
            path.to_str().unwrap().to_string()
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn game(system: &str, path: &str) -> Game {
        Game { id: "1".into(), title: "Test".into(), system: system.into(), path: path.into(), ..Game::default() }
    }

    fn error(game: &Game, emulator: Option<&str>) -> String {
        validate(game, emulator).err().expect("expected an error")
    }

    #[test]
    fn accepts_a_valid_game_ignoring_extension_case() {
        let t = Temp::new();
        let (exe, rom) = (t.file("mGBA.exe"), t.file("A Game (USA).GBA"));
        let (system, e, r) = validate(&game("gba", &rom), Some(&exe)).unwrap();
        assert_eq!((system.id, e, r), ("gba", PathBuf::from(exe), PathBuf::from(rom)));
    }

    #[test]
    fn explains_that_ryubing_is_not_installed() {
        let t = Temp::new();
        let g = game("switch", &t.file("a.nsp"));
        for emulator in [None, Some(""), Some("  ")] {
            assert!(error(&g, emulator).contains("Ryubing (the Switch emulator) is not installed yet"));
        }
        let gone = t.0.join("Ryujinx.exe");
        assert!(error(&g, gone.to_str()).contains("Ryubing was not found"));
    }

    #[test]
    fn rejects_bad_setups() {
        let t = Temp::new();
        let exe = t.file("mGBA.exe");
        let rom = t.file("a.gba");
        let gone = t.0.join("gone.gba");
        assert!(error(&game("gba", &rom), None).contains("mGBA is not set up"));
        assert!(error(&game("gba", &rom), t.0.to_str()).contains("mGBA was not found"));
        assert!(error(&game("gba", gone.to_str().unwrap()), Some(&exe)).contains("is missing"));
        assert!(error(&game("gba", &t.file("a.nds")), Some(&exe)).contains("file type"));
        assert!(error(&game("gba", &t.file("noext")), Some(&exe)).contains("file type"));
        assert!(error(&game("n64", &rom), Some(&exe)).contains("unsupported system"));
    }

    fn check_command(exe: &str, rom: &str, folder: &str) {
        let (exe, rom) = (Path::new(exe), Path::new(rom));
        let command = build_command(&SYSTEMS[0], exe, rom);
        assert_eq!(command.get_program(), exe.as_os_str());
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["-f".as_ref(), rom.as_os_str()]);
        assert_eq!(command.get_current_dir(), Some(Path::new(folder)));
    }

    #[cfg(windows)]
    #[test]
    fn builds_argument_array_in_emulator_folder() {
        check_command(r"C:\Emu Folder\mGBA.exe", r"D:\roms\A & B (USA) %x%.gba", r"C:\Emu Folder");
    }

    #[cfg(unix)]
    #[test]
    fn builds_argument_array_in_emulator_folder() {
        let folder = "/Applications/Emu Folder/mGBA.app/Contents/MacOS";
        check_command(&format!("{folder}/mGBA"), "/Volumes/roms/A & B (USA) $x.gba", folder);
    }

    #[test]
    fn resolves_an_app_bundle_to_the_program_inside() {
        let t = Temp::new();
        let app = t.0.join("mGBA.app");
        let programs = bundle_programs(&app);
        fs::create_dir_all(&programs).unwrap();
        assert_eq!(resolve_bundle(app.clone(), "mGBA"), app, "an empty bundle stays as it is");
        fs::write(programs.join("renamed"), b"").unwrap();
        assert_eq!(resolve_bundle(app.clone(), "mGBA"), programs.join("renamed"));
        fs::write(programs.join("helper"), b"").unwrap();
        assert_eq!(resolve_bundle(app.clone(), "mGBA"), app, "two programs and neither is named");
        fs::write(programs.join("mGBA"), b"").unwrap();
        assert_eq!(resolve_bundle(app.clone(), "mGBA"), programs.join("mGBA"));
        let plain = PathBuf::from(t.file("plain"));
        assert_eq!(resolve_bundle(plain.clone(), "mGBA"), plain);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn accepts_an_app_bundle() {
        let t = Temp::new();
        let rom = t.file("a.gba");
        let app = t.0.join("mGBA.app");
        fs::create_dir_all(bundle_programs(&app)).unwrap();
        fs::write(bundle_programs(&app).join("mGBA"), b"").unwrap();
        let (_, emulator, _) = validate(&game("gba", &rom), app.to_str()).unwrap();
        assert_eq!(emulator, bundle_programs(&app).join("mGBA"));
    }

    #[test]
    fn each_system_gets_its_launch_arguments() {
        let args = |id: &str| {
            let system = SYSTEMS.iter().find(|s| s.id == id).unwrap();
            let command = build_command(system, Path::new("emu.exe"), Path::new("game"));
            command.get_args().map(|a| a.to_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(args("3ds"), ["-f", "game"]);
        assert_eq!(args("switch"), ["--fullscreen", "game"]);
    }

    #[test]
    fn calls_the_3ds_emulator_azahar() {
        let t = Temp::new();
        let g = game("3ds", &t.file("a.3ds"));
        assert!(error(&g, None).contains("Azahar is not set up"));
        assert!(error(&g, t.0.join("azahar.exe").to_str()).contains("Azahar was not found"));
        assert!(validate(&g, Some(&t.file("azahar.exe"))).is_ok());
    }

    #[test]
    fn refuses_a_second_launch_and_releases_on_drop() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let first = Running::acquire(&FLAG).unwrap();
        let t = Temp::new();
        let g = game("gba", &t.file("a.gba"));
        let second = start(&FLAG, &g, Some(&t.file("mGBA.exe"))).err().unwrap();
        assert!(second.contains("already running"));
        assert!(FLAG.load(Ordering::SeqCst), "a refused launch must not release the flag");
        drop(first);
        assert!(!FLAG.load(Ordering::SeqCst));
    }

    #[test]
    fn failed_validation_and_spawn_release_the_flag() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let t = Temp::new();
        let g = game("gba", &t.file("a.gba"));
        assert!(start(&FLAG, &g, None).is_err());
        assert!(!FLAG.load(Ordering::SeqCst));
        // An empty file passes validation but cannot be executed.
        let message = start(&FLAG, &g, Some(&t.file("mGBA.exe"))).err().unwrap();
        assert!(message.starts_with("Could not start mGBA"), "{message}");
        assert!(!FLAG.load(Ordering::SeqCst));
    }

    fn shell(script: &str) -> Child {
        let (program, flag) = if cfg!(windows) { ("cmd", "/c") } else { ("sh", "-c") };
        Command::new(program).args([flag, script]).stdout(std::process::Stdio::null()).spawn().unwrap()
    }

    #[test]
    fn reports_how_the_emulator_exited() {
        let (_, failed) = wait(shell("exit 3"), "mGBA");
        assert!(failed.unwrap().contains("exit code 3"));
        let (_, quick) = wait(shell("exit 0"), "mGBA");
        assert!(quick.unwrap().contains("right after starting"));
        let (played, fine) = wait(shell(if cfg!(windows) { "ping -n 4 127.0.0.1" } else { "sleep 3" }), "mGBA");
        assert!(played >= QUICK_EXIT);
        assert_eq!(fine, None);
    }

    #[test]
    fn saves_the_session_once() {
        let t = Temp::new();
        let mut store = Store::load_from(t.0.join("data"), None, Vec::new());
        store.games = vec![Game { id: "1".into(), play_seconds: 10, ..Game::default() }];
        let store = Mutex::new(store);
        let saved = || Store::load(t.0.join("data")).games[0].play_seconds;
        let session = |ago: u64| {
            let started = Instant::now().checked_sub(Duration::from_secs(ago)).unwrap();
            Mutex::new(Some(Session { id: "1".into(), started }))
        };

        // Quitting during a game: the time so far is on disk, and the exit adds nothing.
        let quit = session(5);
        finish(&quit, &store, None).unwrap();
        assert_eq!(saved(), 15);
        finish(&quit, &store, Some(Duration::from_secs(100))).unwrap();
        assert_eq!(saved(), 15);

        // The emulator closing: the measured time is used.
        finish(&session(50), &store, Some(Duration::from_secs(7))).unwrap();
        assert_eq!(saved(), 22);

        finish(&Mutex::new(None), &store, None).unwrap();
        assert_eq!(saved(), 22);
    }

    #[test]
    fn records_play_time_against_a_moved_game() {
        let t = Temp::new();
        let roms = t.0.join("roms");
        fs::create_dir_all(roms.join("sub")).unwrap();
        fs::write(roms.join("a.gba"), b"x").unwrap();
        let mut store = Store::load_from(t.0.join("data"), None, Vec::new());
        store.settings.rom_dirs = vec![roms.to_string_lossy().into_owned()];
        let store = Mutex::new(store);
        let id = crate::library::rescan(&store).unwrap().games[0].id.clone();
        let session = || Mutex::new(Some(Session { id: id.clone(), started: Instant::now() }));

        fs::rename(roms.join("a.gba"), roms.join("sub").join("a.gba")).unwrap();
        crate::library::rescan(&store).unwrap();
        finish(&session(), &store, Some(Duration::from_secs(9))).unwrap();
        assert_eq!(Store::load(t.0.join("data")).games[0].play_seconds, 9);

        // Gone altogether: said, not dropped in silence.
        fs::remove_file(roms.join("sub").join("a.gba")).unwrap();
        crate::library::rescan(&store).unwrap();
        assert!(finish(&session(), &store, None).is_err());
    }

    #[test]
    fn records_play_time() {
        let mut g = Game { play_seconds: 10, ..Game::default() };
        record(&mut g, Duration::from_millis(5900), 1234);
        assert_eq!((g.play_seconds, g.last_played), (15, Some(1234)));
    }
}
