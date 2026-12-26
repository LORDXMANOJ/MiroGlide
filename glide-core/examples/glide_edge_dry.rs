//! DRY-RUN end-to-end: push into the right edge, enter phone, move, push back, return.
//! Nothing is swallowed. Reads the phone's real pointer position from `dumpsys input`.
mod common;
use glide_core::engine::GlideEngine;
use glide_core::hooks::{set_cursor_pos, virtual_screen};
use std::{process::Command, time::Duration};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

fn mouse_rel(dx: i32, dy: i32) {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_MOUSE;
    i.Anonymous.mi = MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}

fn phone_pointer(serial: &str) -> Option<(f32, f32)> {
    let out = Command::new(common::adb()).args(["-s", serial, "shell", "dumpsys", "input"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let i = s.find("hoveringPointers=[Pointer(id=0, MOUSE) at (")?;
    let rest = &s[i + "hoveringPointers=[Pointer(id=0, MOUSE) at (".len()..];
    let end = rest.find(')')?;
    let (x, y) = rest[..end].split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

fn main() {
    let serial = std::env::args().nth(1).expect("usage: glide_edge_dry <serial>");
    let eng = GlideEngine::start(&common::adb(), &serial, &common::jar(), true, Default::default()).expect("start");
    let r = virtual_screen();
    println!("virtual screen: {r:?}");
    std::thread::sleep(Duration::from_millis(500));

    // Park the cursor on the right edge, middle height, then push outward past the dwell.
    let (mid_y, start_x) = ((r.top + r.bottom) / 2, r.right - 1);
    set_cursor_pos(start_x, mid_y);
    std::thread::sleep(Duration::from_millis(100));
    for _ in 0..40 {
        mouse_rel(15, 0);
        std::thread::sleep(Duration::from_millis(25));
        if eng.control.is_captured() { break; } // stop pushing once we're in
    }
    std::thread::sleep(Duration::from_millis(1200));
    let entered = eng.control.is_captured();
    println!("[entered] captured={entered}  events={:?}", eng.drain_events());
    let p0 = phone_pointer(&serial);
    println!("[phone pointer after entry] {p0:?}   (expected near x=0, y~1400)");

    // Move 400 counts right in steps of 10; compare real phone movement to counts sent.
    for _ in 0..40 {
        mouse_rel(10, 0);
        std::thread::sleep(Duration::from_millis(15));
    }
    std::thread::sleep(Duration::from_millis(1000));
    let p1 = phone_pointer(&serial);
    println!("[phone pointer after +400 counts] {p1:?}");
    if let (Some(a), Some(b)) = (p0, p1) {
        println!("[calibration] {:.2} phone px per count (speed=1.0)", (b.0 - a.0) / 400.0);
    }
    println!("[estimate] captured still={}", eng.control.is_captured());

    // Push back left until released.
    let mut steps = 0;
    while eng.control.is_captured() && steps < 400 {
        mouse_rel(-10, 0);
        std::thread::sleep(Duration::from_millis(10));
        steps += 1;
    }
    std::thread::sleep(Duration::from_millis(500));
    println!("[return] released={} after {} steps (x{} counts)  events={:?}", !eng.control.is_captured(), steps, 10, eng.drain_events());
    let ok = entered && !eng.control.is_captured();
    drop(eng);
    println!("{}", if ok { "EDGE ENTER + RETURN WORKED (dry-run)" } else { "EDGE TEST FAILED" });
    std::process::exit(if ok { 0 } else { 1 });
}
