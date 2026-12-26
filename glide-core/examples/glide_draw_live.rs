//! LIVE end-to-end click test through the real product path:
//! SendInput -> Windows hooks (swallowed) -> engine worker -> exact-position injection.
//! Enters at the right edge, draws a square with the left button held, clicks a dot, then
//! pushes back. Real input is swallowed for a few seconds; hard 8 s cap + Ctrl+Alt+Esc.
mod common;
use glide_core::capture::ReleaseReason;
use glide_core::engine::{CursorMode, GlideEngine};
use glide_core::hooks::{set_cursor_pos, virtual_screen};
use std::process::Command;
use std::sync::atomic::Ordering;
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
    let serial = args.next().expect("usage: glide_draw_live <serial> [screenshot.png]");
    let shot = args.next();
    let (adb, jar) = (common::adb(), common::jar());
    let eng = GlideEngine::start(&adb, &serial, &jar, false, Default::default()).expect("start");
    assert_eq!(eng.cursor_mode, CursorMode::Overlay);
    eng.control.set_swallow_injected_for_tests(true);
    println!("{:?}", eng.drain_events());

    // Hard cap: whatever happens, give input back after 8 s.
    let t0 = Instant::now();
    let over = || t0.elapsed() > Duration::from_secs(8);
    let step = |dx: i32, dy: i32, n: i32, ms: u64| {
        for _ in 0..n {
            if over() { return; }
            rel(dx, dy);
            std::thread::sleep(Duration::from_millis(ms));
        }
    };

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

    step(10, 0, 15, 10);                 // move onto the canvas (150 counts)
    mouse(0, 0, MOUSEEVENTF_LEFTDOWN);   // draw a square with the button held
    std::thread::sleep(Duration::from_millis(60));
    step(5, 0, 12, 12);
    step(0, 5, 12, 12);
    step(-5, 0, 12, 12);
    step(0, -5, 12, 12);
    mouse(0, 0, MOUSEEVENTF_LEFTUP);
    std::thread::sleep(Duration::from_millis(150));
    step(0, 5, 25, 10);                  // move below the square, single click = dot
    mouse(0, 0, MOUSEEVENTF_LEFTDOWN);
    std::thread::sleep(Duration::from_millis(50));
    mouse(0, 0, MOUSEEVENTF_LEFTUP);
    std::thread::sleep(Duration::from_millis(400));

    if let Some(p) = &shot {
        let out = Command::new(&adb).args(["-s", &serial, "exec-out", "screencap", "-p"]).output().unwrap();
        std::fs::write(p, out.stdout).unwrap();
    }
    let mut n = 0;
    while eng.control.is_captured() && !over() && n < 200 {
        rel(-10, 0);
        std::thread::sleep(Duration::from_millis(10));
        n += 1;
    }
    if eng.control.is_captured() {
        eng.release(ReleaseReason::UserRequested);
        println!("HARD CAP hit: released by the test");
    }
    eng.control.set_swallow_injected_for_tests(false);
    std::thread::sleep(Duration::from_millis(200));
    println!("input blocked for ~{} ms", t0.elapsed().as_millis());
    println!("buttons seen by worker: {}, raw deltas: {}", eng.stats.buttons.load(Ordering::Relaxed), eng.stats.raw_deltas.load(Ordering::Relaxed));
    println!("[return] pushed back {n} steps; events={:?}", eng.drain_events());
}
