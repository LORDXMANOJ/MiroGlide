//! Tray icon: MiroGlide keeps running (notifications, Glide) when its window is closed.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager};

/// Command-line flag used when Windows starts MiroGlide: tray only, no window.
pub const HIDDEN_FLAG: &str = "--hidden";

pub fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn quit(app: &AppHandle) {
    let app = app.clone();
    // Stopping Glide talks to the phone; the menu must not wait for that.
    std::thread::spawn(move || {
        crate::glide::stop();
        crate::games::shutdown();
        crate::desktop::close_all();
        if let Some(serial) = crate::phone_link::serial() {
            crate::desktop::leftover::clean_up_now(&serial);
        }
        app.exit(0);
    });
}

pub fn init(app: &App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open MiroGlide", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &exit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("MiroGlide")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_window(app),
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
