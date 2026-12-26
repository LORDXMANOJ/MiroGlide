//! Windows toasts for phone notifications: click, reply box, dismiss.
//!
//! Uses Windows' own toast API directly. Clicks and answers arrive as events in this process,
//! which is always there: closing the window keeps MiroGlide in the tray.

use super::calls::PhoneCall;
use super::PhoneNotification;
use tauri::AppHandle;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Open,
    Dismiss,
    Reply(String),
}

fn escape(text: &str) -> String {
    text.chars()
        // Control characters are not allowed in XML at all.
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .fold(String::with_capacity(text.len()), |mut out, c| {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&apos;"),
                c => out.push(c),
            }
            out
        })
}

fn xml(n: &PhoneNotification, icon: Option<&str>, quiet: bool) -> String {
    let title = if n.title.is_empty() { &n.app } else { &n.title };
    let image = icon
        .map(|src| format!("<image placement=\"appLogoOverride\" src=\"{}\"/>", escape(src)))
        .unwrap_or_default();
    let reply = if n.can_reply {
        "<input id=\"reply\" type=\"text\" placeHolderContent=\"Reply\"/>\
         <action content=\"Send\" arguments=\"reply\" hint-inputId=\"reply\"/>"
    } else {
        ""
    };
    let sound = if quiet { "<audio silent=\"true\"/>" } else { "" };
    format!(
        "<toast launch=\"open\"><visual><binding template=\"ToastGeneric\">\
         <text>{}</text><text>{}</text><text placement=\"attribution\">{}</text>{image}\
         </binding></visual><actions>{reply}\
         <action content=\"Open\" arguments=\"open\"/><action content=\"Dismiss\" arguments=\"dismiss\"/>\
         </actions>{sound}</toast>",
        escape(title),
        escape(&n.text),
        escape(&n.app),
    )
}

/// Stays on screen and rings until it is answered here or on the phone.
fn call_xml(c: &PhoneCall, icon: Option<&str>) -> String {
    let image = icon
        .map(|src| format!("<image placement=\"appLogoOverride\" hint-crop=\"circle\" src=\"{}\"/>", escape(src)))
        .unwrap_or_default();
    format!(
        "<toast launch=\"show\" scenario=\"incomingCall\" useButtonStyle=\"true\"><visual><binding template=\"ToastGeneric\">\
         <text>{}</text><text>Incoming call. You talk on your phone.</text>\
         <text placement=\"attribution\">{}</text>{image}</binding></visual><actions>\
         <action content=\"Answer\" arguments=\"answer\" hint-buttonStyle=\"Success\"/>\
         <action content=\"Decline\" arguments=\"decline\" hint-buttonStyle=\"Critical\"/></actions>\
         <audio src=\"ms-winsoundevent:Notification.Looping.Call\" loop=\"true\"/></toast>",
        escape(if c.name.is_empty() { "Unknown caller" } else { &c.name }),
        escape(&c.app),
    )
}

