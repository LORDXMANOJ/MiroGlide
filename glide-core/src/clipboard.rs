//! Clipboard follows the cursor (text only): entering the phone sends the PC clipboard to the
//! phone (no paste), returning brings back whatever was copied on the phone during the visit.
//!
//! The decisions are pure functions (unit-tested); `ClipboardFollower` (Windows) wires them to
//! the PC clipboard and a `GlideSession`. Rules:
//! - never write a clipboard that already holds the text (no echo loops, no needless writes);
//! - phone text comes back only if it changed while the cursor was on the phone, so a stale phone
//!   clipboard never replaces newer PC content;
//! - line endings travel as LF to the phone and CRLF to the PC, and compare as equal.

use crate::capture::ReleaseReason;
use crate::protocol::CLIPBOARD_TEXT_MAX_LENGTH;
use std::time::Duration;

/// Longest wait for the phone's answer when returning to the PC.
pub const RETURN_TIMEOUT: Duration = Duration::from_millis(300);

/// Text equality that ignores CRLF vs LF.
pub fn same_text(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let norm = |s: &str| s.replace("\r\n", "\n");
    norm(a) == norm(b)
}

/// PC text as the phone gets it (LF line endings).
pub fn phone_form(pc: &str) -> String {
    pc.replace("\r\n", "\n")
}

