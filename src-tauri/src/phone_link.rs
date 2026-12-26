//! The connection to the companion app's `NotificationBridge` (see that file for the
//! protocol): adb tunnel, one-time token, reading and sending, reconnecting. What arrives goes
//! to the feature it belongs to: notifications and calls, sound, app icons.

use crate::notifications::{self, calls, LinkState, PhoneNotification};
use crate::adb::{Device, DeviceState};
use crate::apps::icons;
use crate::glide::setup;
use crate::settings::SettingsStore;
use crate::sound::{self, app_volumes};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const SOCKET: &str = "localabstract:mirrorforge_notify";
const RECEIVER: &str = "com.mirrorforge.companion/.notify.BridgeReceiver";
const LISTENER: &str = "com.mirrorforge.companion/com.mirrorforge.companion.service.CompanionNotificationListener";

const RETRY: Duration = Duration::from_secs(3);
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Silence after which the phone is asked for a sign of life; after two it counts as gone.
const PING_AFTER: Duration = Duration::from_secs(15);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// Short drops (cable pulled, Wi-Fi hiccup) don't blank the list in the window.
const SHOW_LOST_AFTER: Duration = Duration::from_secs(12);
/// How often to look again after the phone app or access couldn't be set up.
const SETUP_RETRY: Duration = Duration::from_secs(60);

struct Connection {
    stream: TcpStream,
    serial: String,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static CONNECTION: Mutex<Option<Connection>> = Mutex::new(None);
static NEXT_QUESTION: AtomicU64 = AtomicU64::new(1);
static SETUP_AGAIN: AtomicBool = AtomicBool::new(false);

type Answers = HashMap<u64, Sender<Option<String>>>;

fn answers() -> &'static Mutex<Answers> {
    static A: OnceLock<Mutex<Answers>> = OnceLock::new();
    A.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Tells the window that something changed.
pub fn emit(event: &str, payload: impl serde::Serialize + Clone) {
    if let Some(app) = APP.get() {
        let _ = app.emit(event, payload);
    }
}

/// A saved setting; `null` when it was never set.
pub fn setting(key: &str) -> Value {
    APP.get().map(|app| app.state::<SettingsStore>().get(key)).unwrap_or_default()
}

/// adb serial of the phone that is connected.
pub fn serial() -> Option<String> {
    CONNECTION.lock().ok()?.as_ref().map(|c| c.serial.clone())
}

pub fn send(message: Value) -> Result<(), String> {
    let offline = || "Your phone isn't connected right now.".to_string();
    let mut guard = CONNECTION.lock().map_err(|_| offline())?;
    let connection = guard.as_mut().ok_or_else(offline)?;
    connection
        .stream
        .write_all(format!("{message}\n").as_bytes())
        .map_err(|_| offline())
}

/// Why the phone didn't do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Offline,
    /// It may have been done anyway.
    NoAnswer,
    /// The companion app's own word for it, e.g. "gone".
    Refused(String),
}

/// Sends a request and waits until the phone has carried it out.
pub fn ask(mut message: Value) -> Result<(), Problem> {
    let id = NEXT_QUESTION.fetch_add(1, Ordering::Relaxed);
    message["id"] = id.into();
    let (tx, rx) = channel();
    if let Ok(mut a) = answers().lock() {
        a.insert(id, tx);
    }
    let answer = send(message).map(|()| rx.recv_timeout(ANSWER_TIMEOUT));
    if let Ok(mut a) = answers().lock() {
        a.remove(&id);
    }
    match answer {
        Err(_) => Err(Problem::Offline),
        Ok(Err(_)) => Err(Problem::NoAnswer),
        Ok(Ok(Some(code))) => Err(Problem::Refused(code)),
        Ok(Ok(None)) => Ok(()),
    }
}

// ---------------------------------------------------------------------------------------------
// Background thread
// ---------------------------------------------------------------------------------------------

