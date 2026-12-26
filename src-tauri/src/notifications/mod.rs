//! Phone notifications on the PC: the list for the window, Windows toasts, dismiss and reply.
//! Calls are in [`calls`].
//!
//! The companion app's notification listener sends them through [`crate::phone_link`].
//! Everything is received here in Rust, so it works while the window is hidden. The text
//! lives in memory only: it is never logged and never written to disk by MiroGlide. (Windows
//! keeps toasts in its own notification history until they are cleared or the PC restarts.)

pub mod calls;
pub mod toast;

use crate::phone_link::{self, setting, Problem};
use calls::PhoneCall;
use serde::Serialize;
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Sent to the window whenever [`state`] would return something new.
const CHANGED_EVENT: &str = "notifications-changed";
const MAX_ITEMS: usize = 200;

/// Settings (see `SETTING_KEYS` in `src/lib/settings.tsx`).
const DO_NOT_DISTURB: &str = "notifications.doNotDisturb";
/// Package name -> app name.
const MUTED_APPS: &str = "notifications.mutedApps";
/// Open the chat itself instead of only the app. Off until it is proven on a phone.
const OPEN_CHAT: &str = "notifications.openChat";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneNotification {
    /// Android's notification key.
    pub id: String,
    pub package_name: String,
    /// App name, e.g. "WhatsApp".
    pub app: String,
    pub title: String,
    pub text: String,
    /// Unix ms.
    pub time: u64,
    pub can_reply: bool,
    pub unread: bool,
    /// When the newest chat message was sent (0 = not a chat): tells "ok" from a second "ok".
    #[serde(skip)]
    pub stamp: u64,
}

/// What stands between the phone and its notifications right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkState {
    /// No phone connected, or connecting right now.
    #[default]
    Waiting,
    Connected,
    /// The user has to allow notification access on the phone (its page is open there).
    NeedsAccess,
    /// The phone app is being installed or updated right now.
    Installing,
    /// The phone app couldn't be installed or updated.
    NeedsApp,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsState {
    pub available: bool,
    pub unread: usize,
    /// Newest first.
    pub items: Vec<PhoneNotification>,
    pub calls: Vec<PhoneCall>,
    pub link: LinkState,
    /// What to do, in plain language.
    pub message: Option<String>,
}

#[derive(Default)]
pub(crate) struct Store {
    items: Vec<PhoneNotification>,
    calls: Vec<PhoneCall>,
    pub(crate) link: LinkState,
    message: Option<String>,
    /// Keys received since "hello": anything else is gone from the phone.
    syncing: Option<Vec<String>>,
    /// The first list after the app starts is old news; later ones may hold missed messages.
    synced_before: bool,
}

fn store() -> &'static Mutex<Store> {
    static S: OnceLock<Mutex<Store>> = OnceLock::new();
    S.get_or_init(Default::default)
}

pub(crate) fn with<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    let mut guard = match store().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    f(&mut guard)
}

static APP: OnceLock<AppHandle> = OnceLock::new();

/// Call once from `lib.rs` setup, before `phone_link::init`.
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    toast::init(app);
}

fn changed() {
    phone_link::emit(CHANGED_EVENT, ());
}

fn is_quiet(do_not_disturb: &serde_json::Value, muted: &serde_json::Value, package: &str) -> bool {
    *do_not_disturb == true || muted.get(package).is_some()
}

/// The user doesn't want pop-ups from this app, or none at all. It still shows in the list.
fn quiet_here(package: &str) -> bool {
    is_quiet(&setting(DO_NOT_DISTURB), &setting(MUTED_APPS), package)
}

fn config_dir() -> Option<PathBuf> {
    APP.get()?.path().app_config_dir().ok()
}

pub fn state() -> NotificationsState {
    with(|s| NotificationsState {
        available: s.link == LinkState::Connected,
        unread: s.items.iter().filter(|n| n.unread).count(),
        items: s.items.clone(),
        calls: s.calls.clone(),
        link: s.link,
        message: s.message.clone(),
    })
}

pub(crate) fn set_link(link: LinkState, message: Option<String>) {
    let new = with(|s| {
        let new = s.link != link || s.message != message;
        s.link = link;
        s.message = message;
        new
    });
    if new {
        changed();
    }
}

// ---------------------------------------------------------------------------------------------
// From the phone
// ---------------------------------------------------------------------------------------------

/// How a notification should show up on the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Show {
    /// Pop up.
    Alert,
    /// Change a toast that is already there, without popping up again.
    Refresh,
    Nothing,
}

impl Store {
    fn begin_sync(&mut self) {
        self.syncing = Some(Vec::new());
    }

