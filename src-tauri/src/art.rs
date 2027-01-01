//! Cover art: libretro box art downloads and user-picked images.
//! The store lock is never held during network, image or dialog work.
use crate::library::Store;
use crate::model::SYSTEMS;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const BASE_URL: &str = "https://thumbnails.libretro.com";
const USER_AGENT: &str = "Mozilla/5.0 (compatible; thumbnail-client)";
const MAX_SIDE: u32 = 400;
const MAX_BYTES: u64 = 16 * 1024 * 1024;
/// A run stops after this many network failures in a row (we are probably offline).
const MAX_FAILURES: u32 = 3;

#[derive(Default)]
struct RunState {
    running: bool,
    again: bool,
}

static RUN: Mutex<RunState> = Mutex::new(RunState { running: false, again: false });

/// Returns true if the caller should start a worker. Otherwise the running
/// worker does one more pass, so games added meanwhile are not missed.
fn begin(run: &Mutex<RunState>) -> bool {
    let mut s = run.lock().unwrap();
    if s.running {
        s.again = true;
        return false;
    }
    s.running = true;
    true
}

/// Returns true if another pass was requested.
fn finish_pass(run: &Mutex<RunState>) -> bool {
    let mut s = run.lock().unwrap();
    let again = std::mem::take(&mut s.again);
    s.running = again;
    again
}

/// Clears the running flag if the worker panics.
struct PanicGuard;

impl Drop for PanicGuard {
    fn drop(&mut self) {
        if std::thread::panicking() {
            if let Ok(mut s) = RUN.lock() {
                *s = RunState::default();
            }
        }
    }
}

/// Downloads box art, in the background, for games that have none. `retry` also asks again
/// for those the server had nothing for.
pub fn fetch_missing(app: AppHandle, retry: bool) {
    if retry {
        let state = app.state::<crate::AppState>();
        let cleared = retry_missing(&mut state.lock().unwrap());
        if let Err(e) = cleared {
            eprintln!("missing covers not cleared: {e}");
        }
    }
    if !begin(&RUN) {
        return;
    }
    std::thread::spawn(move || {
        let _guard = PanicGuard;
        loop {
            run_pass(&app);
            if !finish_pass(&RUN) {
                break;
            }
        }
    });
}

struct Job {
    id: String,
    libretro: &'static str,
    stem: String,
}

fn jobs(store: &Store) -> Vec<Job> {
    store
        .games
        .iter()
        .filter(|g| !g.custom_cover && !g.cover_missing)
        .filter(|g| g.cover.as_ref().is_none_or(|c| !Path::new(c).is_file()))
        .filter_map(|g| {
            let libretro = SYSTEMS.iter().find(|s| s.id == g.system)?.libretro_name?;
            let stem = Path::new(&g.file_name).file_stem()?.to_string_lossy().into_owned();
            Some(Job { id: g.id.clone(), libretro, stem })
        })
        .collect()
}

fn run_pass(app: &AppHandle) {
    let mut remote = Remote::new();
    let state = app.state::<crate::AppState>();
    download(&state, |job| remote.boxart(job.libretro, &job.stem), |id| emit_updated(app, id));
}

/// One pass over the games without a cover. `lookup` returns `Ok(None)` only when there is no
/// art for the game, which is remembered; an `Err` is not.
fn download(
    state: &Mutex<Store>,
    mut lookup: impl FnMut(&Job) -> Result<Option<Vec<u8>>, String>,
    updated: impl Fn(&str),
) {
    let (jobs, dir) = {
        let store = state.lock().unwrap();
        (jobs(&store), store.data_dir.join("covers"))
    };
    let mut failures = 0;
    for job in jobs {
        let bytes = match lookup(&job) {
            Ok(found) => {
                failures = 0;
                match found {
                    Some(b) => b,
                    None => {
                        if let Err(e) = record_missing(&mut state.lock().unwrap(), &job.id) {
                            eprintln!("missing cover for {} not recorded: {e}", job.stem);
                        }
                        continue;
                    }
                }
            }
            Err(e) => {
                eprintln!("cover download failed for {}: {e}", job.stem);
                failures += 1;
                if failures >= MAX_FAILURES {
                    break;
                }
                continue;
            }
        };
        let path = dir.join(format!("{}.png", safe_id(&job.id)));
        let saved = image::load_from_memory(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|img| save_thumbnail(img, &path));
        if let Err(e) = saved {
            eprintln!("cover for {} not saved: {e}", job.stem);
            continue;
        }
        let applied = apply_auto(&mut state.lock().unwrap(), &job.id, &path);
        match applied {
            Ok(true) => updated(&job.id),
            Ok(false) => {}
            Err(e) => eprintln!("cover for {} not recorded: {e}", job.stem),
        }
    }
}

