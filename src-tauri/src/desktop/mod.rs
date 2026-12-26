//! Desktop mode: each phone app opens as its own PC window (scrcpy 4.1 `--new-display`).
//!
//! Window behaviour (from user testing, see docs/DESIGN.md):
//! * `--no-vd-system-decorations`: no phone status bar inside the window,
//! * windows are resizable: `--flex-display` makes the app rearrange itself, with 240 dpi so it
//!   picks its bigger (tablet-like) layout,
//! * the few apps that can't stand that ([`PHONE_SHAPED`]), and those the user chose, open with the
//!   phone's own screen size, shown as a picture,
//! * each app's last window size is remembered (per package) and reused,
//! * after a window closed, the app starts fresh on the phone (see `leftover`),
//! * while windows are open, a locked phone is kept awake with its screen dark (see `awake`).
//!
//! Keyboard: windows use scrcpy's default SDK keyboard, whose key events name the window's
//! own display, and on Android 14+ scrcpy gives that display its own focus
//! (`VIRTUAL_DISPLAY_FLAG_OWN_FOCUS`). `--display-ime-policy=local` keeps any on-screen
//! keyboard inside the window instead of popping up on the phone's main screen.

mod awake;
pub mod leftover;
pub mod sizes;
pub mod win32;

use crate::apps::{check, is_serial};
use serde::Serialize;
use sizes::Shape;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Windows `CREATE_NO_WINDOW`.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Desktop-like density so apps use their larger layouts.
pub const DESKTOP_DPI: u32 = 240;
/// A window opened or closed.
const CHANGED_EVENT: &str = "desktop://changed";
pub const PORTRAIT_SIZE: (u32, u32) = (540, 960);
pub const LANDSCAPE_SIZE: (u32, u32) = (1280, 800);

/// Apps that can't be resized; a name ending in a dot means all apps that start with it. The user
/// can still choose otherwise for each app.
/// * The phone maker's own apps (seen with OnePlus Calculator and Camera) take their sizes from the
///   phone's screen, so their buttons are cut off or overlap in any other window.
/// * Instagram keeps one size for all screens: it was tiny on the phone after a resizable window.
const PHONE_SHAPED: [&str; 4] = ["com.oneplus.", "com.oplus.", "com.coloros.", "com.instagram.android"];

/// The shape an app gets unless the user chose one for it. `all_phone` is the choice in the settings.
fn default_shape(package: &str, all_phone: bool) -> Shape {
    let cant = PHONE_SHAPED.iter().any(|p| if p.ends_with('.') { package.starts_with(p) } else { package == *p });
    if all_phone || cant { Shape::Phone } else { Shape::Free }
}

pub fn shape_of(config_dir: &Path, package: &str) -> Shape {
    let all_phone = crate::phone_link::setting("apps.density") == "phone";
    sizes::shapes(config_dir).get(package).copied().unwrap_or_else(|| default_shape(package, all_phone))
}

/// Height of a new window as part of [`PORTRAIT_SIZE`], from the settings.
fn size_factor(setting: &str) -> f64 {
    match setting {
        "small" => 0.75,
        "large" => 1.3,
        _ => 1.0,
    }
}

/// "[server] INFO: New display: 540x960/240 (id=24)"
fn parse_display(line: &str) -> Option<i32> {
    line.split("New display:").nth(1)?.split("(id=").nth(1)?.split(')').next()?.trim().parse().ok()
}

pub fn display_of(id: &str) -> Option<i32> {
    *sessions().lock().unwrap().get(id)?.display.lock().unwrap()
}

#[cfg(windows)]
const SCRCPY_FILE: &str = "scrcpy.exe";
#[cfg(not(windows))]
const SCRCPY_FILE: &str = "scrcpy";

/// scrcpy sits next to adb in `bin/`; falls back to `PATH`.
pub fn scrcpy_path() -> Option<PathBuf> {
    if let Some(adb) = crate::adb::adb_path() {
        if let Some(dir) = adb.parent() {
            let p = dir.join(SCRCPY_FILE);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|d| d.join(SCRCPY_FILE))
            .find(|p| p.is_file())
    })
}

