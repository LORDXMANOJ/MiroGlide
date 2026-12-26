//! HID descriptors and report builders (from scrcpy `hid_mouse.c` / `hid_keyboard.c`, v4.1)
//! plus a Windows virtual-key -> HID usage table.

pub const HID_ID_KEYBOARD: u16 = 1;
pub const HID_ID_MOUSE: u16 = 2;

pub const MOUSE_DESC: &[u8] = &[
    0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x09, 0x01, 0xA1, 0x00, 0x05, 0x09, 0x19, 0x01, 0x29,
    0x05, 0x15, 0x00, 0x25, 0x01, 0x95, 0x05, 0x75, 0x01, 0x81, 0x02, 0x95, 0x01, 0x75, 0x03,
    0x81, 0x01, 0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x38, 0x15, 0x81, 0x25, 0x7F, 0x75,
    0x08, 0x95, 0x03, 0x81, 0x06, 0x05, 0x0C, 0x0A, 0x38, 0x02, 0x15, 0x81, 0x25, 0x7F, 0x75,
    0x08, 0x95, 0x01, 0x81, 0x06, 0xC0, 0xC0,
];

// SC_HID_KEYBOARD_KEYS = 0x66, SC_HID_KEYBOARD_MAX_KEYS = 6
pub const KEYBOARD_DESC: &[u8] = &[
    0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, // usage page generic desktop, keyboard, collection
    0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81,
    0x02, // modifiers
    0x75, 0x08, 0x95, 0x01, 0x81, 0x01, // reserved
    0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x75, 0x01, 0x95, 0x05, 0x91, 0x02, // LEDs out
    0x75, 0x03, 0x95, 0x01, 0x91, 0x01, // LED padding
    0x05, 0x07, 0x19, 0x00, 0x29, 0x65, 0x15, 0x00, 0x25, 0x65, 0x75, 0x08, 0x95, 0x06, 0x81,
    0x00, // keys
    0xC0,
];

pub const BTN_LEFT: u8 = 1;
pub const BTN_RIGHT: u8 = 2;
pub const BTN_MIDDLE: u8 = 4;
pub const BTN_BACK: u8 = 8;
pub const BTN_FORWARD: u8 = 16;

/// 5-byte mouse report: buttons, dx, dy, wheel, hpan.
pub fn mouse_report(buttons: u8, dx: i8, dy: i8, wheel: i8, hpan: i8) -> [u8; 5] {
    [buttons & 0x1F, dx as u8, dy as u8, wheel as u8, hpan as u8]
}

/// Split a large relative move into HID-sized (+-127) steps.
pub fn split_delta(dx: i32, dy: i32) -> Vec<(i8, i8)> {
    split_delta_max(dx, dy, 127)
}

/// Split into steps of at most `max` counts. Small steps keep Android's pointer acceleration
/// out of the way, so counts map linearly to pixels (measured ~3.6 px/count on the test phone).
pub fn split_delta_max(mut dx: i32, mut dy: i32, max: i32) -> Vec<(i8, i8)> {
    let max = max.clamp(1, 127);
    let mut out = Vec::new();
    while dx != 0 || dy != 0 {
        let sx = dx.clamp(-max, max);
        let sy = dy.clamp(-max, max);
        out.push((sx as i8, sy as i8));
        dx -= sx;
        dy -= sy;
    }
    out
}

/// Tracks pressed keys and builds the 8-byte keyboard report.
#[derive(Default, Debug, Clone)]
pub struct KeyboardState {
    modifiers: u8,
    keys: Vec<u8>,
}

impl KeyboardState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply a key transition. Returns false if the VK has no HID mapping.
    pub fn apply(&mut self, vk: u32, down: bool) -> bool {
        if let Some(bit) = vk_modifier_bit(vk) {
            if down {
                self.modifiers |= bit;
            } else {
                self.modifiers &= !bit;
            }
            return true;
        }
        let Some(usage) = vk_to_hid(vk) else {
            return false;
        };
        if down {
            if !self.keys.contains(&usage) && self.keys.len() < 6 {
                self.keys.push(usage);
            }
        } else {
            self.keys.retain(|k| *k != usage);
        }
        true
    }

    pub fn report(&self) -> [u8; 8] {
        let mut r = [0u8; 8];
        r[0] = self.modifiers;
        for (i, k) in self.keys.iter().take(6).enumerate() {
            r[2 + i] = *k;
        }
        r
    }

    pub fn release_all(&mut self) {
        self.modifiers = 0;
        self.keys.clear();
    }

    pub fn is_idle(&self) -> bool {
        self.modifiers == 0 && self.keys.is_empty()
    }
}

fn vk_modifier_bit(vk: u32) -> Option<u8> {
    Some(match vk {
        0xA2 | 0x11 => 1 << 0, // LCtrl / Ctrl
        0xA0 | 0x10 => 1 << 1, // LShift / Shift
        0xA4 | 0x12 => 1 << 2, // LAlt / Alt
        0x5B => 1 << 3,        // LWin
        0xA3 => 1 << 4,        // RCtrl
        0xA1 => 1 << 5,        // RShift
        0xA5 => 1 << 6,        // RAlt
        0x5C => 1 << 7,        // RWin
        _ => return None,
    })
}