    fn posted(&mut self, mut n: PhoneNotification, alert: bool) -> Show {
        let syncing = self.syncing.is_some();
        if let Some(keys) = &mut self.syncing {
            keys.push(n.id.clone());
        }
        let old = self.items.iter().position(|o| o.id == n.id).map(|i| self.items.remove(i));
        let same = old.as_ref().is_some_and(|o| o.title == n.title && o.text == n.text && o.stamp == n.stamp);
        let show = if same {
            Show::Nothing
        } else if syncing {
            // Arrived while the PC was away (but not: everything that was there at the start).
            if self.synced_before { Show::Alert } else { Show::Nothing }
        } else if alert {
            Show::Alert
        } else {
            Show::Refresh
        };
        n.unread = show == Show::Alert || old.as_ref().is_some_and(|o| o.unread);
        let at = self.items.iter().position(|o| o.time <= n.time).unwrap_or(self.items.len());
        self.items.insert(at, n);
        self.items.truncate(MAX_ITEMS);
        show
    }

    /// Returns the notifications that disappeared while the PC was away.
    fn end_sync(&mut self) -> Vec<String> {
        self.synced_before = true;
        let Some(keys) = self.syncing.take() else { return Vec::new() };
        let gone = self.items.iter().filter(|n| !keys.contains(&n.id)).map(|n| n.id.clone()).collect();
        self.items.retain(|n| keys.contains(&n.id));
        gone
    }
}

pub(crate) fn on_hello() {
    with(Store::begin_sync);
}

pub(crate) fn on_posted(n: PhoneNotification, alert: bool, quiet: bool) {
    let show = with(|s| s.posted(n.clone(), alert));
    match show {
        Show::Alert if quiet_here(&n.package_name) => {}
        Show::Alert => toast::show(&n, quiet),
        Show::Refresh => toast::refresh(&n),
        Show::Nothing => {}
    }
    changed();
}

pub(crate) fn on_removed(key: &str) {
    with(|s| s.items.retain(|n| n.id != key));
    toast::remove(key);
    changed();
}

pub(crate) fn on_synced() {
    for key in with(Store::end_sync) {
        toast::remove(&key);
    }
    changed();
}

// ---------------------------------------------------------------------------------------------
// From the user (window or toast)
// ---------------------------------------------------------------------------------------------

fn find(id: &str) -> Option<PhoneNotification> {
    with(|s| s.items.iter().find(|n| n.id == id).cloned())
}

/// Sets the phone up again after something was refused there.
pub fn retry() {
    phone_link::retry();
}

pub fn mark_read() {
    with(|s| s.items.iter_mut().for_each(|n| n.unread = false));
    changed();
}

/// Removes notifications on the phone; the phone confirms with "removed".
pub fn dismiss(ids: &[String]) -> Result<(), String> {
    ids.iter().try_for_each(|id| phone_link::send(json!({ "type": "dismiss", "key": id })))?;
    with(|s| s.items.retain(|n| !ids.contains(&n.id)));
    ids.iter().for_each(|id| toast::remove(id));
    changed();
    Ok(())
}

/// Blocking (waits for the phone's answer): call from `spawn_blocking`.
pub fn reply(id: &str, text: &str) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Type a message first.".into());
    }
    phone_link::ask(json!({ "type": "reply", "key": id, "text": text })).map_err(|e| match e {
        Problem::Offline => "Your phone isn't connected right now.",
        // It may still have gone out, so don't invite sending it twice.
        Problem::NoAnswer => "Your phone didn't confirm the reply. Check the chat before sending it again.",
        Problem::Refused(code) => reply_problem(&code),
    })?;
    with(|s| s.items.iter_mut().filter(|n| n.id == id).for_each(|n| n.unread = false));
    changed();
    Ok(())
}

fn reply_problem(code: &str) -> &'static str {
    match code {
        "locked" => "This app only accepts replies while your phone is unlocked.",
        "gone" => "That notification is gone from your phone, so it can't be answered here.",
        "unsupported" => "This app doesn't offer replies from notifications.",
        _ => "The app on your phone didn't accept the reply.",
    }
}

/// Opens the notification's app in its own PC window.
pub async fn open(id: &str) -> Result<(), String> {
    let n = find(id).ok_or("That notification is gone from your phone.")?;
    open_app(n).await?;
    with(|s| s.items.iter_mut().filter(|n| n.id == id).for_each(|n| n.unread = false));
    changed();
    Ok(())
}