/// Starts connecting. Call once from `lib.rs` setup, after the features are ready.
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    std::thread::Builder::new()
        .name("phone-link".into())
        .spawn(|| {
            let mut state = Setup::default();
            let mut lost_since = Instant::now();
            loop {
                let was_connected = run_once(&mut state);
                if was_connected {
                    lost_since = Instant::now();
                }
                let waiting = notifications::with(|s| s.link == LinkState::Connected);
                if waiting && lost_since.elapsed() >= SHOW_LOST_AFTER {
                    notifications::set_link(LinkState::Waiting, None);
                    calls::clear();
                    sound::clear();
                    app_volumes::stop();
                }
                // Right after a drop, try the other connection (USB <-> Wi-Fi) at once.
                std::thread::sleep(if was_connected { Duration::from_millis(300) } else { RETRY });
            }
        })
        .expect("start the phone link thread");
}

/// The user pressed "Try again": set the phone up from scratch.
pub fn retry() {
    SETUP_AGAIN.store(true, Ordering::Relaxed);
}

/// What is known about each phone (by hardware serial).
#[derive(Default)]
struct Setup {
    /// Has the current app and notification access.
    ready: HashSet<String>,
    retry_at: HashMap<String, Instant>,
    /// The phone app couldn't be installed while this version was on the phone. Phones ask
    /// before installing, so it isn't tried again until something there has changed.
    refused: HashMap<String, (Option<u32>, String)>,
}

/// Connects and stays until the connection ends. True if it was connected.
fn run_once(state: &mut Setup) -> bool {
    let Ok(devices) = tauri::async_runtime::block_on(crate::adb::list_devices()) else {
        return false;
    };
    let Some(device) = devices.into_iter().find(|d| d.state == DeviceState::Online) else {
        return false;
    };
    let hw = device.hardware_serial.clone().unwrap_or_else(|| device.serial.clone());
    if SETUP_AGAIN.swap(false, Ordering::Relaxed) {
        *state = Setup::default();
        notifications::set_link(LinkState::Waiting, None);
    }
    if !state.ready.contains(&hw) {
        if state.retry_at.get(&hw).is_some_and(|t| Instant::now() < *t) {
            return false;
        }
        match set_up(&device, &hw, state) {
            Ok(()) => {
                state.ready.insert(hw.clone());
            }
            Err((link, message, wait)) => {
                state.retry_at.insert(hw, Instant::now() + wait);
                notifications::set_link(link, Some(message));
                return false;
            }
        }
    }
    match connect(&device.serial) {
        Some((tunnel, reader)) => {
            let access = read(reader, tunnel);
            if !access {
                state.ready.remove(&hw);
            }
            true
        }
        None => {
            // Perhaps the phone app was removed or replaced: check everything next time.
            state.ready.remove(&hw);
            false
        }
    }
}

type SetupProblem = (LinkState, String, Duration);

/// The current companion app is installed and may read notifications.
fn set_up(device: &Device, hw: &str, state: &mut Setup) -> Result<(), SetupProblem> {
    let serial = device.serial.as_str();
    let version = setup::companion_version(serial);
    if version.is_none_or(|v| v < setup::COMPANION_VERSION) {
        if let Some((_, why)) = state.refused.get(hw).filter(|(at, _)| *at == version) {
            return Err((LinkState::NeedsApp, why.clone(), SETUP_RETRY));
        }
        notifications::set_link(
            LinkState::Installing,
            Some("If your phone asks, allow it there.".into()),
        );
        if let Err(e) = setup::ensure_companion(serial, None) {
            state.refused.insert(hw.to_string(), (version, e.clone()));
            return Err((LinkState::NeedsApp, e, SETUP_RETRY));
        }
        state.refused.remove(hw);
        // For "Play with phone controller". Phones before Android 13 don't know it.
        shell(serial, &["pm", "grant", glide_core::overlay::COMPANION_PACKAGE, "android.permission.POST_NOTIFICATIONS"]);
    }
    if has_access(serial) {
        return Ok(());
    }
    shell(serial, &["cmd", "notification", "allow_listener", LISTENER]);
    std::thread::sleep(Duration::from_millis(500));
    if has_access(serial) {
        return Ok(());
    }
    // This phone doesn't let adb do it. Open the page once, then only watch for the change.
    let asked = notifications::with(|s| s.link == LinkState::NeedsAccess);
    if !asked {
        shell(serial, &["am", "start", "-a", "android.settings.ACTION_NOTIFICATION_LISTENER_SETTINGS"]);
    }
    Err((
        LinkState::NeedsAccess,
        "On your phone, tap MirrorForge Companion and turn on notification access.".into(),
        RETRY,
    ))
}

