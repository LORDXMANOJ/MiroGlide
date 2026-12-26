//! scrcpy v4.1 control protocol, big-endian: encoders (client -> device), verified against
//! `app/src/control_msg.h` and `ControlMessageReader.java` at tag v4.1, and the device -> client
//! message parser (`DeviceMessageParser`).

pub const MSG_INJECT_TOUCH: u8 = 2;
pub const MSG_INJECT_SCROLL: u8 = 3;
pub const MSG_GET_CLIPBOARD: u8 = 8;
pub const MSG_SET_CLIPBOARD: u8 = 9;
pub const MSG_UHID_CREATE: u8 = 12;
pub const MSG_UHID_INPUT: u8 = 13;
pub const MSG_UHID_DESTROY: u8 = 14;

/// scrcpy's pointer id for mouse events (`SC_POINTER_ID_MOUSE`).
pub const POINTER_ID_MOUSE: u64 = u64::MAX;
/// Android MotionEvent actions used for mouse injection.
pub const ACTION_DOWN: u8 = 0;
pub const ACTION_UP: u8 = 1;
pub const ACTION_MOVE: u8 = 2;
pub const ACTION_HOVER_MOVE: u8 = 7;
/// Android MotionEvent button bits.
pub const BUTTON_PRIMARY: u32 = 1;
pub const BUTTON_SECONDARY: u32 = 2;
pub const BUTTON_TERTIARY: u32 = 4;
pub const BUTTON_BACK: u32 = 8;
pub const BUTTON_FORWARD: u32 = 16;

fn u16fp(f: f32) -> u16 {
    let u = (f.clamp(0.0, 1.0) * 65536.0) as u32;
    if u >= 0xffff { 0xffff } else { u as u16 }
}

fn i16fp(f: f32) -> i16 {
    let i = (f.clamp(-1.0, 1.0) * 32768.0) as i32;
    if i >= 0x7fff { 0x7fff } else { i as i16 }
}

fn position(v: &mut Vec<u8>, x: i32, y: i32, w: u16, h: u16) {
    v.extend_from_slice(&x.to_be_bytes());
    v.extend_from_slice(&y.to_be_bytes());
    v.extend_from_slice(&w.to_be_bytes());
    v.extend_from_slice(&h.to_be_bytes());
}

/// `[2][action u8][pointer_id u64][x i32][y i32][w u16][h u16][pressure u16][action_button u32][buttons u32]`
/// (32 bytes). In control-only mode the server injects at the raw (x, y) display coordinates.
#[allow(clippy::too_many_arguments)]
pub fn inject_touch(action: u8, pointer_id: u64, x: i32, y: i32, w: u16, h: u16, pressure: f32, action_button: u32, buttons: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity(32);
    v.push(MSG_INJECT_TOUCH);
    v.push(action);
    v.extend_from_slice(&pointer_id.to_be_bytes());
    position(&mut v, x, y, w, h);
    v.extend_from_slice(&u16fp(pressure).to_be_bytes());
    v.extend_from_slice(&action_button.to_be_bytes());
    v.extend_from_slice(&buttons.to_be_bytes());
    v
}

/// One finger on the screen of a control-only session: `action` is `ACTION_DOWN`, `ACTION_MOVE` or
/// `ACTION_UP`, `x`/`y` are pixels of that display as it is turned now. Every finger that is down
/// needs its own `finger` number; scrcpy handles at most 10 of them at once.
pub fn inject_finger(action: u8, finger: u8, x: i32, y: i32, w: u16, h: u16) -> Vec<u8> {
    let pressure = if action == ACTION_UP { 0.0 } else { 1.0 };
    inject_touch(action, finger as u64, x, y, w, h, pressure, 0, 0)
}

/// `[3][x i32][y i32][w u16][h u16][hscroll i16][vscroll i16][buttons u32]` (21 bytes).
/// Scroll amounts are in the range -16..16 (scrcpy normalises by 16).
pub fn inject_scroll(x: i32, y: i32, w: u16, h: u16, hscroll: f32, vscroll: f32, buttons: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity(21);
    v.push(MSG_INJECT_SCROLL);
    position(&mut v, x, y, w, h);
    v.extend_from_slice(&(i16fp(hscroll / 16.0) as u16).to_be_bytes());
    v.extend_from_slice(&(i16fp(vscroll / 16.0) as u16).to_be_bytes());
    v.extend_from_slice(&buttons.to_be_bytes());
    v
}