/// One open app window, as the frontend sees it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopWindow {
    pub id: String,
    pub serial: String,
    pub package_name: String,
    pub label: String,
    /// The window is on screen (false while scrcpy is still starting).
    pub ready: bool,
    /// This window plays the phone's sound on the PC.
    pub has_audio: bool,
    pub minimized: bool,
    /// The user is working in it right now.
    pub active: bool,
    pub started_at: u64,
}

struct Entry {
    info: DesktopWindow,
    /// Shows the phone's own screen size as a picture (not resizable freely).
    phone_shaped: bool,
    /// The phone's number for the display this window shows, once scrcpy has told it.
    display: Arc<Mutex<Option<i32>>>,
    child: Arc<Mutex<Child>>,
    hwnd: Arc<Mutex<Option<win32::Hwnd>>>,
}

fn sessions() -> &'static Mutex<HashMap<String, Entry>> {
    static S: OnceLock<Mutex<HashMap<String, Entry>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn list() -> Vec<DesktopWindow> {
    let map = sessions().lock().unwrap();
    let front = crate::desk::window_in_use();
    let mut v: Vec<DesktopWindow> = map
        .values()
        .map(|e| {
            let h = *e.hwnd.lock().unwrap();
            DesktopWindow { minimized: h.is_some_and(win32::is_minimized), active: h == Some(front), ..e.info.clone() }
        })
        .collect();
    v.sort_by_key(|w| w.started_at);
    v
}

pub fn parse_orientation(text: &str) -> Option<i32> {
    let i = text.find("screenOrientation=")?;
    let rest = &text[i + "screenOrientation=".len()..];
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '-')).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Starting size for an app's window (logical units, as scrcpy takes them).
/// The last size is remembered per app; a new one opens tall, as big as the settings say.
fn initial_size(config_dir: &Path, package: &str) -> (u32, u32) {
    fit_to_screen(sizes::get(config_dir, package).unwrap_or_else(|| {
        let f = size_factor(crate::phone_link::setting("apps.windowSize").as_str().unwrap_or_default());
        ((PORTRAIT_SIZE.0 as f64 * f) as u32, (PORTRAIT_SIZE.1 as f64 * f) as u32)
    }))
}

/// The phone's own screen as (width, height, dpi), from `wm size; wm density`.
/// An "Override" line is what the phone uses, and comes after the "Physical" one.
fn parse_screen(text: &str) -> Option<(u32, u32, u32)> {
    let last = |key: &str| text.lines().rev().find(|l| l.contains(key))?.split(": ").nth(1).map(str::trim);
    let (w, h) = last(" size:")?.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?, last(" density:")?.parse().ok()?))
}

/// The user's per-app choice: wide (landscape) or tall (portrait). Applies next time it opens.
pub fn set_landscape(config_dir: &Path, package: &str, landscape: bool) {
    sizes::set(config_dir, package, if landscape { LANDSCAPE_SIZE } else { PORTRAIT_SIZE });
}

/// Apps whose remembered window is wider than tall.
pub fn landscape_packages(config_dir: &Path) -> Vec<String> {
    sizes::all(config_dir).into_iter().filter(|(_, (w, h))| w > h).map(|(p, _)| p).collect()
}

/// Keeps a window inside 90 % of the screen, keeping its shape.
fn fit_to_screen((w, h): (u32, u32)) -> (u32, u32) {
    let area = win32::work_area();
    let scale = win32::system_scale();
    let max_w = (area.width() as f64 / scale * 0.92) as u32;
    let max_h = (area.height() as f64 / scale * 0.9) as u32;
    let mut f = 1.0f64;
    if w > max_w && max_w > 200 {
        f = f.min(max_w as f64 / w as f64);
    }
    if h > max_h && max_h > 200 {
        f = f.min(max_h as f64 / h as f64);
    }
    let w = ((w as f64 * f) as u32).max(240) & !1;
    let h = ((h as f64 * f) as u32).max(240) & !1;
    (w, h)
}