/// Windows limits tags to 64 characters; Android's keys can be longer.
fn tag(key: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut h);
    format!("{:016x}", h.finish())
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::HashMap;
    use crate::apps::icons;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};
    use tauri::Manager;
    use windows::core::{IInspectable, Interface, Ref, HSTRING};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::{IPropertyValue, TypedEventHandler};
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::UI::Notifications::{
        ToastActivatedEventArgs, ToastDismissalReason, ToastDismissedEventArgs, ToastNotification,
        ToastNotificationManager,
    };

    const APP_ID: &str = "com.miroglide.app";
    const GROUP: &str = "phone";

    /// Toasts on screen or in Windows' notification center. Their events only arrive while
    /// these objects are alive.
    fn shown() -> &'static Mutex<HashMap<String, ToastNotification>> {
        static S: OnceLock<Mutex<HashMap<String, ToastNotification>>> = OnceLock::new();
        S.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn log(what: &str, e: &windows::core::Error) {
        // Only the error code: never any notification content.
        eprintln!("[toast] {what} failed: {:?}", e.code());
    }

    /// Windows shows toasts only for apps it knows by an id. Installed apps get theirs from a
    /// Start menu shortcut; registering the id works for every copy.
    pub fn init(app: &AppHandle) {
        if let Ok(dir) = app.path().app_config_dir() {
            icons::init(dir.join("icons"));
            let logo = dir.join("icons").join("miroglide.png");
            let _ = std::fs::write(&logo, include_bytes!("../../icons/128x128.png"));
            let key = format!(r"HKCU\Software\Classes\AppUserModelId\{APP_ID}");
            let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            let reg = PathBuf::from(root).join("System32").join("reg.exe");
            for (name, value) in [("DisplayName", "MiroGlide"), ("IconUri", &logo.to_string_lossy())] {
                let args = ["add", &key, "/v", name, "/t", "REG_SZ", "/d", value, "/f"];
                let _ = tauri::async_runtime::block_on(crate::system::run(&reg, &args, crate::system::DEFAULT_TIMEOUT));
            }
        }
        // Safety: plain call with a valid, NUL-terminated string.
        if let Err(e) = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID)) } {
            log("app id", &e);
        }
        // Toasts of an earlier run can't be answered any more.
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.ClearWithId(&HSTRING::from(APP_ID));
        }
    }

    fn typed_reply(args: &ToastActivatedEventArgs) -> windows::core::Result<String> {
        let value = args.UserInput()?.Lookup(&HSTRING::from("reply"))?;
        Ok(value.cast::<IPropertyValue>()?.GetString()?.to_string())
    }

    /// `on_click` gets the pressed button's name; `on_close` runs when the user closes the toast.
    fn put(
        key: &str,
        xml: String,
        popup: bool,
        on_click: impl Fn(&str, &ToastActivatedEventArgs) + Send + Sync + 'static,
        on_close: impl Fn() + Send + Sync + 'static,
    ) -> windows::core::Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        toast.SetTag(&HSTRING::from(tag(key)))?;
        toast.SetGroup(&HSTRING::from(GROUP))?;
        toast.SetSuppressPopup(!popup)?;
        toast.SetExpiresOnReboot(true)?;

        toast.Activated(&TypedEventHandler::new(
            move |_: Ref<ToastNotification>, args: Ref<IInspectable>| {
                let args = args.ok()?.cast::<ToastActivatedEventArgs>()?;
                on_click(&args.Arguments()?.to_string(), &args);
                Ok(())
            },
        ))?;
        toast.Dismissed(&TypedEventHandler::new(
            move |_: Ref<ToastNotification>, args: Ref<ToastDismissedEventArgs>| {
                // Not when it merely timed out or was replaced by a newer one.
                if args.ok()?.Reason()? == ToastDismissalReason::UserCanceled {
                    on_close();
                }
                Ok(())
            },
        ))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)?;
        if let Ok(mut map) = shown().lock() {
            map.insert(key.to_string(), toast);
        }
        Ok(())
    }

    fn display(n: &PhoneNotification, quiet: bool, popup: bool) -> windows::core::Result<()> {
        let (clicked, closed) = (n.clone(), n.clone());
        put(
            &n.id,
            xml(n, icons::file_url(&n.package_name).as_deref(), quiet),
            popup,
            move |button, args| {
                let action = match button {
                    "reply" => Action::Reply(typed_reply(args).unwrap_or_default()),
                    "dismiss" => Action::Dismiss,
                    _ => Action::Open,
                };
                super::super::on_toast(clicked.clone(), action);
            },
            move || super::super::on_toast(closed.clone(), Action::Dismiss),
        )
    }

    /// An incoming call. Closing it only silences the PC: the phone keeps ringing.
    pub fn ring(c: &PhoneCall) {
        let call = c.clone();
        let clicked = move |button: &str, _: &ToastActivatedEventArgs| super::super::on_call_toast(call.clone(), button);
        if let Err(e) = put(&c.id, call_xml(c, icons::file_url(&c.package_name).as_deref()), true, clicked, || {}) {
            log("showing", &e);
        }
    }

    pub fn show(n: &PhoneNotification, quiet: bool) {
        if let Err(e) = display(n, quiet, true) {
            log("showing", &e);
        }
    }

    pub fn refresh(n: &PhoneNotification) {
        if shown().lock().is_ok_and(|m| m.contains_key(&n.id)) {
            if let Err(e) = display(n, true, false) {
                log("updating", &e);
            }
        }
    }

    pub fn remove(key: &str) {
        let known = shown().lock().is_ok_and(|mut m| m.remove(key).is_some());
        if known {
            if let Ok(history) = ToastNotificationManager::History() {
                let _ = history.RemoveGroupedTagWithId(
                    &HSTRING::from(tag(key)),
                    &HSTRING::from(GROUP),
                    &HSTRING::from(APP_ID),
                );
            }
        }
    }

    /// A short message from MiroGlide itself (no buttons, nothing to answer).
    pub fn message(title: &str, text: &str) {
        let show = || -> windows::core::Result<()> {
            let doc = XmlDocument::new()?;
            doc.LoadXml(&HSTRING::from(format!(
                "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
                escape(title),
                escape(text)
            )))?;
            let toast = ToastNotification::CreateToastNotification(&doc)?;
            toast.SetExpiresOnReboot(true)?;
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
        };
        if let Err(e) = show() {
            log("showing", &e);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn init(_: &AppHandle) {}
    pub fn ring(_: &PhoneCall) {}
    pub fn show(_: &PhoneNotification, _: bool) {}
    pub fn refresh(_: &PhoneNotification) {}
    pub fn remove(_: &str) {}
    pub fn message(_: &str, _: &str) {}
}

pub use imp::{init, message, refresh, remove, ring, show};

/// Something the user asked for from a toast didn't work.
pub fn problem(app: &str, text: &str) {
    message(app, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(can_reply: bool) -> PhoneNotification {
        PhoneNotification {
            id: "0|com.whatsapp|1|x|10".into(),
            package_name: "com.whatsapp".into(),
            app: "WhatsApp".into(),
            title: "Tom & <Jerry>".into(),
            text: "\"hi\"\u{1}\nthere".into(),
            time: 0,
            can_reply,
            unread: true,
            stamp: 0,
        }
    }

    #[test]
    fn reply_box_only_when_the_app_offers_one() {
        assert!(xml(&note(true), None, false).contains("<input id=\"reply\""));
        assert!(!xml(&note(false), None, false).contains("<input"));
        assert!(xml(&note(false), None, true).contains("silent"));
    }

    #[test]
    fn message_text_cannot_break_out_of_the_toast() {
        let x = xml(&note(false), None, false);
        assert!(x.contains("Tom &amp; &lt;Jerry&gt;"));
        assert!(x.contains("&quot;hi&quot;\nthere"));
    }

    #[test]
    fn tags_fit_windows_limit() {
        assert_eq!(tag(&"k".repeat(500)).len(), 16);
        assert_ne!(tag("a"), tag("b"));
    }

    /// Windows itself accepts the XML (nothing is shown).
    #[cfg(windows)]
    #[test]
    fn windows_parses_the_toast() {
        use windows::{core::HSTRING, Data::Xml::Dom::XmlDocument};
        let doc = XmlDocument::new().unwrap();
        doc.LoadXml(&HSTRING::from(xml(&note(true), Some("file:///C:/a & b.png"), false))).unwrap();
        let call = PhoneCall {
            id: "k".into(),
            package_name: "com.whatsapp".into(),
            app: "WhatsApp".into(),
            name: "Tom & <Jerry>".into(),
            text: String::new(),
            ringing: true,
            system: false,
        };
        doc.LoadXml(&HSTRING::from(call_xml(&call, Some("file:///C:/a & b.png")))).unwrap();
    }
}
