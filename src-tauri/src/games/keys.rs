//! Key names of the game maps (the browser's `KeyboardEvent.code`) as numbers the input hook can
//! compare: the key's place on the keyboard (scan code), so WASD stays WASD on every layout.

/// A key (scan code, `EXTENDED` added for the second key with the same one) or a mouse button.
pub type Code = u16;

const EXTENDED: u16 = 0xE000;
pub const MOUSE_LEFT: Code = 0xF000;
pub const MOUSE_MIDDLE: Code = 0xF001;
pub const MOUSE_RIGHT: Code = 0xF002;
pub const WHEEL_UP: Code = 0xF010;
pub const WHEEL_DOWN: Code = 0xF011;
/// Switches the mapping off and on; can't be used in a map.
pub const F8: Code = 0x42;
pub const TAB: Code = 0x0F;
pub const ESCAPE: Code = 0x01;
pub const F4: Code = 0x3E;
pub const ALT_LEFT: Code = 0x38;
pub const ALT_RIGHT: Code = EXTENDED | 0x38;

/// In the order of their scan codes, without gaps from `first`.
const ROWS: [(u16, &[&str]); 5] = [
    (
        0x01,
        &[
            "Escape", "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9", "Digit0",
            "Minus", "Equal", "Backspace", "Tab", "KeyQ", "KeyW", "KeyE", "KeyR", "KeyT", "KeyY", "KeyU", "KeyI", "KeyO",
            "KeyP", "BracketLeft", "BracketRight", "Enter", "ControlLeft", "KeyA", "KeyS", "KeyD", "KeyF", "KeyG", "KeyH",
            "KeyJ", "KeyK", "KeyL", "Semicolon", "Quote", "Backquote", "ShiftLeft", "Backslash", "KeyZ", "KeyX", "KeyC",
            "KeyV", "KeyB", "KeyN", "KeyM", "Comma", "Period", "Slash", "ShiftRight", "NumpadMultiply", "AltLeft", "Space",
            "CapsLock", "F1", "F2", "F3", "F4", "F5", "F6", "F7",
        ],
    ),
    (0x43, &["F9", "F10"]),
    (
        0x46,
        &[
            "ScrollLock", "Numpad7", "Numpad8", "Numpad9", "NumpadSubtract", "Numpad4", "Numpad5", "Numpad6", "NumpadAdd",
            "Numpad1", "Numpad2", "Numpad3", "Numpad0", "NumpadDecimal",
        ],
    ),
    (0x56, &["IntlBackslash", "F11", "F12"]),
    (0x64, &["F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23"]),
];

const OTHERS: [(&str, Code); 24] = [
    ("Mouse0", MOUSE_LEFT),
    ("Mouse1", MOUSE_MIDDLE),
    ("Mouse2", MOUSE_RIGHT),
    ("WheelUp", WHEEL_UP),
    ("WheelDown", WHEEL_DOWN),
    ("Pause", 0x45),
    ("NumLock", EXTENDED | 0x45),
    ("NumpadEnter", EXTENDED | 0x1C),
    ("ControlRight", EXTENDED | 0x1D),
    ("NumpadDivide", EXTENDED | 0x35),
    ("PrintScreen", EXTENDED | 0x37),
    ("AltRight", ALT_RIGHT),
    ("Home", EXTENDED | 0x47),
    ("ArrowUp", EXTENDED | 0x48),
    ("PageUp", EXTENDED | 0x49),
    ("ArrowLeft", EXTENDED | 0x4B),
    ("ArrowRight", EXTENDED | 0x4D),
    ("End", EXTENDED | 0x4F),
    ("ArrowDown", EXTENDED | 0x50),
    ("PageDown", EXTENDED | 0x51),
    ("Insert", EXTENDED | 0x52),
    ("Delete", EXTENDED | 0x53),
    ("ContextMenu", EXTENDED | 0x5D),
    ("NumpadEqual", 0x59),
];

/// `None` for keys that can't be used: unknown ones, F8 and the Windows keys.
pub fn code(name: &str) -> Option<Code> {
    let row = |(first, names): &(u16, &[&str])| names.iter().position(|n| *n == name).map(|i| first + i as u16);
    ROWS.iter().find_map(row).or_else(|| OTHERS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c))
}

/// The code of a key as Windows' keyboard hook reports it.
pub fn from_hook(scan: u32, extended: bool) -> Option<Code> {
    // Windows makes up extra Ctrl and Shift presses with larger numbers.
    let scan = u16::try_from(scan).ok().filter(|s| (1..0x100).contains(s))?;
    // The right Shift key is reported as extended, but isn't.
    Some(if extended && scan != 0x36 { EXTENDED | scan } else { scan })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn known_scan_codes() {
        for (name, scan, extended) in [
            ("KeyW", 0x11, false),
            ("KeyA", 0x1E, false),
            ("KeyS", 0x1F, false),
            ("KeyD", 0x20, false),
            ("Space", 0x39, false),
            ("ShiftLeft", 0x2A, false),
            ("ShiftRight", 0x36, true),
            ("ControlLeft", 0x1D, false),
            ("Tab", 0x0F, false),
            ("KeyM", 0x32, false),
            ("F1", 0x3B, false),
            ("F4", 0x3E, false),
            ("F7", 0x41, false),
            ("F9", 0x43, false),
            ("F12", 0x58, false),
            ("F23", 0x6E, false),
            ("Numpad8", 0x48, false),
            ("NumpadDecimal", 0x53, false),
            ("ArrowUp", 0x48, true),
            ("NumpadEnter", 0x1C, true),
        ] {
            assert_eq!(code(name), from_hook(scan, extended), "{name}");
        }
        assert_eq!(from_hook(0x21D, false), None);
    }

    #[test]
    fn every_name_has_its_own_code_and_reserved_keys_have_none() {
        let mut all: Vec<Code> = OTHERS.iter().map(|o| o.1).collect();
        for (first, names) in ROWS {
            all.extend((0..names.len() as u16).map(|i| first + i));
        }
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        assert!(!all.contains(&F8));
        assert_eq!(code("F8"), None);
        assert_eq!(code("MetaLeft"), None);
        assert_eq!(code(""), None);
    }
}
