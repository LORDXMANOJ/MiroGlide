//! Phone calls and app calls (WhatsApp, Telegram…): who is calling, answer, decline, hang up.
//! The voice stays on the phone.

use super::{changed, quiet_here, toast};
use crate::phone_link::{self, Problem};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneCall {
    /// Android's notification key.
    pub id: String,
    pub package_name: String,
    pub app: String,
    /// Who is calling: a name or a number.
    pub name: String,
    pub text: String,
    pub ringing: bool,
    /// The phone's own calling app: it also listens to the phone's call keys.
    #[serde(skip)]
    pub system: bool,
}

pub fn parse(m: &Value) -> PhoneCall {
    let text = |key: &str| m[key].as_str().unwrap_or_default().to_string();
    PhoneCall {
        id: text("key"),
        package_name: text("package"),
        app: text("app"),
        name: text("name"),
        text: text("text"),
        ringing: m["ringing"] == true,
        system: m["system"] == true,
    }
}

pub fn on_call(call: PhoneCall) {
    let before = super::with(|s| {
        let before = s.calls.iter().position(|c| c.id == call.id).map(|i| s.calls.remove(i));
        s.calls.push(call.clone());
        before
    });
    let rang = before.is_some_and(|c| c.ringing);
    if call.ringing && !rang {
        if !quiet_here(&call.package_name) {
            toast::ring(&call);
        }
    } else if !call.ringing && rang {
        toast::remove(&call.id); // answered
    }
    changed();
}

pub fn on_ended(id: &str) {
    super::with(|s| s.calls.retain(|c| c.id != id));
    toast::remove(id);
    changed();
}

/// The phone is gone, or tells everything again.
pub fn clear() {
    let gone = super::with(|s| std::mem::take(&mut s.calls));
    gone.iter().for_each(|c| toast::remove(&c.id));
    if !gone.is_empty() {
        changed();
    }
}

/// Android's keys for a call on the phone's own calling app.
fn key_for(action: &str) -> &'static str {
    if action == "answer" { "KEYCODE_CALL" } else { "KEYCODE_ENDCALL" }
}

/// `action`: answer, decline or hangUp. Blocking (waits for the phone).
pub fn act(id: &str, action: &str) -> Result<(), String> {
    if !matches!(action, "answer" | "decline" | "hangUp") {
        return Err("Unknown call action.".into());
    }
    let find = || super::with(|s| s.calls.iter().find(|c| c.id == id).cloned());
    let call = find().ok_or("That call has ended.")?;
    match phone_link::ask(json!({ "type": "call", "key": id, "action": action })) {
        Ok(()) => Ok(()),
        Err(Problem::Offline) => Err("Your phone isn't connected right now.".into()),
        Err(Problem::Refused(code)) if code == "gone" => Err("That call has ended.".into()),
        // Only while the call is still there: without one, the end-call key turns the screen off.
        Err(Problem::Refused(_)) if call.system && find().is_some() => {
            let serial = phone_link::serial().ok_or("Your phone isn't connected right now.")?;
            tauri::async_runtime::block_on(crate::adb::shell(&serial, &["input", "keyevent", key_for(action)]))
                .map(|_| ())
                .map_err(|_| "Your phone didn't react. Use the phone for this call.".into())
        }
        Err(_) => Err(format!("{} didn't react. Use the phone for this call.", call.app)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_call() {
        let c = parse(&json!({ "key": "k", "package": "com.whatsapp", "app": "WhatsApp", "name": "Asha", "ringing": true }));
        assert_eq!((c.name.as_str(), c.ringing, c.system), ("Asha", true, false));
    }

    #[test]
    fn only_answering_uses_the_call_key() {
        assert_eq!(key_for("answer"), "KEYCODE_CALL");
        assert_eq!(key_for("decline"), key_for("hangUp"));
    }

    #[test]
    fn unknown_actions_never_reach_the_phone() {
        assert!(act("k", "record").is_err());
    }
}
