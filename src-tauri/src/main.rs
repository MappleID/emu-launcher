//! Command wiring.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod art;
mod launch;
mod library;
mod model;

use model::{Library, Settings};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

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
        .invoke_handler(tauri::generate_handler![
            get_library, rescan, save_settings, rename_game, launch_game, fetch_covers, set_cover, reset_cover
        ])
        .run(tauri::generate_context!())
        .expect("error while running the launcher");
}