/// Turns scrcpy's last error line into a plain sentence.
fn plain_scrcpy_error(lines: &[String]) -> String {
    let all = lines.join("\n").to_lowercase();
    if all.contains("could not find") && all.contains("app") || all.contains("no app") {
        "That app couldn't be started on your phone.".into()
    } else if all.contains("virtual display") && all.contains("not supported") {
        // Only claim an Android-version problem when scrcpy actually says so.
        "Your phone can't open apps in separate windows (it needs Android 10 or newer).".into()
    } else if all.contains("device") && (all.contains("not found") || all.contains("offline") || all.contains("unauthorized")) {
        "Your phone isn't connected. Reconnect it and try again.".into()
    } else if let Some(err) = lines.iter().rev().find(|l| l.contains("ERROR")) {
        // Unknown failure: show scrcpy's own reason rather than guessing.
        format!("The app window couldn't open: {}", err.trim_start_matches("ERROR:").trim())
    } else {
        "The app window closed straight away. Try again.".into()
    }
}

/// Another scrcpy (e.g. one started outside the app) got in the way of this start.
fn was_disturbed(lines: &[String]) -> bool {
    lines.iter().any(|l| l.contains("Server connection failed"))
}

/// Opens `package` as its own PC window.
pub async fn open(config_dir: PathBuf, serial: String, package: String, label: String) -> Result<DesktopWindow, String> {
    let mut disturbed = false;
    let first = open_once(&config_dir, &serial, &package, &label, &mut disturbed).await;
    if first.is_err() && disturbed {
        return open_once(&config_dir, &serial, &package, &label, &mut disturbed).await;
    }
    first
}

async fn open_once(config_dir: &Path, serial: &str, package: &str, label: &str, disturbed: &mut bool) -> Result<DesktopWindow, String> {
    let (config_dir, serial, package) = (config_dir.to_path_buf(), serial.to_string(), package.to_string());
    check(&serial, &package)?;
    let scrcpy = scrcpy_path().ok_or("The window tools (scrcpy) are missing. Copy them into the app's bin folder.")?;

    // Already open: bring it forward instead of opening a second copy.
    {
        let map = sessions().lock().unwrap();
        if let Some(e) = map.values().find(|e| e.info.serial == serial && e.info.package_name == package) {
            if let Some(h) = *e.hwnd.lock().unwrap() {
                win32::bring_to_front(h);
            }
            return Ok(e.info.clone());
        }
    }

    let (w, h) = initial_size(&config_dir, &package);
    // One window at a time carries the phone's sound (it captures all of the phone's audio;
    // a second capture would only echo).
    let has_audio = !sessions().lock().unwrap().values().any(|e| e.info.has_audio && e.info.serial == serial);
    let label = if label.trim().is_empty() { package.clone() } else { label.trim().chars().take(80).collect() };

    let phone_screen = if shape_of(&config_dir, &package) == Shape::Phone {
        crate::adb::shell(&serial, &["wm size; wm density"]).await.ok().and_then(|t| parse_screen(&t))
    } else {
        None
    };
    let (display, resize) = match phone_screen {
        // The width follows from the picture. A remembered wide window was a turned app: it turns again.
        Some((pw, ph, dpi)) => (format!("--new-display={pw}x{ph}/{dpi}"), (h > w).then(|| format!("--window-height={h}"))),
        // No --window-width/--window-height here: scrcpy 4.1 rejects them with --flex-display;
        // the window takes its size from --new-display=WxH.
        None => (format!("--new-display={w}x{h}/{DESKTOP_DPI}"), Some("--flex-display".to_string())),
    };

    let mut args: Vec<String> = vec![
        format!("--serial={serial}"),
        display,
        format!("--start-app=+{package}"),
        "--no-vd-system-decorations".into(),
        "--display-ime-policy=local".into(),
        format!("--window-title={label}"),
    ];
    args.extend(resize);
    if !has_audio {
        args.push("--no-audio".into());
    }

    let mut cmd = Command::new(&scrcpy);
    cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = scrcpy.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let turn = crate::scrcpy_gate::turn().await;
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't start the app window: {e}"))?;
    let pid = child.id();

    // Keep the last few lines scrcpy prints, for a plain error if it fails to start.
    let log: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));
    if let Some(stderr) = child.stderr.take() {
        let log = log.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut l = log.lock().unwrap();
                if l.len() >= 20 {
                    l.pop_front();
                }
                l.push_back(line);
            }
        });
    }

    let display = Arc::new(Mutex::new(None));
    if let Some(stdout) = child.stdout.take() {
        let display = display.clone();
        std::thread::spawn(move || {
            // Reads to the end: scrcpy must never wait for a full pipe.
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(id) = parse_display(&line) {
                    *display.lock().unwrap() = Some(id);
                }
            }
        });
    }

    let id = format!("win-{}-{}", now_ms(), pid);
    let info = DesktopWindow {
        id: id.clone(),
        serial: serial.clone(),
        package_name: package.clone(),
        label,
        ready: false,
        has_audio,
        minimized: false,
        active: false,
        started_at: now_ms(),
    };
    let child = Arc::new(Mutex::new(child));
    let hwnd = Arc::new(Mutex::new(None));
    sessions().lock().unwrap().insert(
        id.clone(),
        Entry { info: info.clone(), phone_shaped: phone_screen.is_some(), display, child: child.clone(), hwnd: hwnd.clone() },
    );
    if phone_screen.is_none() {
        leftover::add(&package);
    }
    spawn_monitor(id.clone(), config_dir, package, (w, h), child.clone(), pid, hwnd);
    awake::watch(&serial);

    // Usually ready in 1-2 seconds. A window that dies at once is an error worth explaining.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if !sessions().lock().unwrap().contains_key(&id) {
            let lines: Vec<String> = log.lock().unwrap().iter().cloned().collect();
            *disturbed = was_disturbed(&lines);
            return Err(plain_scrcpy_error(&lines));
        }
        if hwnd_of(&id).is_some() {
            break;
        }
    }
    turn.started();
    Ok(sessions().lock().unwrap().get(&id).map(|e| e.info.clone()).unwrap_or(info))
}