/// Phone text as the PC gets it (CRLF line endings).
pub fn pc_form(phone: &str) -> String {
    phone.replace("\r\n", "\n").replace('\n', "\r\n")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToPhone {
    /// Nothing to send (no text, or the phone already holds it).
    Nothing,
    /// Over scrcpy's limit (UTF-8 bytes as sent); skipped.
    TooLong(usize),
    Send(String),
}

/// Entering the phone: `pc` = PC clipboard text, `phone` = what the phone is known to hold.
pub fn decide_to_phone(pc: Option<&str>, phone: Option<&str>) -> ToPhone {
    let Some(pc) = pc.filter(|t| !t.is_empty()) else { return ToPhone::Nothing };
    if phone.is_some_and(|p| same_text(p, pc)) {
        return ToPhone::Nothing;
    }
    let text = phone_form(pc);
    if text.len() > CLIPBOARD_TEXT_MAX_LENGTH {
        return ToPhone::TooLong(text.len());
    }
    ToPhone::Send(text)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToPc {
    /// No text on the phone, or it did not change during the visit.
    Nothing,
    /// The PC already holds the phone's (new) text: nothing to write.
    InSync,
    Write(String),
}

/// Returning to the PC: `phone` = phone clipboard now, `at_entry` = phone clipboard when the
/// cursor entered, `pc` reads the PC clipboard (only called when the phone text is new).
pub fn decide_to_pc(
    phone: Option<&str>,
    at_entry: Option<&str>,
    pc: impl FnOnce() -> Option<String>,
) -> ToPc {
    let Some(phone) = phone.filter(|t| !t.is_empty()) else { return ToPc::Nothing };
    if at_entry.is_some_and(|e| same_text(e, phone)) {
        return ToPc::Nothing;
    }
    if pc().is_some_and(|p| same_text(&p, phone)) {
        return ToPc::InSync;
    }
    ToPc::Write(pc_form(phone))
}

/// Whether a release should bring the phone clipboard back. Not on shutdown, and not when the
/// phone is unreachable anyway.
pub fn pull_on_release(reason: Option<ReleaseReason>) -> bool {
    !matches!(
        reason,
        Some(ReleaseReason::Shutdown | ReleaseReason::SessionDied | ReleaseReason::DeviceGone)
    )
}

/// PC clipboard access (CF_UNICODETEXT).
#[cfg(windows)]
pub mod pc {
    use std::time::Duration;
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

    const FORMAT: u32 = CF_UNICODETEXT as u32;

    struct Opened;
    impl Drop for Opened {
        fn drop(&mut self) {
            unsafe { CloseClipboard() };
        }
    }

    /// Another app may hold the clipboard for a moment: retry briefly.
    fn open() -> Option<Opened> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return Some(Opened);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    /// The PC clipboard's text, if it holds any.
    pub fn read_text() -> Option<String> {
        unsafe {
            // Doesn't open the clipboard, so images/files are skipped without disturbing anyone.
            if IsClipboardFormatAvailable(FORMAT) == 0 {
                return None;
            }
            let _open = open()?;
            let h = GetClipboardData(FORMAT);
            if h.is_null() {
                return None;
            }
            let p = GlobalLock(h) as *const u16;
            if p.is_null() {
                return None;
            }
            let units = GlobalSize(h) / 2;
            let s = std::slice::from_raw_parts(p, units);
            let len = s.iter().position(|&c| c == 0).unwrap_or(units);
            let text = String::from_utf16_lossy(&s[..len]);
            GlobalUnlock(h);
            Some(text)
        }
    }

    /// Replace the PC clipboard with `text`. False if the clipboard could not be written.
    pub fn write_text(text: &str) -> bool {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
            if h.is_null() {
                return false;
            }
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() {
                GlobalFree(h);
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
            GlobalUnlock(h);
            let Some(_open) = open() else {
                GlobalFree(h);
                return false;
            };
            if EmptyClipboard() == 0 || SetClipboardData(FORMAT, h).is_null() {
                GlobalFree(h);
                return false;
            }
            true // the system owns `h` now
        }
    }
}

/// Per-engine clipboard state, driven by the worker thread (never the hook thread).
#[cfg(windows)]
#[derive(Default)]
pub struct ClipboardFollower {
    /// What the phone clipboard held when the cursor last entered (or was last synced to).
    phone: Option<String>,
    /// Entered without sending: the phone's answer to this request is its clipboard at entry.
    entry_request: Option<crate::session::ClipboardTicket>,
    /// Length of the last too-long PC text reported (so it is logged once, not per entry).
    too_long_logged: Option<usize>,
}

#[cfg(windows)]
impl ClipboardFollower {
    /// The cursor entered the phone. Returns a line for the event log, if any.
    pub fn on_enter(&mut self, session: &crate::session::GlideSession) -> Option<String> {
        self.entry_request = None;
        let pc = pc::read_text();
        match decide_to_phone(pc.as_deref(), self.phone.as_deref()) {
            ToPhone::Send(text) => match session.set_clipboard(&text, false) {
                Ok(_) => {
                    let n = text.chars().count();
                    self.phone = Some(text);
                    Some(format!("clipboard: sent {n} characters to the phone"))
                }
                Err(e) => Some(format!("clipboard: could not send to the phone ({e})")),
            },
            other => {
                let msg = match other {
                    ToPhone::TooLong(n) if self.too_long_logged != Some(n) => {
                        self.too_long_logged = Some(n);
                        Some(format!(
                            "clipboard: PC text is {n} bytes, over scrcpy's {CLIPBOARD_TEXT_MAX_LENGTH}-byte limit; not sent"
                        ))
                    }
                    _ => None,
                };
                // Not sending: learn what the phone holds now, so only a copy made during
                // this visit comes back. The answer arrives while the user is on the phone.
                self.entry_request = session.request_clipboard().ok();
                msg
            }
        }
    }

    /// The cursor came back to the PC. Waits up to `RETURN_TIMEOUT` for the phone. Returns a line
    /// for the event log, if any.
    pub fn on_return(&mut self, session: &crate::session::GlideSession) -> Option<String> {
        if let Some(t) = self.entry_request.take() {
            // No answer by now means the phone clipboard held no text at entry.
            self.phone = session.clipboard_reply(t, Duration::ZERO);
        }
        let phone = match session.get_clipboard(RETURN_TIMEOUT) {
            Ok(p) => p,
            Err(e) => return Some(format!("clipboard: could not read the phone clipboard ({e})")),
        };
        match decide_to_pc(phone.as_deref(), self.phone.as_deref(), pc::read_text) {
            ToPc::Nothing => None,
            ToPc::InSync => {
                self.phone = phone;
                None
            }
            ToPc::Write(text) => {
                if pc::write_text(&text) {
                    self.phone = phone;
                    Some(format!("clipboard: copied {} characters from the phone", text.chars().count()))
                } else {
                    Some("clipboard: the PC clipboard is busy; phone text not copied".into())
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_phone_sends_new_text_only() {
        assert_eq!(decide_to_phone(None, None), ToPhone::Nothing);
        assert_eq!(decide_to_phone(Some(""), None), ToPhone::Nothing);
        assert_eq!(decide_to_phone(Some("a"), None), ToPhone::Send("a".into()));
        assert_eq!(decide_to_phone(Some("a"), Some("b")), ToPhone::Send("a".into()));
        assert_eq!(decide_to_phone(Some("a"), Some("a")), ToPhone::Nothing);
    }

    #[test]
    fn to_phone_uses_lf_and_ignores_line_ending_differences() {
        assert_eq!(decide_to_phone(Some("x\r\ny"), None), ToPhone::Send("x\ny".into()));
        assert_eq!(decide_to_phone(Some("x\r\ny"), Some("x\ny")), ToPhone::Nothing);
    }

    #[test]
    fn to_phone_respects_scrcpy_limit() {
        let max = "a".repeat(CLIPBOARD_TEXT_MAX_LENGTH);
        assert_eq!(decide_to_phone(Some(&max), None), ToPhone::Send(max.clone()));
        let over = "a".repeat(CLIPBOARD_TEXT_MAX_LENGTH + 1);
        assert_eq!(decide_to_phone(Some(&over), None), ToPhone::TooLong(CLIPBOARD_TEXT_MAX_LENGTH + 1));
        // Measured in UTF-8 bytes, not characters.
        let wide = "é".repeat(CLIPBOARD_TEXT_MAX_LENGTH / 2 + 1);
        assert!(matches!(decide_to_phone(Some(&wide), None), ToPhone::TooLong(_)));
    }

    #[test]
    fn to_pc_writes_only_text_copied_during_the_visit() {
        let pc = |s: &'static str| move || Some(s.to_string());
        let unread = || -> Option<String> { panic!("PC clipboard should not be read") };
        assert_eq!(decide_to_pc(None, None, unread), ToPc::Nothing);
        assert_eq!(decide_to_pc(Some(""), None, unread), ToPc::Nothing);
        // Unchanged on the phone (echo of what we sent, or a stale clipboard): leave the PC alone.
        assert_eq!(decide_to_pc(Some("a"), Some("a"), unread), ToPc::Nothing);
        assert_eq!(decide_to_pc(Some("a\nb"), Some("a\r\nb"), unread), ToPc::Nothing);
        // New on the phone.
        assert_eq!(decide_to_pc(Some("new"), Some("old"), pc("pc")), ToPc::Write("new".into()));
        assert_eq!(decide_to_pc(Some("new"), None, || None), ToPc::Write("new".into()));
        assert_eq!(decide_to_pc(Some("new"), Some("old"), pc("new")), ToPc::InSync);
        assert_eq!(decide_to_pc(Some("a\nb"), None, pc("a\r\nb")), ToPc::InSync);
        assert_eq!(decide_to_pc(Some("a\nb"), None, pc("x")), ToPc::Write("a\r\nb".into()));
    }

    #[test]
    fn round_trip_has_no_echo() {
        // PC "a" goes to the phone; coming back unchanged writes nothing; then the next entry
        // sends nothing either.
        let ToPhone::Send(sent) = decide_to_phone(Some("a\r\nb"), None) else { panic!() };
        assert_eq!(decide_to_pc(Some(&sent), Some(&sent), || None), ToPc::Nothing);
        assert_eq!(decide_to_phone(Some("a\r\nb"), Some(&sent)), ToPhone::Nothing);
        // Phone copy "c" comes to the PC; the next entry doesn't send it back.
        assert_eq!(decide_to_pc(Some("c"), Some(&sent), || Some("a\r\nb".into())), ToPc::Write("c".into()));
        assert_eq!(decide_to_phone(Some("c"), Some("c")), ToPhone::Nothing);
    }

    #[test]
    fn line_ending_forms() {
        assert_eq!(pc_form("a\nb\r\nc"), "a\r\nb\r\nc");
        assert_eq!(phone_form("a\r\nb\nc"), "a\nb\nc");
        assert!(same_text("a\r\nb", "a\nb"));
        assert!(!same_text("a b", "a\nb"));
    }

    #[test]
    fn pulls_on_user_emergency_and_watchdog_releases() {
        use ReleaseReason::*;
        for r in [UserRequested, Emergency, WorkerStalled] {
            assert!(pull_on_release(Some(r)), "{r:?}");
        }
        for r in [Shutdown, SessionDied, DeviceGone] {
            assert!(!pull_on_release(Some(r)), "{r:?}");
        }
        assert!(pull_on_release(None));
    }
}