/// Records a downloaded cover unless the game is gone or now has a custom one.
fn apply_auto(store: &mut Store, id: &str, path: &Path) -> Result<bool, String> {
    match store.game(id) {
        Some(g) if !g.custom_cover => g.cover = Some(path.to_string_lossy().into_owned()),
        _ => return Ok(false),
    }
    store.save()?;
    Ok(true)
}

fn record_missing(store: &mut Store, id: &str) -> Result<(), String> {
    let Some(game) = store.game(id) else { return Ok(()) };
    game.cover_missing = true;
    store.save()
}

/// Forgets which games had no art.
fn retry_missing(store: &mut Store) -> Result<(), String> {
    if !store.games.iter().any(|g| g.cover_missing) {
        return Ok(());
    }
    store.games.iter_mut().for_each(|g| g.cover_missing = false);
    store.save()
}

fn emit_updated(app: &AppHandle, id: &str) {
    let _ = app.emit("cover-updated", serde_json::json!({ "id": id }));
}

struct Remote {
    agent: ureq::Agent,
    /// libretro system name -> box art file names (without ".png").
    listings: HashMap<&'static str, Vec<String>>,
}

impl Remote {
    fn new() -> Remote {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent(USER_AGENT)
            .build();
        Remote { agent, listings: HashMap::new() }
    }

    /// `Ok(None)` when the server does not have the file.
    fn get(&self, url: &str) -> Result<Option<Vec<u8>>, String> {
        match self.agent.get(url).call() {
            Ok(res) => {
                let mut bytes = Vec::new();
                res.into_reader()
                    .take(MAX_BYTES)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                Ok(Some(bytes))
            }
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// The exact name first, then the closest entry in the server's listing.
    fn boxart(&mut self, system: &'static str, stem: &str) -> Result<Option<Vec<u8>>, String> {
        let name = server_name(stem);
        if let Some(bytes) = self.get(&boxart_url(system, &name))? {
            return Ok(Some(bytes));
        }
        if !self.listings.contains_key(system) {
            let url = format!("{BASE_URL}/{}/Named_Boxarts/", encode(system));
            let page = self.get(&url)?.ok_or("no box art listing")?;
            let names = parse_listing(&String::from_utf8_lossy(&page));
            // An empty listing is some other page, not proof that the game has no art.
            if names.is_empty() {
                return Err("the box art listing was empty".into());
            }
            self.listings.insert(system, names);
        }
        match best_match(&name, &self.listings[system]) {
            Some(found) => self.get(&boxart_url(system, found)),
            None => Ok(None),
        }
    }
}

/// libretro stores these characters as underscores.
fn server_name(stem: &str) -> String {
    stem.chars()
        .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
        .collect()
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn boxart_url(system: &str, name: &str) -> String {
    format!("{BASE_URL}/{}/Named_Boxarts/{}.png", encode(system), encode(name))
}

fn parse_listing(html: &str) -> Vec<String> {
    html.split("href=\"")
        .skip(1)
        .filter_map(|part| {
            let href = &part[..part.find('"')?];
            decode(href).strip_suffix(".png").map(str::to_string)
        })
        .collect()
}

/// Lower case without accents, so "Pokémon" matches "Pokemon".
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            _ => c,
        })
        .collect()
}

/// Splits a No-Intro name into its title and the contents of its "(...)" tags.
/// "[...]" dump tags are dropped.
fn split_name(name: &str) -> (String, Vec<String>) {
    let folded = fold(name);
    let title_end = folded.find(['(', '[']).unwrap_or(folded.len());
    let title = folded[..title_end].split_whitespace().collect::<Vec<_>>().join(" ");
    let tags = folded[title_end..]
        .split('(')
        .skip(1)
        .filter_map(|t| t.split_once(')').map(|(tag, _)| tag.trim().to_string()))
        .collect();
    (title, tags)
}

const REGIONS: &[&str] = &[
    "usa", "world", "europe", "japan", "australia", "canada", "france", "germany", "italy",
    "spain", "korea", "china", "brazil", "netherlands", "sweden", "asia", "uk",
];