pub fn hwnd_of(id: &str) -> Option<win32::Hwnd> {
    let map = sessions().lock().unwrap();
    let e = map.get(id)?;
    let h = *e.hwnd.lock().unwrap();
    h
}

/// Watches one window: finds its HWND, tracks its size, and cleans up when it closes.
fn spawn_monitor(
    id: String,
    config_dir: PathBuf,
    package: String,
    requested: (u32, u32),
    child: Arc<Mutex<Child>>,
    pid: u32,
    hwnd: Arc<Mutex<Option<win32::Hwnd>>>,
) {
    std::thread::spawn(move || {
        // physical px per scrcpy unit, learned from the first measurement
        let mut ratio: Option<f64> = None;
        let mut last_size: Option<(u32, u32)> = None;
        let mut tick = 0u32;
        loop {
            if !matches!(child.lock().unwrap().try_wait(), Ok(None)) {
                break;
            }
            if tick % 4 == 0 {
                let current = *hwnd.lock().unwrap();
                let h = match current {
                    Some(h) if win32::is_window(h) => Some(h),
                    _ => {
                        let found = win32::find_window(pid);
                        if found.is_some() {
                            *hwnd.lock().unwrap() = found;
                            if let Some(e) = sessions().lock().unwrap().get_mut(&id) {
                                e.info.ready = true;
                            }
                            crate::desk::adopt(found.unwrap_or_default());
                            crate::games::window_opened(&id, found.unwrap_or_default());
                            crate::phone_link::emit(CHANGED_EVENT, ());
                        }
                        found
                    }
                };
                if let Some(h) = h.filter(|h| !win32::is_minimized(*h)) {
                    if let Some((pw, ph)) = win32::client_size(h) {
                        let r = *ratio.get_or_insert_with(|| {
                            let rw = pw as f64 / requested.0 as f64;
                            let rh = ph as f64 / requested.1 as f64;
                            // Same factor both ways = DPI scale. Otherwise scrcpy shrank the
                            // window to fit; fall back to the Windows scale.
                            if (rw - rh).abs() < 0.04 { (rw + rh) / 2.0 } else { win32::system_scale() }
                        });
                        if r > 0.1 {
                            last_size = Some(((pw as f64 / r).round() as u32, (ph as f64 / r).round() as u32));
                        }
                    }
                }
            }
            tick = tick.wrapping_add(1);
            std::thread::sleep(Duration::from_millis(250));
        }
        if let Some(size) = last_size {
            if size.0 >= 200 && size.1 >= 200 {
                sizes::set(&config_dir, &package, size);
            }
        }
        let ended = sessions().lock().unwrap().remove(&id);
        crate::games::window_closed(&id);
        if let Some(e) = ended {
            leftover::clean_up(&e.info.serial);
        }
        crate::phone_link::emit(CHANGED_EVENT, ());
    });
}

