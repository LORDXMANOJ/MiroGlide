//! The desktop: a full-screen home for the phone's apps (like a PC desktop, our own look).
//!
//! Two windows show it. The **desk** (wallpaper and icons) owns the app windows, so Windows always
//! keeps them in front of it. The **bar** covers the whole screen too, but is cut down to its strip
//! at the bottom until it shows a panel, so panels open over the app windows without a flicker.
//!
//! The bar is in front of everything only while the desktop or one of its app windows is used,
//! and hides while an app window fills the whole screen.

pub mod home_screen;
pub mod preview;
pub mod wallpaper;
pub mod widgets;

use crate::desktop::win32::{self, Hwnd, Rect};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const DESK: &str = "desk";
const BAR: &str = "deskbar";
/// Height of the bar in CSS pixels; `--desk-bar-h` in `src/desk/desk.css`.
const BAR_HEIGHT: f64 = 60.0;

#[derive(Clone, Copy)]
struct Desk {
    desk: Hwnd,
    bar: Hwnd,
    screen: Rect,
    bar_height: i32,
}

static OPEN: Mutex<Option<Desk>> = Mutex::new(None);
/// The window in use before the user went to the bar.
static BEFORE_BAR: AtomicIsize = AtomicIsize::new(0);

fn current() -> Option<Desk> {
    *OPEN.lock().unwrap_or_else(|p| p.into_inner())
}

fn space_above_bar(screen: Rect, bar_height: i32) -> Rect {
    Rect { bottom: screen.bottom - bar_height, ..screen }
}

/// The part of the screen for app windows while the desktop is open.
pub fn area() -> Option<Rect> {
    current().map(|d| space_above_bar(d.screen, d.bar_height))
}

fn hwnd(w: &WebviewWindow) -> Result<Hwnd, String> {
    #[cfg(windows)]
    return w.hwnd().map(|h| h.0 as Hwnd).map_err(|e| e.to_string());
    #[cfg(not(windows))]
    {
        let _ = w;
        Err("The desktop needs Windows.".into())
    }
}

/// Call from an async command: Windows can't create a window while another one waits for it.
pub async fn open(app: &AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(DESK) {
        let _ = w.set_focus();
        return Ok(());
    }
    build(app).inspect_err(|_| close(app)).map_err(|e| format!("Couldn't open the desktop: {e}"))
}

fn build(app: &AppHandle) -> Result<(), String> {
    let text = |e: tauri::Error| e.to_string();
    let main = app.get_webview_window("main").ok_or("MiroGlide isn't ready yet.")?;
    let monitor = main.current_monitor().map_err(text)?.or(main.primary_monitor().map_err(text)?).ok_or("no screen found")?;
    let (at, size, scale) = (*monitor.position(), *monitor.size(), monitor.scale_factor());
    // All windows of one app must start WebView2 with the same options.
    let browser_args = app.config().app.windows.first().and_then(|w| w.additional_browser_args.clone()).unwrap_or_default();
    let window = |label: &str, page: &str| {
        WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
            .title("MiroGlide desktop")
            .additional_browser_args(&browser_args)
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .visible(false)
            .position(at.x as f64 / scale, at.y as f64 / scale)
            .inner_size(size.width as f64 / scale, size.height as f64 / scale)
    };
    let desk = window(DESK, "desk.html").build().map_err(text)?;
    let bar = window(BAR, "desk.html#bar").transparent(true).skip_taskbar(true).owner(&desk).map_err(text)?.build().map_err(text)?;

    let screen = Rect { left: at.x, top: at.y, right: at.x + size.width as i32, bottom: at.y + size.height as i32 };
    let d = Desk { desk: hwnd(&desk)?, bar: hwnd(&bar)?, screen, bar_height: (BAR_HEIGHT * scale).round() as i32 };
    for h in [d.desk, d.bar] {
        win32::no_border(h);
        win32::place(h, screen.left, screen.top, screen.width(), screen.height());
    }
    cut_bar(d, false, None);
    *OPEN.lock().unwrap_or_else(|p| p.into_inner()) = Some(d);
    desk.show().map_err(text)?;
    bar.show().map_err(text)?;
    let _ = desk.set_focus();
    for h in crate::desktop::open_hwnds() {
        adopt(h);
    }
    let _ = main.hide();
    watch();
    Ok(())
}

/// Leaves the desktop. App windows stay open.
pub fn close(app: &AppHandle) {
    preview::hide(true);
    let was = OPEN.lock().unwrap_or_else(|p| p.into_inner()).take();
    if was.is_some() {
        // Windows closes owned windows together with their owner.
        for h in crate::desktop::open_hwnds() {
            win32::set_owner(h, 0);
            win32::show(h);
        }
    }
    for label in [BAR, DESK] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.destroy();
        }
    }
    if was.is_some() {
        widgets::show(None);
        crate::tray::show_window(app);
    }
}

/// The window the user works in. A click on the bar doesn't change that.
pub fn window_in_use() -> Hwnd {
    let front = win32::foreground();
    if current().is_some_and(|d| d.bar == front) { BEFORE_BAR.load(Ordering::Relaxed) } else { front }
}

pub fn is_desk(label: &str) -> bool {
    label == DESK || label == BAR
}

