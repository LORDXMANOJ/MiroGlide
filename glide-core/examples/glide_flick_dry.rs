//! DRY-RUN: enter the phone, flick fast (Android accelerates it), then push back slowly.
//! Measures how many PC counts it takes to return compared with the ideal.
mod common;
use glide_core::calibrate::pointer_position;
use glide_core::engine::GlideEngine;
use glide_core::hooks::{set_cursor_pos, virtual_screen};
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

fn mouse_rel(dx: i32, dy: i32) {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_MOUSE;
    i.Anonymous.mi = MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}

fn main() {
    let serial = std::env::args().nth(1).expect("usage: glide_flick_dry <serial>");
    let (adb, jar) = (common::adb(), common::jar());
    let eng = GlideEngine::start(&adb, &serial, &jar, true, Default::default()).expect("start");
    println!("{:?}", eng.drain_events());
    let r = virtual_screen();
    set_cursor_pos(r.right - 1, (r.top + r.bottom) / 2);
    std::thread::sleep(Duration::from_millis(100));
    for _ in 0..40 {
        mouse_rel(15, 0);
        std::thread::sleep(Duration::from_millis(25));
        if eng.control.is_captured() { break; }
    }
    std::thread::sleep(Duration::from_millis(1000));

    // Fast flicks to the right: 12 x 40 counts, 4 ms apart.
    for _ in 0..12 {
        mouse_rel(40, 0);
        std::thread::sleep(Duration::from_millis(4));
    }
    std::thread::sleep(Duration::from_millis(1200)); // give re-sync time
    let actual = pointer_position(&adb, &serial);
    println!("after flicks: sent 480 counts (~480 px at 1.0x), real pointer = {actual:?}");
    println!("events: {:?}", eng.drain_events());

    // Push back slowly, 5 counts per step, until released.
    let mut steps = 0;
    while eng.control.is_captured() && steps < 400 {
        mouse_rel(-5, 0);
        std::thread::sleep(Duration::from_millis(12));
        steps += 1;
    }
    std::thread::sleep(Duration::from_millis(300));
    let ideal = actual.map(|(x, _)| ((x + 40.0) / 5.0).round() as i32);
    println!("push-back: released={} after {steps} steps; ideal ~{ideal:?} steps", !eng.control.is_captured());
    println!("events: {:?}", eng.drain_events());
}