pub fn close(id: &str) -> Result<(), String> {
    let child = sessions().lock().unwrap().get(id).map(|e| e.child.clone());
    match child {
        Some(c) => {
            let _ = c.lock().unwrap().kill();
            Ok(())
        }
        None => Ok(()), // already closed
    }
}

pub fn close_all() {
    let children: Vec<_> = sessions().lock().unwrap().values().map(|e| e.child.clone()).collect();
    for c in children {
        let _ = c.lock().unwrap().kill();
    }
}

pub fn focus(id: &str) -> Result<(), String> {
    match hwnd_of(id) {
        Some(h) => {
            win32::bring_to_front(h);
            Ok(())
        }
        None => Err("That window is still opening.".into()),
    }
}

pub fn open_hwnds() -> Vec<win32::Hwnd> {
    let map = sessions().lock().unwrap();
    let mut v: Vec<(u64, win32::Hwnd)> = map
        .values()
        .filter_map(|e| e.hwnd.lock().unwrap().filter(|h| win32::is_window(*h)).map(|h| (e.info.started_at, h)))
        .collect();
    v.sort_by_key(|(t, _)| *t);
    v.into_iter().map(|(_, h)| h).collect()
}

pub fn minimize(id: &str) -> Result<(), String> {
    win32::minimize(hwnd_of(id).ok_or("That window is still opening.")?);
    Ok(())
}

/// Largest size for a window in `space` (outer sizes). A picture of the phone's screen keeps its
/// shape, or it would only get black bars.
fn fit_shape(outer: (i32, i32), client: (i32, i32), space: (i32, i32), keep: bool) -> (i32, i32) {
    if !keep {
        return space;
    }
    let frame = (outer.0 - client.0, outer.1 - client.1);
    let f = ((space.0 - frame.0) as f64 / client.0 as f64).min((space.1 - frame.1) as f64 / client.1 as f64);
    ((client.0 as f64 * f) as i32 + frame.0, (client.1 as f64 * f) as i32 + frame.1)
}

fn size_in(h: win32::Hwnd, phone_shaped: bool, space: (i32, i32)) -> (i32, i32) {
    match (win32::window_rect(h), win32::client_size(h)) {
        (Some(o), Some(c)) => fit_shape((o.width(), o.height()), c, space, phone_shaped),
        _ => space,
    }
}

/// Puts one window at the "left" or "right" of the screen, or makes it as "big" as fits.
pub fn snap(id: &str, to: &str) -> Result<(), String> {
    let (h, phone_shaped) = {
        let map = sessions().lock().unwrap();
        let e = map.get(id).ok_or("That window is closed.")?;
        let h = *e.hwnd.lock().unwrap();
        (h.ok_or("That window is still opening.")?, e.phone_shaped)
    };
    win32::restore(h);
    let area = win32::work_area();
    let space = (if to == "big" { area.width() } else { area.width() / 2 }, area.height());
    let (w, hgt) = size_in(h, phone_shaped, space);
    let x = match to {
        "left" => area.left,
        "right" => area.right - w,
        "big" => area.left + (area.width() - w) / 2,
        _ => return Err("Unknown place for a window.".into()),
    };
    win32::place(h, x, area.top, w, hgt);
    win32::bring_to_front(h);
    Ok(())
}

/// Arranges all app windows side by side: up to four in one row, then in two or more rows.
pub fn tile() -> usize {
    let mut wins: Vec<(u64, win32::Hwnd, bool)> = {
        let map = sessions().lock().unwrap();
        map.values().filter_map(|e| Some((e.info.started_at, (*e.hwnd.lock().unwrap())?, e.phone_shaped))).collect()
    };
    wins.retain(|(_, h, _)| win32::is_window(*h));
    wins.sort_by_key(|(t, ..)| *t);
    let n = wins.len();
    if n == 0 {
        return 0;
    }
    let area = win32::work_area();
    let rows = n.div_ceil(4);
    let cols = n.div_ceil(rows);
    let ch = area.height() / rows as i32;
    for (r, row) in wins.chunks(cols).enumerate() {
        let sizes: Vec<_> = row
            .iter()
            .map(|(_, h, phone)| {
                win32::restore(*h);
                size_in(*h, *phone, (area.width() / row.len() as i32, ch))
            })
            .collect();
        let mut x = area.left + (area.width() - sizes.iter().map(|s| s.0).sum::<i32>()) / 2;
        for ((_, h, _), (w, hgt)) in row.iter().zip(sizes) {
            win32::place(*h, x, area.top + r as i32 * ch, w, hgt);
            x += w;
        }
    }
    n
}

