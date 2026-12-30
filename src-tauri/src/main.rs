//! Command wiring.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod art;
mod launch;
mod library;
mod model;
mod mods;

use model::{Library, Look, Settings};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub type AppState = Mutex<library::Store>;

#[tauri::command]
fn get_library(state: State<AppState>) -> Library {
    state.lock().unwrap().library()
}

#[tauri::command(async)]
fn rescan(state: State<AppState>) -> Result<Library, String> {
    let mut store = state.lock().unwrap();
    store.rescan()?;
    Ok(store.library())
}

#[tauri::command(async)]
fn save_settings(state: State<AppState>, settings: Settings) -> Result<Library, String> {
    let mut store = state.lock().unwrap();
    store.settings = settings;
    store.rescan()?;
    Ok(store.library())
}

// Async: creating a window from a synchronous command deadlocks on Windows.
#[tauri::command(async)]
fn open_themes(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("themes") {
        return window.unminimize().and_then(|_| window.set_focus()).map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(&app, "themes", WebviewUrl::App("themes.html".into()))
        .title("Customize themes")
        .inner_size(440.0, 700.0)
        .min_inner_size(380.0, 420.0)
        .build()
        .map(|_| ())
        .map_err(|e| format!("Could not open the themes window: {e}"))
}

#[tauri::command]
fn close_themes(window: WebviewWindow) -> Result<(), String> {
    window.close().map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn save_look(state: State<AppState>, look: Look) -> Result<(), String> {
    let mut store = state.lock().unwrap();
    store.settings.theme = look.theme;
    store.settings.accent = look.accent;
    store.settings.cover_size = look.cover_size;
    store.save()
}

#[tauri::command]
fn rename_game(state: State<AppState>, id: String, title: String) -> Result<Library, String> {
    let mut store = state.lock().unwrap();
    store.rename(&id, &title)?;
    Ok(store.library())
}

#[tauri::command(async)]
fn launch_game(app: AppHandle, id: String) -> Result<(), String> {
    launch::launch(app, id)
}

#[tauri::command(async)]
fn open_mods(app: AppHandle, id: String) -> Result<Option<String>, String> {
    mods::open(app, id)
}

#[tauri::command]
fn fetch_covers(app: AppHandle) {
    art::fetch_missing(app)
}

#[tauri::command(async)]
fn set_cover(app: AppHandle, id: String) -> Result<Library, String> {
    art::pick_custom(&app, &id)?;
    Ok(app.state::<AppState>().lock().unwrap().library())
}

#[tauri::command(async)]
fn reset_cover(app: AppHandle, id: String) -> Result<Library, String> {
    art::reset(&app, &id)?;
    Ok(app.state::<AppState>().lock().unwrap().library())
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            app.manage(Mutex::new(library::Store::load(data_dir)));
            Ok(())
        })
        .on_window_event(|window, event| {
            if !matches!(event, WindowEvent::Destroyed) {
                return;
            }
            match window.label() {
                "themes" => {
                    let _ = window.app_handle().emit_to("main", "themes-closed", ());
                }
                // Closing the launcher also closes the themes window.
                "main" => window.app_handle().exit(0),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_library, rescan, save_settings, rename_game, launch_game, fetch_covers, set_cover, reset_cover,
            open_themes, close_themes, save_look, open_mods
        ])
        .run(tauri::generate_context!())
        .expect("error while running the launcher");
}
