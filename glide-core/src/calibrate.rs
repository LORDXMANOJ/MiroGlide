//! Automatic per-phone pointer calibration (no user step).
//!
//! Android scales relative HID motion by the phone's pointer-speed setting, density and OEM
//! tuning, so "phone pixels per HID count" differs per phone. We measure it once: slam the
//! pointer to the top-left corner, send a known number of counts in small paced steps (the same
//! regime Glide uses), and read the real pointer position back from `dumpsys input`.
//! Callers cache the result per phone (keyed by `device_id`), so this runs once per phone.

use crate::session::GlideSession;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Used when a phone can't be measured (unknown dumpsys format, locked screen, ...).
pub const DEFAULT_PX_PER_COUNT: f32 = 3.0;
const PROBE_COUNTS: i32 = 100;

fn adb(adb: &Path, serial: &str, args: &[&str]) -> Option<String> {
    let mut c = Command::new(adb);
    c.args(["-s", serial]).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(crate::CREATE_NO_WINDOW);
    }
    let out = c.output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

/// Stable hardware id (same over USB and Wi-Fi, unlike the adb serial).
pub fn device_id(adb_path: &Path, serial: &str) -> Option<String> {
    let id = adb(adb_path, serial, &["shell", "getprop", "ro.serialno"])?;
    let id = id.trim();
    (!id.is_empty()).then(|| id.to_string())
}

/// Parse the mouse pointer position out of `dumpsys input` (Android 14+ format).
pub fn parse_pointer_position(dumpsys: &str) -> Option<(f32, f32)> {
    const KEY: &str = "Pointer(id=0, MOUSE) at (";
    let rest = &dumpsys[dumpsys.find(KEY)? + KEY.len()..];
    let (x, y) = rest[..rest.find(')')?].split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

pub fn pointer_position(adb_path: &Path, serial: &str) -> Option<(f32, f32)> {
    parse_pointer_position(&adb(adb_path, serial, &["shell", "dumpsys", "input"])?)
}

/// Measure phone px per HID count. `None` if the phone can't be read back reliably.
pub fn calibrate(session: &GlideSession, adb_path: &Path, serial: &str) -> Option<f32> {
    // The phone needs a moment to register the new virtual mouse; until then moves are lost.
    // Retry the corner slam until the pointer is really there.
    let mut corner = None;
    for _ in 0..6 {
        session.mouse_move(-4000, -4000).ok()?;
        std::thread::sleep(Duration::from_millis(300));
        if let Some((x, y)) = pointer_position(adb_path, serial) {
            if x <= 5.0 && y <= 5.0 {
                corner = Some((x, y));
                break;
            }
        }
    }
    let (x0, y0) = corner?;
    // Measure each axis on its own: diagonal steps are faster and trigger acceleration.
    session.mouse_move_paced(PROBE_COUNTS, 0).ok()?;
    std::thread::sleep(Duration::from_millis(300));
    let (x1, y1) = pointer_position(adb_path, serial)?;
    session.mouse_move_paced(0, PROBE_COUNTS).ok()?;
    std::thread::sleep(Duration::from_millis(300));
    let (_, y2) = pointer_position(adb_path, serial)?;
    let _ = y0;
    judge(x1 - x0, y2 - y1)
}

/// Turn measured travel (for PROBE_COUNTS on each axis) into px/count, rejecting nonsense.
fn judge(dx: f32, dy: f32) -> Option<f32> {
    let (px, py) = (dx / PROBE_COUNTS as f32, dy / PROBE_COUNTS as f32);
    let avg = (px + py) / 2.0;
    let sane = (0.3..=15.0).contains(&px) && (0.3..=15.0).contains(&py);
    let consistent = (px - py).abs() / avg < 0.25;
    (sane && consistent).then_some(avg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_android_16_dumpsys() {
        let s = "DeviceId(16):[touchingPointers=[], downTimeInTarget=<not set>, hoveringPointers=[Pointer(id=0, MOUSE) at (413.527, 1941.53)], pilferingPointerIds=<none>]";
        assert_eq!(parse_pointer_position(s), Some((413.527, 1941.53)));
    }

    #[test]
    fn missing_pointer_is_none() {
        assert_eq!(parse_pointer_position("no mouse here"), None);
    }

    #[test]
    fn judge_accepts_consistent_and_rejects_bad() {
        assert!((judge(357.0, 357.0).unwrap() - 3.57).abs() < 0.001);
        assert_eq!(judge(0.0, 0.0), None, "pointer didn't move");
        assert_eq!(judge(357.0, 100.0), None, "axes disagree (clamped / accelerated)");
        assert_eq!(judge(5000.0, 5000.0), None, "absurd");
    }
}
