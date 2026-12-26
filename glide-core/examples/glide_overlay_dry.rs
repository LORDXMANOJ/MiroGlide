//! DRY-RUN of the full engine in overlay-cursor mode: enter at the right edge, move 100 PC
//! counts into the phone, screenshot, then push back 10 counts at a time until released.
//! With an exact cursor the release step is predictable: (100*gain + 40) / (10*gain) steps.
mod common;
use glide_core::engine::{CursorMode, GlideEngine};
use glide_core::hooks::{set_cursor_pos, system_dpi, virtual_screen};
use std::process::Command;
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

fn mouse_rel(dx: i32, dy: i32) {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_MOUSE;
    i.Anonymous.mi = MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}

fn main() {
    let mut args = std::env::args().skip(1);
    let serial = args.next().expect("usage: glide_overlay_dry <serial> [screenshot.png]");
    let shot = args.next();
    let (adb, jar) = (common::adb(), common::jar());
    let t = std::time::Instant::now();
    let eng = GlideEngine::start(&adb, &serial, &jar, true, Default::default()).expect("start");
    println!("started in {} ms, mode={:?}, events={:?}", t.elapsed().as_millis(), eng.cursor_mode, eng.drain_events());
    assert_eq!(eng.cursor_mode, CursorMode::Overlay, "companion cursor should be used");
    let screen = eng.overlay().and_then(|o| o.screen());
    let phone_dpi = screen.map(|s| s.dpi).unwrap_or(420) as f32;
    let gain: f32 = (phone_dpi / system_dpi() as f32).clamp(1.0, 4.0);
    println!("phone screen {screen:?}, PC dpi {}, gain {gain:.2} phone px per PC count", system_dpi());

    let r = virtual_screen();
    set_cursor_pos(r.right - 1, (r.top + r.bottom) / 2);
    std::thread::sleep(Duration::from_millis(100));
    for _ in 0..40 {
        mouse_rel(15, 0);
        std::thread::sleep(Duration::from_millis(25));
        if eng.control.is_captured() { break; }
    }
    std::thread::sleep(Duration::from_millis(300));
    println!("[enter] captured={} events={:?}", eng.control.is_captured(), eng.drain_events());

    for _ in 0..10 {
        mouse_rel(10, 0);
        std::thread::sleep(Duration::from_millis(15));
    }
    std::thread::sleep(Duration::from_millis(400));
    if let Some(p) = &shot {
        let out = Command::new(&adb).args(["-s", &serial, "exec-out", "screencap", "-p"]).output().unwrap();
        std::fs::write(p, out.stdout).unwrap();
        println!("screenshot -> {p} (cursor expected at x={:.0}, mid-height)", 100.0 * gain);
    }

    let mut steps = 0;
    while eng.control.is_captured() && steps < 100 {
        mouse_rel(-10, 0);
        std::thread::sleep(Duration::from_millis(20));
        steps += 1;
    }
    std::thread::sleep(Duration::from_millis(300));
    let expected = ((100.0 * gain + 40.0) / (10.0 * gain)).ceil() as i32;
    println!("[return] released={} after {steps} steps (expected {expected}) events={:?}", !eng.control.is_captured(), eng.drain_events());
}
