//! LIVE Chrome test through the real product path (hooks -> engine -> phone):
//! enter at the right edge, click Chrome's search box, type a query with the PC keyboard,
//! press Enter, scroll the results with the wheel, push back to the PC.
//! Real input is swallowed meanwhile; hard 15 s cap + Ctrl+Alt+Esc.
mod common;
use glide_core::capture::ReleaseReason;
use glide_core::engine::{CursorMode, GlideEngine};
use glide_core::hooks::{set_cursor_pos, virtual_screen};
use std::process::Command;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

fn mouse(dx: i32, dy: i32, flags: u32, data: i32) {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_MOUSE;
    i.Anonymous.mi = MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}
fn rel(dx: i32, dy: i32) { mouse(dx, dy, MOUSEEVENTF_MOVE, 0); }
fn key(vk: u16, up: bool) {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}
fn tap(vk: u16) {
    key(vk, false);
    std::thread::sleep(Duration::from_millis(25));
    key(vk, true);
    std::thread::sleep(Duration::from_millis(45));
}
fn shot(adb: &std::path::Path, serial: &str, path: &str) {
    let out = Command::new(adb).args(["-s", serial, "exec-out", "screencap", "-p"]).output().unwrap();
    std::fs::write(path, out.stdout).unwrap();
}

fn main() {
    let mut args = std::env::args().skip(1);
    let serial = args.next().expect("usage: glide_chrome_live <serial> <shot-prefix>");
    let prefix = args.next().expect("screenshot path prefix");
    let (adb, jar) = (common::adb(), common::jar());
    let eng = GlideEngine::start(&adb, &serial, &jar, false, Default::default()).expect("start");
    assert_eq!(eng.cursor_mode, CursorMode::Overlay);
    eng.control.set_swallow_injected_for_tests(true);

    let t0 = Instant::now();
    let over = || t0.elapsed() > Duration::from_secs(15);
    let r = virtual_screen();
    set_cursor_pos(r.right - 1, (r.top + r.bottom) / 2);
    std::thread::sleep(Duration::from_millis(100));
    for _ in 0..40 {
        rel(15, 0);
        std::thread::sleep(Duration::from_millis(25));
        if eng.control.is_captured() { break; }
    }
    std::thread::sleep(Duration::from_millis(300));
    println!("[enter] {:?}", eng.drain_events());

    // To the search box: +125, -157 counts (x4 = +500, -628 phone px from (0,1400)).
    for _ in 0..25 { rel(5, 0); std::thread::sleep(Duration::from_millis(8)); }
    for _ in 0..31 { rel(0, -5); std::thread::sleep(Duration::from_millis(8)); }
    rel(0, -2);
    std::thread::sleep(Duration::from_millis(200));
    mouse(0, 0, MOUSEEVENTF_LEFTDOWN, 0);
    std::thread::sleep(Duration::from_millis(60));
    mouse(0, 0, MOUSEEVENTF_LEFTUP, 0);
    std::thread::sleep(Duration::from_millis(1500));
    shot(&adb, &serial, &format!("{prefix}_1_clicked.png"));

    // Type with the PC keyboard: "mirrorforge glide test" + Enter.
    for c in "mirrorforge glide test".chars() {
        if over() { break; }
        tap(if c == ' ' { 0x20 } else { c.to_ascii_uppercase() as u16 });
    }
    std::thread::sleep(Duration::from_millis(300));
    shot(&adb, &serial, &format!("{prefix}_2_typed.png"));
    tap(0x0D);
    std::thread::sleep(Duration::from_millis(3500));
    shot(&adb, &serial, &format!("{prefix}_3_results.png"));

    // Scroll down 6 wheel notches.
    for _ in 0..6 {
        mouse(0, 0, MOUSEEVENTF_WHEEL, -120);
        std::thread::sleep(Duration::from_millis(120));
    }
    std::thread::sleep(Duration::from_millis(800));
    shot(&adb, &serial, &format!("{prefix}_4_scrolled.png"));

    let mut n = 0;
    while eng.control.is_captured() && !over() && n < 300 {
        rel(-10, 0);
        std::thread::sleep(Duration::from_millis(8));
        n += 1;
    }
    if eng.control.is_captured() {
        eng.release(ReleaseReason::UserRequested);
        println!("HARD CAP hit: released by the test");
    }
    eng.control.set_swallow_injected_for_tests(false);
    std::thread::sleep(Duration::from_millis(200));
    println!("input blocked for ~{} ms; keys={} buttons/wheel={} raw={}", t0.elapsed().as_millis(),
        eng.stats.keys.load(Ordering::Relaxed), eng.stats.buttons.load(Ordering::Relaxed), eng.stats.raw_deltas.load(Ordering::Relaxed));
    println!("[return] {n} steps; events={:?}", eng.drain_events());
}