/// Stacks all app windows diagonally, keeping their sizes.
pub fn cascade() -> usize {
    let wins = open_hwnds();
    let area = win32::work_area();
    let step = (32.0 * win32::system_scale()) as i32;
    for (i, h) in wins.iter().enumerate() {
        let Some(r) = win32::window_rect(*h) else { continue };
        let w = r.width().min(area.width() - step * 4);
        let hh = r.height().min(area.height() - step * 4);
        let off = step * (i as i32 % 8);
        win32::place(*h, area.left + step + off, area.top + step + off, w, hh);
    }
    for h in &wins {
        win32::bring_to_front(*h);
    }
    wins.len()
}

/// Which phone display gets keys from a physical (e.g. Glide's) keyboard right now.
/// `true` = the phone's own screen. Read-only (`dumpsys window`).
pub async fn keyboard_on_main_screen(serial: &str) -> Result<bool, String> {
    if !is_serial(serial) {
        return Err("That phone isn't connected any more.".into());
    }
    let out = crate::adb::shell(serial, &["dumpsys window displays | grep -m1 mTopFocusedDisplayId"]).await?;
    let id = out
        .split('=')
        .nth(1)
        .and_then(|s| s.trim().parse::<i32>().ok())
        .unwrap_or(0);
    Ok(id == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_resizable_unless_they_cant() {
        assert_eq!(default_shape("com.whatsapp", false), Shape::Free);
        assert_eq!(default_shape("com.whatsapp", true), Shape::Phone);
        assert_eq!(default_shape("com.oplus.camera", false), Shape::Phone);
        assert_eq!(default_shape("com.oneplus.calculator", false), Shape::Phone);
        assert_eq!(default_shape("com.instagram.android", false), Shape::Phone);
        assert_eq!(default_shape("com.instagram.androidtools", false), Shape::Free);
    }

    #[test]
    fn tries_again_only_when_the_start_was_disturbed() {
        assert!(was_disturbed(&["ERROR: Server connection failed".to_string()]));
        assert!(!was_disturbed(&["ERROR: Could not find any ADB device".to_string()]));
    }

    #[test]
    fn a_phone_shaped_window_keeps_its_shape() {
        // 16 px frame left and right, 40 px on top and bottom
        assert_eq!(fit_shape((416, 840), (400, 800), (960, 1020), true), (506, 1020));
        assert_eq!(fit_shape((416, 840), (400, 800), (216, 1020), true), (216, 440));
        assert_eq!(fit_shape((416, 840), (400, 800), (960, 1020), false), (960, 1020));
    }

    #[test]
    fn reads_the_display_number() {
        assert_eq!(parse_display("[server] INFO: New display: 540x960/240 (id=24)"), Some(24));
        assert_eq!(parse_display("[server] INFO: Device: [OnePlus] (id=3)"), None);
    }

    #[test]
    fn reads_the_phone_screen() {
        let both = "Physical size: 1272x2800\nPhysical density: 560\nOverride density: 476\n";
        assert_eq!(parse_screen(both), Some((1272, 2800, 476)));
        assert_eq!(parse_screen("Physical size: 1080x2400\r\nPhysical density: 420\r\n"), Some((1080, 2400, 420)));
        assert_eq!(parse_screen(""), None);
    }

    #[test]
    fn reads_orientation() {
        assert_eq!(parse_orientation("  screenOrientation=14 configChanges=0x4dfb"), Some(14));
        assert_eq!(parse_orientation("screenOrientation=-1 x"), Some(-1));
        assert_eq!(parse_orientation("nothing"), None);
    }
}