fn has_access(serial: &str) -> bool {
    shell(serial, &["settings", "get", "secure", "enabled_notification_listeners"])
        .is_some_and(|list| listener_enabled(&list))
}

fn listener_enabled(list: &str) -> bool {
    let short = LISTENER.replacen("/com.mirrorforge.companion.", "/.", 1);
    list.trim().split(':').any(|c| c == LISTENER || c == short)
}

fn shell(serial: &str, args: &[&str]) -> Option<String> {
    tauri::async_runtime::block_on(crate::adb::shell(serial, args)).ok()
}

/// An `adb forward` that is removed again when dropped.
struct Tunnel {
    serial: String,
    port: u16,
}

impl Tunnel {
    fn open(serial: &str) -> Option<Self> {
        let out = tauri::async_runtime::block_on(crate::adb::adb(&["-s", serial, "forward", "tcp:0", SOCKET])).ok()?;
        Some(Self { serial: serial.to_string(), port: out.trim().parse().ok()? })
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        let port = format!("tcp:{}", self.port);
        let _ = tauri::async_runtime::block_on(crate::adb::adb(&["-s", &self.serial, "forward", "--remove", &port]));
    }
}

fn new_token() -> Option<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn connect(serial: &str) -> Option<(Tunnel, BufReader<TcpStream>)> {
    let token = new_token()?;
    let woken = shell(
        serial,
        &["am", "broadcast", "--include-stopped-packages", "-n", RECEIVER, "--es", "token", &token],
    )?;
    if !woken.contains("Broadcast completed") {
        return None;
    }
    let tunnel = Tunnel::open(serial)?;
    let deadline = Instant::now() + HELLO_TIMEOUT;
    while Instant::now() < deadline {
        // adb accepts the connection even when nobody listens on the phone yet; only a
        // "hello" with our token proves that the companion app is at the other end.
        if let Some(reader) = greet(tunnel.port, &token) {
            let stream = reader.get_ref().try_clone().ok()?;
            stream.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
            *CONNECTION.lock().ok()? = Some(Connection { stream, serial: serial.to_string() });
            return Some((tunnel, reader));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    None
}

fn greet(port: u16, token: &str) -> Option<BufReader<TcpStream>> {
    let stream = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(1)).ok()?;
    stream.set_nodelay(true).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let hello: Value = serde_json::from_str(&line).ok()?;
    if hello["type"] != "hello" || hello["token"] != token {
        return None;
    }
    handle(&hello);
    reader.get_ref().set_read_timeout(Some(PING_AFTER)).ok()?;
    Some(reader)
}

/// Reads until the connection ends. False when the phone says access was taken away.
fn read(mut reader: BufReader<TcpStream>, _tunnel: Tunnel) -> bool {
    let mut access = true;
    let mut silent = 0;
    let mut line: Vec<u8> = Vec::new();
    loop {
        // A timeout keeps what was already read of a line in `line`.
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) if line.ends_with(b"\n") => {
                silent = 0;
                if let Ok(message) = serde_json::from_slice::<Value>(&line) {
                    if message["type"] == "hello" {
                        access = message["access"] == true;
                    }
                    handle(&message);
                }
                line.clear();
            }
            Ok(_) => break, // ended in the middle of a line
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                silent += 1;
                if silent > 2 || send(json!({ "type": "ping" })).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let _ = reader.get_ref().shutdown(Shutdown::Both);
    if let Ok(mut c) = CONNECTION.lock() {
        *c = None;
    }
    crate::xpad::on_link_lost();
    access
}

fn handle(m: &Value) {
    // Every message shows that the phone is there, so a button held on it still counts.
    crate::games::on_sign_of_life();
    crate::xpad::on_sign_of_life();
    let text = |key: &str| m[key].as_str().unwrap_or_default().to_string();
    match m["type"].as_str().unwrap_or_default() {
        "hello" if m["access"] == true => {
            notifications::on_hello();
            calls::clear();
            notifications::set_link(LinkState::Connected, None);
        }
        "icon" => icons::on_icon(&text("package"), &text("app"), m["stamp"].as_i64().unwrap_or_default(), &text("png")),
        "iconsDone" => icons::on_done(),
        "call" => calls::on_call(calls::parse(m)),
        "callEnded" => calls::on_ended(&text("key")),
        "media" => sound::on_media(m),
        "art" => sound::on_art(m),
        "volume" => sound::on_volume(m),
        "padOpen" | "padClosed" | "padState" | "mapPictureAsk" | "mapSave" => {
            // For a phone game or a PC game; one that opens closes the other.
            let phone_game = crate::games::on_message(m);
            if !phone_game || m["type"] == "padOpen" {
                crate::xpad::on_message(m);
            }
        }
        "widget" | "widgetKinds" | "widgetOpens" => crate::desk::widgets::on_message(m),
        "posted" => notifications::on_posted(
            PhoneNotification {
                id: text("key"),
                package_name: text("package"),
                app: text("app"),
                title: text("title"),
                text: text("text"),
                time: m["time"].as_u64().unwrap_or_default(),
                can_reply: m["canReply"] == true,
                unread: false,
                stamp: m["stamp"].as_u64().unwrap_or_default(),
            },
            m["alert"] == true,
            m["quiet"] == true,
        ),
        "synced" => {
            notifications::on_synced();
            crate::games::phone_ready();
            icons::request();
            if let Some(serial) = serial() {
                app_volumes::start(&serial);
                crate::desktop::leftover::clean_up(&serial);
                std::thread::spawn(crate::desk::widgets::connected);
            }
        }
        "removed" => notifications::on_removed(&text("key")),
        "result" => {
            let waiting = m["id"].as_u64().and_then(|id| answers().lock().ok()?.remove(&id));
            if let Some(tx) = waiting {
                let _ = tx.send(m["error"].as_str().map(str::to_string));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_our_listener_among_others() {
        let others = "com.microsoft.appmanager/com.microsoft.mmx.agents.PhoneNotificationsListenerService";
        assert!(!listener_enabled(others));
        assert!(!listener_enabled("null"));
        assert!(listener_enabled(&format!("{others}:{LISTENER}\n")));
        assert!(listener_enabled(
            "com.mirrorforge.companion/.service.CompanionNotificationListener"
        ));
    }

    #[test]
    fn only_the_companion_app_with_our_token_is_accepted() {
        let serve = |line: &'static str| {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = l.local_addr().unwrap().port();
            std::thread::spawn(move || {
                let (mut s, _) = l.accept().unwrap();
                let _ = s.write_all(line.as_bytes());
            });
            port
        };
        // access:false keeps this test away from the shared notification list
        let good = "{\"type\":\"hello\",\"token\":\"secret\",\"access\":false}\n";
        assert!(greet(serve(good), "secret").is_some());
        assert!(greet(serve(good), "other").is_none());
        assert!(greet(serve("{\"type\":\"posted\"}\n"), "secret").is_none());
        assert!(greet(serve(""), "secret").is_none());
    }

    #[test]
    fn tokens_are_long_and_never_repeat() {
        let (a, b) = (new_token().unwrap(), new_token().unwrap());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }
}
