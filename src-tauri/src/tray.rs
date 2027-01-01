//! Keeping the launcher in the tray while a game runs, and bringing its window back.
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

const TRAY: &str = "main";

/// Our own record, as a window also counts as invisible when macOS hides the whole app.
static HIDDEN: AtomicBool = AtomicBool::new(false);

#[derive(Debug, PartialEq)]
pub enum OnClose {
    Hide,
    Quit,
}

/// What closing the launcher's window does.
pub fn on_close(game_running: bool) -> OnClose {
    if game_running {
        OnClose::Hide
    } else {
        OnClose::Quit
    }
}

/// Whether the launcher exits when a game ends: only if it was closed, not brought back, and
/// there is no error to show.
pub fn exit_after_game(window_hidden: bool, failed: bool) -> bool {
    window_hidden && !failed
}

pub fn is_hidden() -> bool {
    HIDDEN.load(Ordering::SeqCst)
}

/// Hides the launcher behind a tray icon and closes the themes window.
pub fn hide(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    if let Some(themes) = app.get_webview_window("themes") {
        let _ = themes.close();
    }
    if let Err(e) = add_icon(app) {
        // Without an icon a hidden window could not be found again.
        eprintln!("tray: {e}");
        let _ = window.minimize();
        return;
    }
    match window.hide() {
        Ok(()) => HIDDEN.store(true, Ordering::SeqCst),
        Err(e) => eprintln!("tray: could not hide the window: {e}"),
    }
}

/// Shows, restores and focuses the launcher, and takes the tray icon away.
pub fn show(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    let result = window.show().and_then(|_| window.unminimize()).and_then(|_| window.set_focus());
    if let Err(e) = result {
        eprintln!("tray: could not show the window: {e}");
        return;
    }
    HIDDEN.store(false, Ordering::SeqCst);
    if let Some(icon) = app.tray_by_id(TRAY) {
        let _ = icon.set_visible(false);
    }
}

/// Made on first use and only hidden afterwards, so its handlers are registered once.
fn add_icon(app: &AppHandle) -> tauri::Result<()> {
    if let Some(icon) = app.tray_by_id(TRAY) {
        return icon.set_visible(true);
    }
    let open = MenuItem::with_id(app, "show", "Show", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut builder = TrayIconBuilder::with_id(TRAY)
        .tooltip("Emu Launcher")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show(app),
            "quit" => {
                crate::launch::save_session(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|icon, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show(icon.app_handle());
            }
        });
    if let Some(image) = app.default_window_icon() {
        builder = builder.icon(image.clone());
    }
    builder.build(app).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_hides_only_while_a_game_runs() {
        assert_eq!(on_close(true), OnClose::Hide);
        assert_eq!(on_close(false), OnClose::Quit);
    }

    #[test]
    fn the_launcher_exits_after_a_game_only_if_still_hidden() {
        assert!(exit_after_game(true, false));
        assert!(!exit_after_game(true, true), "the error has to be shown");
        assert!(!exit_after_game(false, false));
        assert!(!exit_after_game(false, true));
    }
}