async fn open_app(n: PhoneNotification) -> Result<(), String> {
    let serial = phone_link::serial().ok_or("Your phone isn't connected right now.")?;
    let dir = config_dir().ok_or("MiroGlide's settings folder is missing.")?;
    let window = crate::desktop::open(dir, serial, n.package_name, n.app).await?;
    if setting(OPEN_CHAT) == true {
        // If the phone refuses, the app itself is open anyway.
        tauri::async_runtime::spawn(open_chat(n.id, window.id));
    }
    Ok(())
}

async fn open_chat(key: String, window: String) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let display = loop {
        match crate::desktop::display_of(&window) {
            Some(id) => break id,
            None if Instant::now() > deadline => return,
            None => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    };
    let ask = move || phone_link::ask(json!({ "type": "open", "key": key, "display": display }));
    if let Ok(Err(e)) = tauri::async_runtime::spawn_blocking(ask).await {
        eprintln!("[notifications] opening the chat: {e:?}");
    }
}

/// A click, answer or close on a Windows toast.
fn on_toast(n: PhoneNotification, action: toast::Action) {
    tauri::async_runtime::spawn(async move {
        let result = match action {
            toast::Action::Open => {
                with(|s| s.items.iter_mut().filter(|o| o.id == n.id).for_each(|o| o.unread = false));
                changed();
                open_app(n.clone()).await
            }
            toast::Action::Dismiss => dismiss(std::slice::from_ref(&n.id)),
            toast::Action::Reply(text) => {
                let id = n.id.clone();
                tauri::async_runtime::spawn_blocking(move || reply(&id, &text))
                    .await
                    .unwrap_or_else(|_| Err("The reply wasn't sent. Try again.".into()))
            }
        };
        if let Err(problem) = result {
            toast::problem(&n.app, &problem);
        }
    });
}

/// A button on an incoming-call toast ("show" = the toast itself).
fn on_call_toast(call: PhoneCall, button: &str) {
    let button = button.to_string();
    std::thread::spawn(move || {
        if button == "show" {
            if let Some(app) = APP.get() {
                crate::tray::show_window(app);
            }
        } else if let Err(problem) = calls::act(&call.id, &button) {
            toast::problem(&call.app, &problem);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, text: &str, time: u64) -> PhoneNotification {
        PhoneNotification {
            id: id.into(),
            package_name: "com.whatsapp".into(),
            app: "WhatsApp".into(),
            title: "Asha".into(),
            text: text.into(),
            time,
            can_reply: true,
            unread: false,
            stamp: 0,
        }
    }

    fn empty() -> Store {
        Store::default()
    }

    #[test]
    fn pop_ups_can_be_turned_off_for_one_app_or_all() {
        let muted = json!({ "com.whatsapp": "WhatsApp" });
        assert!(is_quiet(&json!(null), &muted, "com.whatsapp"));
        assert!(!is_quiet(&json!(false), &muted, "com.other"));
        assert!(is_quiet(&json!(true), &json!(null), "com.other"));
        assert!(!is_quiet(&json!(null), &json!(null), "com.other"));
    }

    #[test]
    fn first_list_is_silent_then_new_ones_alert_once() {
        let mut s = empty();
        s.begin_sync();
        assert_eq!(s.posted(note("a", "hi", 1), false), Show::Nothing);
        s.end_sync();
        assert!(!s.items[0].unread);

        assert_eq!(s.posted(note("b", "new", 2), true), Show::Alert);
        assert_eq!(s.posted(note("b", "new", 2), true), Show::Nothing); // the same again
        assert_eq!(s.posted(note("b", "newer", 3), true), Show::Alert);
        let again = PhoneNotification { stamp: 9, ..note("b", "newer", 3) };
        assert_eq!(s.posted(again, true), Show::Alert); // the same words, sent once more
        assert_eq!(s.posted(note("b", "edited", 4), false), Show::Refresh);
        assert_eq!(s.items.len(), 2);
        assert_eq!(s.items[0].id, "b"); // newest first
        assert!(s.items[0].unread);
    }

    #[test]
    fn reconnect_alerts_only_what_was_missed() {
        let mut s = empty();
        s.begin_sync();
        s.posted(note("a", "hi", 1), false);
        s.posted(note("b", "yo", 2), false);
        s.end_sync();

        s.begin_sync();
        assert_eq!(s.posted(note("a", "hi", 1), false), Show::Nothing);
        assert_eq!(s.posted(note("c", "missed", 3), false), Show::Alert);
        assert_eq!(s.end_sync(), vec!["b".to_string()]); // cleared on the phone meanwhile
        assert_eq!(s.items.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["c", "a"]);
    }
}