/// `[12][id u16][vendor u16][product u16][name_len u8][name][desc_size u16][desc]`
pub fn uhid_create(id: u16, vendor: u16, product: u16, name: &str, desc: &[u8]) -> Vec<u8> {
    let name = &name.as_bytes()[..name.len().min(127)];
    let mut v = Vec::with_capacity(10 + name.len() + desc.len());
    v.push(MSG_UHID_CREATE);
    v.extend_from_slice(&id.to_be_bytes());
    v.extend_from_slice(&vendor.to_be_bytes());
    v.extend_from_slice(&product.to_be_bytes());
    v.push(name.len() as u8);
    v.extend_from_slice(name);
    v.extend_from_slice(&(desc.len() as u16).to_be_bytes());
    v.extend_from_slice(desc);
    v
}

/// `[13][id u16][size u16][data]`
pub fn uhid_input(id: u16, data: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(5 + data.len());
    v.push(MSG_UHID_INPUT);
    v.extend_from_slice(&id.to_be_bytes());
    v.extend_from_slice(&(data.len() as u16).to_be_bytes());
    v.extend_from_slice(data);
    v
}

/// `[14][id u16]`
pub fn uhid_destroy(id: u16) -> Vec<u8> {
    let mut v = vec![MSG_UHID_DESTROY];
    v.extend_from_slice(&id.to_be_bytes());
    v
}

/// `[9][sequence u64][paste u8][len u32][utf8]`
pub fn set_clipboard(sequence: u64, paste: bool, text: &str) -> Vec<u8> {
    let b = text.as_bytes();
    let mut v = Vec::with_capacity(14 + b.len());
    v.push(MSG_SET_CLIPBOARD);
    v.extend_from_slice(&sequence.to_be_bytes());
    v.push(paste as u8);
    v.extend_from_slice(&(b.len() as u32).to_be_bytes());
    v.extend_from_slice(b);
    v
}

/// `[8][copy_key u8]` (0 none, 1 copy, 2 cut)
pub fn get_clipboard(copy_key: u8) -> Vec<u8> {
    vec![MSG_GET_CLIPBOARD, copy_key]
}

/// `SC_CONTROL_MSG_CLIPBOARD_TEXT_MAX_LENGTH`: the longest SET_CLIPBOARD text, in UTF-8 bytes
/// (256 KiB message minus type 1 + sequence 8 + paste 1 + length 4 = 262130).
pub const CLIPBOARD_TEXT_MAX_LENGTH: usize = (1 << 18) - 14;

// ---- device -> client messages ----
// Verified against `app/src/device_msg.{h,c}` and the server's `control/DeviceMessage.java` +
// `control/DeviceMessageWriter.java` at tag v4.1. All integers big-endian.

pub const DEVICE_MSG_CLIPBOARD: u8 = 0;
pub const DEVICE_MSG_ACK_CLIPBOARD: u8 = 1;
pub const DEVICE_MSG_UHID_OUTPUT: u8 = 2;
/// `DEVICE_MSG_MAX_SIZE` (256 KiB).
pub const DEVICE_MSG_MAX_SIZE: usize = 1 << 18;
/// `DEVICE_MSG_TEXT_MAX_LENGTH`: the server truncates clipboard text to this many bytes.
pub const DEVICE_MSG_TEXT_MAX_LENGTH: usize = DEVICE_MSG_MAX_SIZE - 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceMessage {
    /// `[0][len u32][utf8]`
    Clipboard(String),
    /// `[1][sequence u64]`
    AckClipboard(u64),
    /// `[2][id u16][size u16][data]`
    UhidOutput { id: u16, data: Vec<u8> },
}