/// Puts an app window on the desktop, if it is open.
pub fn adopt(h: Hwnd) {
    let Some(d) = current() else { return };
    win32::set_owner(h, d.desk);
    let nth = crate::desktop::open_hwnds().iter().position(|o| *o == h).unwrap_or(0) as i32;
    if let Some(r) = win32::window_rect(h) {
        let r = settle(r, space_above_bar(d.screen, d.bar_height), nth);
        win32::place(h, r.left, r.top, r.width(), r.height());
    }
}

/// Centre of the free space, each further window a bit lower and to the right, always fully visible.
fn settle(r: Rect, area: Rect, nth: i32) -> Rect {
    let (w, h) = (r.width().min(area.width()), r.height().min(area.height()));
    let step = 36 * (nth % 6);
    let left = (area.left + (area.width() - w) / 2 + step).min(area.right - w);
    let top = (area.top + (area.height() - h) / 2 + step).min(area.bottom - h);
    Rect { left, top, right: left + w, bottom: top + h }
}

/// Windows makes a maximised window as big as the screen; here it ends at the bar.
fn keep_above_bar(h: Hwnd, d: Desk) {
    let area = space_above_bar(d.screen, d.bar_height);
    if let Some(r) = win32::window_rect(h).and_then(|r| shortened(r, area)) {
        win32::place(h, r.left, r.top, r.width(), r.height());
    }
}

/// `None` when it already fits. Its invisible borders stay outside the screen.
fn shortened(r: Rect, area: Rect) -> Option<Rect> {
    let border = (area.left - r.left).max(0);
    (r.bottom > area.bottom + border).then_some(Rect { bottom: area.bottom + border, ..r })
}

/// `card`: a preview above the strip.
fn cut_bar(d: Desk, whole: bool, card: Option<Rect>) {
    let (w, h) = (d.screen.width(), d.screen.height());
    win32::set_visible_parts(d.bar, Rect { left: 0, top: if whole { 0 } else { h - d.bar_height }, right: w, bottom: h }, card);
}

/// The bar shows a panel or menu (`whole`), or only its strip.
pub fn show_panels(whole: bool) {
    preview::hide(true);
    if let Some(d) = current() {
        cut_bar(d, whole, None);
        if whole {
            win32::bring_to_front(d.bar);
        }
    }
}

/// Where the bar belongs right now.
#[derive(Clone, Copy, PartialEq, Debug)]
enum BarPlace {
    Front,
    Behind,
    Hidden,
}

fn bar_place(ours: bool, front: Option<Rect>, is_app: bool, screen: Rect) -> BarPlace {
    let fills = front.is_some_and(|r| r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom);
    match (ours, is_app && fills) {
        (true, true) => BarPlace::Hidden,
        (true, false) => BarPlace::Front,
        _ => BarPlace::Behind,
    }
}

fn watch() {
    std::thread::spawn(|| {
        let mut last = None;
        while let Some(d) = current() {
            let front = win32::foreground();
            if front != 0 {
                if front != d.bar {
                    BEFORE_BAR.store(front, Ordering::Relaxed);
                }
                let is_app = crate::desktop::open_hwnds().contains(&front);
                if is_app && win32::is_maximized(front) {
                    keep_above_bar(front, d);
                }
                let ours = is_app || front == d.desk || front == d.bar;
                let place = bar_place(ours, win32::window_rect(front), is_app, d.screen);
                if last != Some((place, front)) {
                    win32::set_bar(d.bar, place == BarPlace::Front, place == BarPlace::Hidden, front);
                    last = Some((place, front));
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn windows_stay_above_the_bar() {
        let area = space_above_bar(SCREEN, 60);
        let small = Rect { left: 0, top: 0, right: 500, bottom: 900 };
        assert_eq!(settle(small, area, 0), Rect { left: 710, top: 60, right: 1210, bottom: 960 });
        for nth in 0..12 {
            let r = settle(small, area, nth);
            assert!(r.bottom <= 1020 && r.top >= 0 && r.width() == 500 && r.height() == 900);
        }
        let huge = Rect { left: 0, top: 0, right: 4000, bottom: 4000 };
        assert_eq!(settle(huge, area, 3), area);
    }

    #[test]
    fn a_maximised_window_ends_at_the_bar() {
        let area = space_above_bar(SCREEN, 60);
        let whole = Rect { left: -8, top: -8, right: 1928, bottom: 1088 };
        let fits = shortened(whole, area).unwrap();
        assert_eq!(fits, Rect { bottom: 1028, ..whole });
        assert_eq!(shortened(fits, area), None);
        assert_eq!(bar_place(true, Some(fits), true, SCREEN), BarPlace::Front);
    }

    #[test]
    fn the_bar_makes_room_for_full_screen_apps_only() {
        let window = Some(Rect { left: 100, top: 100, right: 600, bottom: 900 });
        assert_eq!(bar_place(true, window, true, SCREEN), BarPlace::Front);
        assert_eq!(bar_place(true, Some(SCREEN), true, SCREEN), BarPlace::Hidden);
        assert_eq!(bar_place(true, Some(SCREEN), false, SCREEN), BarPlace::Front); // the desk itself
        assert_eq!(bar_place(false, Some(SCREEN), false, SCREEN), BarPlace::Behind); // another PC program
    }
}
