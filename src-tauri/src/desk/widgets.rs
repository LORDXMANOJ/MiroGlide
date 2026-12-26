//! The phone's widgets on the desktop. The companion app hosts them (`desk/Widgets.kt`) and sends
//! each change as a picture; clicks go back. What is on a widget is never saved or logged.

use crate::phone_link::{self, emit};
use glide_core::overlay::COMPANION_PACKAGE;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Size in Android's dp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Widget {
    pub key: String,
    pub provider: String,
    pub width: u32,
    pub height: u32,
}

/// The widgets on the desktop. `None` while it is closed.
static WANTED: Mutex<Option<Vec<Widget>>> = Mutex::new(None);

fn wanted() -> Option<Vec<Widget>> {
    WANTED.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

/// One at a time, so that an older list never arrives after a newer one.
static SENDING: Mutex<()> = Mutex::new(());
/// The phone link has to allow widgets once for each connection.
static ALLOWED: AtomicBool = AtomicBool::new(false);

/// The phone sends a picture of every one of them, and again whenever one changes.
pub fn show(widgets: Option<Vec<Widget>>) {
    *WANTED.lock().unwrap_or_else(|p| p.into_inner()) = widgets;
    send();
}

/// A new connection to the phone.
pub fn connected() {
    ALLOWED.store(false, Ordering::Relaxed);
    if wanted().is_some() {
        send();
    }
}

/// Waits for adb and the phone: not for the thread that draws windows.
fn send() {
    let _one = SENDING.lock().unwrap_or_else(|p| p.into_inner());
    if wanted().is_some_and(|w| !w.is_empty()) && !ALLOWED.swap(true, Ordering::Relaxed) {
        allow();
    }
    // Asked again: it may have changed while adb was at work. Without a list, the phone stops.
    let _ = phone_link::send(match wanted() {
        Some(widgets) => json!({ "type": "widgets", "want": widgets }),
        None => json!({ "type": "widgets" }),
    });
}

/// Android asks the user before an app may show widgets; adb may say yes for ours. The user is
/// given as a number: some phones crash on "current".
fn allow() {
    if let Some(serial) = phone_link::serial() {
        let args = ["appwidget", "grantbind", "--package", COMPANION_PACKAGE, "--user", "0"];
        let _ = tauri::async_runtime::block_on(crate::adb::shell(&serial, &args));
    }
}

/// A tap on a real home screen lets the widget's app start its music player and the like. Ours is
/// hidden, so Android refuses; for these few seconds adb allows it.
const START_MS: &str = "10000";
/// The app that may start things, and since when.
static MAY_START: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub async fn tap(key: String, x: f64, y: f64) -> Result<(), String> {
    let app = wanted().unwrap_or_default().iter().find(|w| w.key == key).and_then(|w| Some(w.provider.split_once('/')?.0.to_string()));
    if let (Some(app), Some(serial)) = (app.filter(|a| is_package(a)), phone_link::serial()) {
        let still = MAY_START.lock().unwrap_or_else(|p| p.into_inner()).as_ref().is_some_and(|(a, t)| *a == app && t.elapsed() < Duration::from_secs(8));
        if !still {
            let args = ["cmd", "deviceidle", "tempwhitelist", "-d", START_MS, &app];
            let done = tokio::time::timeout(Duration::from_secs(1), crate::adb::shell(&serial, &args)).await;
            if matches!(done, Ok(Ok(_))) {
                *MAY_START.lock().unwrap_or_else(|p| p.into_inner()) = Some((app, Instant::now()));
            }
        }
    }
    let message = json!({ "type": "widgetTap", "key": key, "x": x.clamp(0.0, 1.0), "y": y.clamp(0.0, 1.0) });
    tauri::async_runtime::spawn_blocking(move || phone_link::send(message)).await.map_err(|e| e.to_string())?
}

/// Nothing else may reach the phone's command line.
fn is_package(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
}

/// The answer is the event `desk://widget-kinds`.
pub fn ask_kinds() -> Result<(), String> {
    phone_link::send(json!({ "type": "widgetKinds" }))
}

pub fn on_message(m: &Value) {
    match m["type"].as_str() {
        Some("widget") => emit("desk://widget", json!({ "key": m["key"], "webp": m["webp"], "error": m["error"] })),
        Some("widgetOpens") => emit("desk://widget-opens", m["package"].clone()),
        Some("widgetKinds") => emit("desk://widget-kinds", m["list"].clone()),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_package_names_go_to_the_command_line() {
        assert!(is_package("com.opentune"));
        assert!(is_package("com.Some_App2"));
        assert!(!is_package("a.b; reboot"));
        assert!(!is_package("$(x)"));
        assert!(!is_package(""));
    }
}