/// Parse one message at the start of `buf`: `Ok(None)` = incomplete, `Err` = the stream can't be
/// understood (unknown type or impossible length); nothing after that point can be trusted.
pub fn parse_device_msg(buf: &[u8]) -> Result<Option<(DeviceMessage, usize)>, String> {
    let Some(&ty) = buf.first() else { return Ok(None) };
    match ty {
        DEVICE_MSG_CLIPBOARD => {
            if buf.len() < 5 {
                return Ok(None);
            }
            let len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
            if len > DEVICE_MSG_TEXT_MAX_LENGTH {
                return Err(format!("clipboard message of {len} bytes exceeds the protocol limit"));
            }
            if buf.len() < 5 + len {
                return Ok(None);
            }
            let text = String::from_utf8_lossy(&buf[5..5 + len]).into_owned();
            Ok(Some((DeviceMessage::Clipboard(text), 5 + len)))
        }
        DEVICE_MSG_ACK_CLIPBOARD => {
            if buf.len() < 9 {
                return Ok(None);
            }
            let mut b = [0u8; 8];
            b.copy_from_slice(&buf[1..9]);
            Ok(Some((DeviceMessage::AckClipboard(u64::from_be_bytes(b)), 9)))
        }
        DEVICE_MSG_UHID_OUTPUT => {
            if buf.len() < 5 {
                return Ok(None);
            }
            let id = u16::from_be_bytes([buf[1], buf[2]]);
            let size = u16::from_be_bytes([buf[3], buf[4]]) as usize;
            if buf.len() < 5 + size {
                return Ok(None);
            }
            Ok(Some((DeviceMessage::UhidOutput { id, data: buf[5..5 + size].to_vec() }, 5 + size)))
        }
        t => Err(format!("unknown device message type {t}")),
    }
}

/// Incremental device -> client stream parser: handles messages split across reads and several
/// messages per read. After a protocol error it stops parsing (and drops all further bytes)
/// rather than misread the rest of the stream.
#[derive(Debug, Default)]
pub struct DeviceMessageParser {
    buf: Vec<u8>,
    error: Option<String>,
}