fn regions(tags: &[String]) -> Vec<&str> {
    tags.iter()
        .map(|t| t.split(", ").collect::<Vec<_>>())
        .find(|parts| parts.iter().all(|p| REGIONS.contains(p)))
        .unwrap_or_default()
}

fn unfinished(tag: &str) -> bool {
    ["beta", "proto", "demo", "kiosk", "sample"].iter().any(|w| tag.starts_with(w))
}

/// The candidate with the same title that fits best: shared region, then the
/// fewest differing tags (Rev, NDSi Enhanced...), then USA, World, Europe.
fn best_match<'a>(name: &str, candidates: &'a [String]) -> Option<&'a str> {
    let (title, tags) = split_name(name);
    let wanted = regions(&tags);
    candidates
        .iter()
        .filter_map(|c| {
            let (c_title, c_tags) = split_name(c);
            if c_title != title || c_tags.iter().any(|t| unfinished(t) && !tags.contains(t)) {
                return None;
            }
            let have = regions(&c_tags);
            let no_shared_region = !wanted.is_empty() && !wanted.iter().any(|r| have.contains(r));
            let is_region = |t: &String| t.split(", ").all(|p| REGIONS.contains(&p));
            let differing = c_tags.iter().filter(|t| !is_region(t) && !tags.contains(t)).count()
                + tags.iter().filter(|t| !is_region(t) && !c_tags.contains(t)).count();
            let preference = REGIONS.iter().position(|r| have.contains(r)).unwrap_or(REGIONS.len());
            Some(((no_shared_region, differing, preference, c.len()), c.as_str()))
        })
        .min()
        .map(|(_, c)| c)
}

/// A file-name-safe form of a game id; the hash keeps different ids apart.
fn safe_id(id: &str) -> String {
    let readable: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .take(60)
        .collect();
    // FNV-1a: stable across builds, unlike the standard hasher.
    let hash = id
        .bytes()
        .fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3));
    format!("{readable}-{hash:016x}")
}

/// Writes a PNG that fits within 400x400, via a temporary file.
fn save_thumbnail(img: DynamicImage, path: &Path) -> Result<(), String> {
    let img = if img.width() > MAX_SIDE || img.height() > MAX_SIDE {
        img.resize(MAX_SIDE, MAX_SIDE, FilterType::Lanczos3)
    } else {
        img
    };
    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img.to_rgba8())
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, png.into_inner()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn load_image(path: &Path) -> Result<DynamicImage, String> {
    ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())
}

/// Deletes a replaced custom thumbnail. Only touches files this module made. The name may carry
/// another id than the game's now, if its ROM was moved.
fn remove_custom(data_dir: &Path, old: Option<String>) {
    let Some(old) = old.map(PathBuf::from) else { return };
    let ours = old.parent() == Some(data_dir.join("covers").as_path())
        && old
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains("-custom-"));
    if ours {
        let _ = std::fs::remove_file(old);
    }
}

/// Makes `source` the game's custom cover, under a new file name each time so
/// the webview does not show a cached image.
fn set_custom(state: &Mutex<Store>, id: &str, source: &Path) -> Result<(), String> {
    let data_dir = state.lock().unwrap().data_dir.clone();
    let img = load_image(source).map_err(|e| format!("Could not read that image: {e}"))?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let path = data_dir.join("covers").join(format!("{}-custom-{stamp}.png", safe_id(id)));
    save_thumbnail(img, &path)?;

    let mut store = state.lock().unwrap();
    let Some(game) = store.game(id) else {
        let _ = std::fs::remove_file(&path);
        return Err("Game not found".into());
    };
    let old = game.cover.replace(path.to_string_lossy().into_owned());
    game.custom_cover = true;
    store.save()?;
    remove_custom(&data_dir, old);
    Ok(())
}

/// Asks the user for an image. Cancelling changes nothing and is not an error.
pub fn pick_custom(app: &AppHandle, id: &str) -> Result<(), String> {
    let state = app.state::<crate::AppState>();
    if state.lock().unwrap().game(id).is_none() {
        return Err("Game not found".into());
    }
    let mut dialog = rfd::FileDialog::new()
        .set_title("Choose a cover image")
        .add_filter("Images", &["png", "jpg", "jpeg"]);
    if let Some(window) = app.webview_windows().values().next() {
        dialog = dialog.set_parent(window);
    }
    let Some(source) = dialog.pick_file() else {
        return Ok(());
    };
    set_custom(&state, id, &source)?;
    emit_updated(app, id);
    Ok(())
}

