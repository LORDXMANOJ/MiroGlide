//! LIVE long-press test (Instagram "hold for 2x"): through hooks -> engine -> phone.
//! Enters at the right edge, moves to (1050, 700) on the phone, holds the left button for
//! 1.5 s while drifting like a real hand (up to 8 counts), screenshots mid-hold, releases,
//! pushes back. Hard 10 s cap + Ctrl+Alt+Esc.
mod common;
use glide_core::capture::ReleaseReason;
use glide_core::engine::{CursorMode, GlideEngine};
use glide_core::hooks::{set_cursor_pos, virtual_screen};
use std::process::Command;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

fn mouse(dx: i32, dy: i32, flags: u32) {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_MOUSE;
    i.Anonymous.mi = MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}
fn rel(dx: i32, dy: i32) { mouse(dx, dy, MOUSEEVENTF_MOVE); }

fn main() {
    let mut args = std::env::args().skip(1);
    let serial = args.next().expect("usage: glide_hold_live <serial> <screenshot.png>");
    let shot = args.next().expect("screenshot path");
    let (adb, jar) = (common::adb(), common::jar());
    let eng = GlideEngine::start(&adb, &serial, &jar, false, Default::default()).expect("start");
    assert_eq!(eng.cursor_mode, CursorMode::Overlay);
    eng.control.set_swallow_injected_for_tests(true);
    let t0 = Instant::now();
    let over = || t0.elapsed() > Duration::from_secs(10);

    let r = virtual_screen();
    set_cursor_pos(r.right - 1, (r.top + r.bottom) / 2);
    std::thread::sleep(Duration::from_millis(100));
    for _ in 0..40 {
        rel(15, 0);
        std::thread::sleep(Duration::from_millis(25));
        if eng.control.is_captured() { break; }
    }
    std::thread::sleep(Duration::from_millis(250));
    // From the entry point (0,1400) to the target given as args (default 1050,700), 4 px/count.
    let tx: i32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(1050);
    let ty: i32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(700);
    let (cx, cy) = (tx / 4, (ty - 1400) / 4);
    for _ in 0..(cx / 5) { rel(5, 0); std::thread::sleep(Duration::from_millis(6)); }
    rel(cx % 5, 0);
    for _ in 0..(cy.abs() / 5) { rel(0, 5 * cy.signum()); std::thread::sleep(Duration::from_millis(6)); }
    rel(0, cy % 5);
    std::thread::sleep(Duration::from_millis(300));

    mouse(0, 0, MOUSEEVENTF_LEFTDOWN);
    // Shaky hand: drift +1 count every 60 ms up to 8, with small back-and-forth.
    let held = Instant::now();
    let mut i = 0;
    let mut shot_taken = false;
    while held.elapsed() < Duration::from_millis(1500) && !over() {
        let d = if i % 3 == 2 { -1 } else { 1 };
        if i < 24 { rel(d, d); }
        std::thread::sleep(Duration::from_millis(60));
        i += 1;
        if !shot_taken && held.elapsed() > Duration::from_millis(900) {
            let out = Command::new(&adb).args(["-s", &serial, "exec-out", "screencap", "-p"]).output().unwrap();
            std::fs::write(&shot, out.stdout).unwrap();
            shot_taken = true;
        }
    }
    mouse(0, 0, MOUSEEVENTF_LEFTUP);
    std::thread::sleep(Duration::from_millis(300));

    let mut n = 0;
    while eng.control.is_captured() && !over() && n < 300 {
        rel(-10, 0);
        std::thread::sleep(Duration::from_millis(6));
        n += 1;
    }
    if eng.control.is_captured() {
        eng.release(ReleaseReason::UserRequested);
        println!("HARD CAP hit: released by the test");
    }
    eng.control.set_swallow_injected_for_tests(false);
    std::thread::sleep(Duration::from_millis(200));
    println!("input blocked ~{} ms; events={:?}", t0.elapsed().as_millis(), eng.drain_events());
}