impl DeviceMessageParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed bytes from the socket; returns every message completed by them.
    pub fn push(&mut self, data: &[u8]) -> Vec<DeviceMessage> {
        let mut out = Vec::new();
        if self.error.is_some() {
            return out;
        }
        self.buf.extend_from_slice(data);
        let mut pos = 0;
        loop {
            match parse_device_msg(&self.buf[pos..]) {
                Ok(Some((msg, used))) => {
                    out.push(msg);
                    pos += used;
                }
                Ok(None) => break,
                Err(e) => {
                    self.error = Some(e);
                    self.buf = Vec::new();
                    return out;
                }
            }
        }
        self.buf.drain(..pos);
        out
    }

    /// Why parsing stopped, if it did.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uhid_create_layout() {
        let m = uhid_create(2, 0x1234, 0x5678, "ab", &[1, 2, 3]);
        assert_eq!(
            m,
            vec![12, 0, 2, 0x12, 0x34, 0x56, 0x78, 2, b'a', b'b', 0, 3, 1, 2, 3]
        );
    }

    #[test]
    fn uhid_input_layout() {
        assert_eq!(uhid_input(1, &[9, 8]), vec![13, 0, 1, 0, 2, 9, 8]);
    }

    #[test]
    fn inject_touch_layout() {
        let m = inject_touch(ACTION_DOWN, POINTER_ID_MOUSE, 100, 200, 2800, 1272, 1.0, 1, 1);
        assert_eq!(m.len(), 32);
        assert_eq!(&m[..2], &[2, 0]);
        assert_eq!(&m[2..10], &[0xff; 8]);
        assert_eq!(&m[10..14], &100i32.to_be_bytes());
        assert_eq!(&m[14..18], &200i32.to_be_bytes());
        assert_eq!(&m[18..22], &[0x0a, 0xf0, 0x04, 0xf8]); // 2800, 1272
        assert_eq!(&m[22..24], &[0xff, 0xff]); // pressure 1.0
        assert_eq!(&m[24..32], &[0, 0, 0, 1, 0, 0, 0, 1]);
    }

    #[test]
    fn a_finger_has_no_buttons_and_no_pressure_when_it_lifts() {
        let down = inject_finger(ACTION_DOWN, 3, 10, 20, 100, 200);
        assert_eq!(&down[..10], &[2, 0, 0, 0, 0, 0, 0, 0, 0, 3]);
        assert_eq!(&down[22..], &[0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0]);
        let up = inject_finger(ACTION_UP, 3, 10, 20, 100, 200);
        assert_eq!(up[1], ACTION_UP);
        assert_eq!(&up[22..], &[0; 10]);
    }

    #[test]
    fn inject_scroll_layout() {
        let m = inject_scroll(1, 2, 3, 4, 0.0, 16.0, 0);
        assert_eq!(m.len(), 21);
        assert_eq!(m[0], 3);
        assert_eq!(&m[13..17], &[0, 0, 0x7f, 0xff]); // h=0, v=+1.0 max
    }

    #[test]
    fn uhid_destroy_layout() {
        assert_eq!(uhid_destroy(2), vec![14, 0, 2]);
    }

    #[test]
    fn set_clipboard_layout() {
        let m = set_clipboard(1, true, "hi");
        assert_eq!(m, vec![9, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 2, b'h', b'i']);
    }

    fn clip(text: &str) -> Vec<u8> {
        let mut v = vec![DEVICE_MSG_CLIPBOARD];
        v.extend_from_slice(&(text.len() as u32).to_be_bytes());
        v.extend_from_slice(text.as_bytes());
        v
    }

    fn ack(seq: u64) -> Vec<u8> {
        let mut v = vec![DEVICE_MSG_ACK_CLIPBOARD];
        v.extend_from_slice(&seq.to_be_bytes());
        v
    }

    fn uhid_out(id: u16, data: &[u8]) -> Vec<u8> {
        let mut v = vec![DEVICE_MSG_UHID_OUTPUT];
        v.extend_from_slice(&id.to_be_bytes());
        v.extend_from_slice(&(data.len() as u16).to_be_bytes());
        v.extend_from_slice(data);
        v
    }

    #[test]
    fn parses_whole_clipboard_message() {
        let mut p = DeviceMessageParser::new();
        assert_eq!(p.push(&clip("héllo")), vec![DeviceMessage::Clipboard("héllo".into())]);
        assert_eq!(p.push(&clip("")), vec![DeviceMessage::Clipboard(String::new())]);
        assert!(p.error().is_none());
    }

    #[test]
    fn parses_message_split_across_reads() {
        let bytes = clip("split across reads");
        let mut p = DeviceMessageParser::new();
        let mut got = Vec::new();
        for b in &bytes {
            got.extend(p.push(std::slice::from_ref(b)));
        }
        assert_eq!(got, vec![DeviceMessage::Clipboard("split across reads".into())]);
        assert!(p.push(&ack(7)[..3]).is_empty());
        assert_eq!(p.push(&ack(7)[3..]), vec![DeviceMessage::AckClipboard(7)]);
    }

    #[test]
    fn parses_several_messages_in_one_read() {
        let mut bytes = ack(1);
        bytes.extend(uhid_out(2, &[0xAA, 0xBB, 0xCC]));
        bytes.extend(clip("a"));
        bytes.extend(uhid_out(1, &[]));
        bytes.extend(clip("b"));
        bytes.extend(&clip("c")[..4]); // partial tail stays buffered
        let mut p = DeviceMessageParser::new();
        assert_eq!(
            p.push(&bytes),
            vec![
                DeviceMessage::AckClipboard(1),
                DeviceMessage::UhidOutput { id: 2, data: vec![0xAA, 0xBB, 0xCC] },
                DeviceMessage::Clipboard("a".into()),
                DeviceMessage::UhidOutput { id: 1, data: vec![] },
                DeviceMessage::Clipboard("b".into()),
            ]
        );
        assert_eq!(p.push(&clip("c")[4..]), vec![DeviceMessage::Clipboard("c".into())]);
    }

    #[test]
    fn unknown_type_stops_parsing() {
        let mut bytes = clip("ok");
        bytes.extend([9, 0, 0, 0, 1]);
        bytes.extend(clip("never"));
        let mut p = DeviceMessageParser::new();
        assert_eq!(p.push(&bytes), vec![DeviceMessage::Clipboard("ok".into())]);
        assert!(p.error().unwrap().contains("unknown device message type 9"));
        assert!(p.push(&clip("after")).is_empty());
    }

    #[test]
    fn oversized_clipboard_length_is_an_error() {
        let mut p = DeviceMessageParser::new();
        assert!(p.push(&[0, 0xFF, 0xFF, 0xFF, 0xFF]).is_empty());
        assert!(p.error().is_some());
    }

    #[test]
    fn clipboard_limits_match_scrcpy() {
        assert_eq!(CLIPBOARD_TEXT_MAX_LENGTH, 262_130);
        assert_eq!(DEVICE_MSG_TEXT_MAX_LENGTH, 262_139);
    }
}