fn clear_cover(state: &Mutex<Store>, id: &str) -> Result<(), String> {
    let mut store = state.lock().unwrap();
    let data_dir = store.data_dir.clone();
    let game = store.game(id).ok_or("Game not found")?;
    let old = game.cover.take();
    game.custom_cover = false;
    game.cover_missing = false;
    store.save()?;
    remove_custom(&data_dir, old);
    Ok(())
}

/// Drops the current cover and downloads the box art again.
pub fn reset(app: &AppHandle, id: &str) -> Result<(), String> {
    clear_cover(&app.state::<crate::AppState>(), id)?;
    emit_updated(app, id);
    fetch_missing(app.clone(), false);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Game;

    const ROMS: [(&str, &str); 6] = [
        ("Nintendo - Game Boy Advance", "Pokemon - Emerald Version (USA, Europe)"),
        ("Nintendo - Game Boy Advance", "Pokemon - FireRed Version (USA, Europe)"),
        ("Nintendo - Nintendo DS", "Pokemon - Platinum Version (USA)"),
        ("Nintendo - Nintendo DS", "Pokemon - SoulSilver Version (USA, Australia)"),
        ("Nintendo - Nintendo DS", "Pokemon - White Version (USA, Europe) (NDSi Enhanced)"),
        ("Nintendo - Nintendo DS", "Pokemon - White Version 2 (USA, Europe) (NDSi Enhanced)"),
    ];

    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("emu-art-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn png(path: &Path, w: u32, h: u32) {
        DynamicImage::new_rgb8(w, h).save(path).unwrap();
    }

    fn store(dir: &Path) -> Store {
        let mut s = Store::load_from(dir.to_path_buf(), None, Vec::new());
        s.games = vec![Game {
            id: "g1".into(),
            file_name: "A.gba".into(),
            system: "gba".into(),
            ..Game::default()
        }];
        s
    }

    #[test]
    fn names_and_urls() {
        assert_eq!(server_name("A & B: C/D? \"E\" *`<>|\\"), "A _ B_ C_D_ _E_ ______");
        assert_eq!(
            boxart_url("Nintendo - Nintendo DS", "Pokemon (USA, Europe)"),
            "https://thumbnails.libretro.com/Nintendo%20-%20Nintendo%20DS/Named_Boxarts/Pokemon%20%28USA%2C%20Europe%29.png"
        );
        let html = r#"<a href="../">up</a><a href="Pok%C3%A9%20%28USA%29.png">x</a>"#;
        assert_eq!(parse_listing(html), ["Poké (USA)"]);
    }

    #[test]
    fn safe_ids() {
        let a = safe_id("C:\\roms\\a b.gba");
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_ne!(a, safe_id("C:\\roms\\a_b.gba"));
        assert!(safe_id(&"é".repeat(500)).len() < 100);
    }

    #[test]
    fn fallback_match() {
        let list: Vec<String> = [
            "Pokemon - Platinum Version (Europe)",
            "Pokemon - Platinum Version (USA) (Rev 1)",
            "Pokemon - Platinum Version (USA)",
            "Pokemon - White Version (USA, Europe) (NDSi Enhanced)",
            "Pokemon - White Version 2 (USA, Europe) (NDSi Enhanced)",
            "Pokemon - Black Version (USA) (Beta)",
        ]
        .map(String::from)
        .to_vec();
        let m = |n| best_match(n, &list);
        assert_eq!(m("Pokémon - Platinum Version (USA)"), Some(list[2].as_str()));
        assert_eq!(m("Pokemon - Platinum Version (USA) (Rev 2)"), Some(list[2].as_str()));
        assert_eq!(m("Pokemon - Platinum Version (Europe) (Rev 1)"), Some(list[0].as_str()));
        assert_eq!(m("Pokemon - Platinum Version"), Some(list[2].as_str()));
        assert_eq!(m("Pokemon - White Version (USA) [!]"), Some(list[3].as_str()));
        assert_eq!(m("Pokemon - Black Version (USA)"), None);
        assert_eq!(m("Pokemon - Pearl Version (USA)"), None);
    }

    #[test]
    fn thumbnails_fit_and_keep_aspect() {
        let t = Temp::new("resize");
        for (w, h, ew, eh) in [(800, 600, 400, 300), (300, 900, 133, 400), (200, 100, 200, 100)] {
            let out = t.0.join("covers").join(format!("{w}.png"));
            save_thumbnail(DynamicImage::new_rgb8(w, h), &out).unwrap();
            let img = load_image(&out).unwrap();
            assert_eq!((img.width(), img.height()), (ew, eh));
        }
    }

    #[test]
    fn custom_cover_wins_and_reset_clears_it() {
        let t = Temp::new("custom");
        let source = t.0.join("pick.png");
        png(&source, 600, 600);
        let state = Mutex::new(store(&t.0));
        let cover = |state: &Mutex<Store>| state.lock().unwrap().game("g1").unwrap().cover.clone();

        set_custom(&state, "g1", &source).unwrap();
        let first = cover(&state).unwrap();
        set_custom(&state, "g1", &source).unwrap();
        let second = cover(&state).unwrap();
        assert_ne!(first, second);
        assert!(!Path::new(&first).exists() && Path::new(&second).exists());

        // A download that was in flight must not replace it.
        assert!(!apply_auto(&mut state.lock().unwrap(), "g1", &t.0.join("auto.png")).unwrap());
        assert_eq!(cover(&state).unwrap(), second);
        assert!(jobs(&state.lock().unwrap()).is_empty());

        clear_cover(&state, "g1").unwrap();
        assert_eq!(cover(&state), None);
        assert!(!Path::new(&second).exists() && source.exists());
        assert_eq!(jobs(&state.lock().unwrap()).len(), 1);
        assert!(apply_auto(&mut state.lock().unwrap(), "g1", &t.0.join("auto.png")).unwrap());

        state.lock().unwrap().games[0].system = "switch".into();
        state.lock().unwrap().games[0].cover = None;
        assert!(jobs(&state.lock().unwrap()).is_empty());
    }

    #[test]
    fn a_game_with_no_art_is_not_asked_for_again_until_a_retry() {
        let t = Temp::new("missing");
        let state = Mutex::new(store(&t.0));
        download(&state, |_| Ok(None), |_| panic!("nothing was downloaded"));
        assert!(jobs(&state.lock().unwrap()).is_empty());
        let saved = Store::load(t.0.clone());
        assert!(saved.games[0].cover_missing, "remembered after a restart");

        retry_missing(&mut state.lock().unwrap()).unwrap();
        assert_eq!(jobs(&state.lock().unwrap()).len(), 1);
    }

    #[test]
    fn a_network_error_is_not_remembered() {
        let t = Temp::new("offline");
        let state = Mutex::new(store(&t.0));
        download(&state, |_| Err("offline".into()), |_| panic!("nothing was downloaded"));
        assert_eq!(jobs(&state.lock().unwrap()).len(), 1);
    }

    #[test]
    fn resetting_a_cover_asks_again_and_a_moved_custom_cover_is_deleted() {
        let t = Temp::new("moved");
        let source = t.0.join("pick.png");
        png(&source, 10, 10);
        let state = Mutex::new(store(&t.0));
        set_custom(&state, "g1", &source).unwrap();
        let cover = state.lock().unwrap().games[0].cover.clone().unwrap();
        state.lock().unwrap().games[0].id = "g2".into();
        state.lock().unwrap().games[0].cover_missing = true;
        clear_cover(&state, "g2").unwrap();
        assert!(!Path::new(&cover).exists() && source.exists());
        assert_eq!(jobs(&state.lock().unwrap()).len(), 1);
    }

    #[test]
    fn runs_do_not_overlap() {
        let run = Mutex::new(RunState::default());
        assert!(begin(&run));
        assert!(!begin(&run));
        assert!(finish_pass(&run));
        assert!(!finish_pass(&run));
        assert!(begin(&run));
    }

    /// Network: `cargo test art -- --ignored`
    #[test]
    #[ignore]
    fn live_covers() {
        let t = Temp::new("live");
        let mut remote = Remote::new();
        let fallbacks = [
            ("Nintendo - Nintendo DS", "Pokémon - Platinum Version (USA) (Rev 9)"),
        ];
        for (i, (system, stem)) in ROMS.iter().chain(&fallbacks).enumerate() {
            let bytes = remote.boxart(system, stem).unwrap().expect(stem);
            let out = t.0.join(format!("{i}.png"));
            save_thumbnail(image::load_from_memory(&bytes).unwrap(), &out).unwrap();
            let img = load_image(&out).unwrap();
            println!("{stem}: {}x{}", img.width(), img.height());
        }
    }
}