/// Windows virtual-key code -> USB HID keyboard usage (page 0x07).
pub fn vk_to_hid(vk: u32) -> Option<u8> {
    Some(match vk {
        0x41..=0x5A => (vk - 0x41) as u8 + 0x04, // A-Z
        0x31..=0x39 => (vk - 0x31) as u8 + 0x1E, // 1-9
        0x30 => 0x27,                            // 0
        0x0D => 0x28,                            // Enter
        0x1B => 0x29,                            // Esc
        0x08 => 0x2A,                            // Backspace
        0x09 => 0x2B,                            // Tab
        0x20 => 0x2C,                            // Space
        0xBD => 0x2D,                            // -
        0xBB => 0x2E,                            // =
        0xDB => 0x2F,                            // [
        0xDD => 0x30,                            // ]
        0xDC => 0x31,                            // backslash
        0xBA => 0x33,                            // ;
        0xDE => 0x34,                            // '
        0xC0 => 0x35,                            // `
        0xBC => 0x36,                            // ,
        0xBE => 0x37,                            // .
        0xBF => 0x38,                            // /
        0x14 => 0x39,                            // CapsLock
        0x70..=0x7B => (vk - 0x70) as u8 + 0x3A, // F1-F12
        0x2C => 0x46,                            // PrintScreen
        0x91 => 0x47,                            // ScrollLock
        0x13 => 0x48,                            // Pause
        0x2D => 0x49,                            // Insert
        0x24 => 0x4A,                            // Home
        0x21 => 0x4B,                            // PageUp
        0x2E => 0x4C,                            // Delete
        0x23 => 0x4D,                            // End
        0x22 => 0x4E,                            // PageDown
        0x27 => 0x4F,                            // Right
        0x25 => 0x50,                            // Left
        0x28 => 0x51,                            // Down
        0x26 => 0x52,                            // Up
        0x90 => 0x53,                            // NumLock
        0x6F => 0x54,                            // Num /
        0x6A => 0x55,                            // Num *
        0x6D => 0x56,                            // Num -
        0x6B => 0x57,                            // Num +
        0x60 => 0x62,                            // Num 0
        0x61..=0x69 => (vk - 0x61) as u8 + 0x59, // Num 1-9
        0x6E => 0x63,                            // Num .
        0x5D => 0x65,                            // Menu
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_report_bytes() {
        assert_eq!(mouse_report(1, -5, 7, 0, 0), [1, 0xFB, 7, 0, 0]);
    }

    #[test]
    fn split_delta_sums_and_bounds() {
        let parts = split_delta(300, -260);
        let (sx, sy) = parts.iter().fold((0i32, 0i32), |a, p| (a.0 + p.0 as i32, a.1 + p.1 as i32));
        assert_eq!((sx, sy), (300, -260));
        assert!(parts.iter().all(|p| p.0 >= -127 && p.1 >= -127));
        assert!(split_delta(0, 0).is_empty());
    }

    #[test]
    fn split_delta_max_bounds() {
        let parts = split_delta_max(23, -12, 5);
        assert!(parts.iter().all(|p| p.0.abs() <= 5 && p.1.abs() <= 5));
        let sum = parts.iter().fold((0, 0), |a, p| (a.0 + p.0 as i32, a.1 + p.1 as i32));
        assert_eq!(sum, (23, -12));
    }

    #[test]
    fn keyboard_shift_a() {
        let mut k = KeyboardState::new();
        k.apply(0xA0, true);
        k.apply(0x41, true);
        assert_eq!(k.report(), [2, 0, 0x04, 0, 0, 0, 0, 0]);
        k.apply(0x41, false);
        k.apply(0xA0, false);
        assert!(k.is_idle());
    }

    #[test]
    fn keyboard_six_key_limit_and_release_all() {
        let mut k = KeyboardState::new();
        for vk in 0x41..0x49 {
            k.apply(vk, true);
        }
        assert_eq!(k.report()[2..].iter().filter(|b| **b != 0).count(), 6);
        k.release_all();
        assert_eq!(k.report(), [0; 8]);
    }

    #[test]
    fn vk_table_spot_checks() {
        assert_eq!(vk_to_hid(0x5A), Some(0x1D));
        assert_eq!(vk_to_hid(0x30), Some(0x27));
        assert_eq!(vk_to_hid(0x7B), Some(0x45));
        assert_eq!(vk_to_hid(0x26), Some(0x52));
        assert_eq!(vk_to_hid(0xFF), None);
    }

    #[test]
    fn descriptor_sizes_match_scrcpy() {
        assert_eq!(MOUSE_DESC.len(), 67); // byte-compared with hid_mouse.c v4.1
        assert_eq!(KEYBOARD_DESC.len(), 63);
    }
}
