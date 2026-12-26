//! Calibration: how many phone px does one HID count move, for different step sizes?
mod common;
use glide_core::session::GlideSession;
use std::{process::Command, time::Duration};

fn pos(serial: &str) -> Option<(f32, f32)> {
    let out = Command::new(common::adb()).args(["-s", serial, "shell", "dumpsys", "input"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let k = "hoveringPointers=[Pointer(id=0, MOUSE) at (";
    let rest = &s[s.find(k)? + k.len()..];
    let (x, y) = rest[..rest.find(')')?].split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

fn main() {
    let serial = std::env::args().nth(1).unwrap();
    let s = GlideSession::start(&common::adb(), &serial, &common::jar()).unwrap();
    let wait = || std::thread::sleep(Duration::from_millis(700));
    std::thread::sleep(Duration::from_millis(800));
    // Slam with small steps so acceleration can't matter, then read.
    for _ in 0..400 { s.mouse_move(-10, -10).unwrap(); std::thread::sleep(Duration::from_millis(2)); }
    wait();
    println!("after slam to top-left : {:?}", pos(&serial));
    for (step, n) in [(1, 200), (5, 40), (20, 10), (60, 4), (127, 2)] {
        for _ in 0..400 { s.mouse_move(-10, 0).unwrap(); std::thread::sleep(Duration::from_millis(2)); }
        wait();
        let a = pos(&serial).unwrap_or((f32::NAN, 0.0));
        for _ in 0..n { s.mouse_move(step, 0).unwrap(); std::thread::sleep(Duration::from_millis(8)); }
        wait();
        let b = pos(&serial).unwrap_or((f32::NAN, 0.0));
        let counts = (step * n) as f32;
        println!("step {step:>3} x{n:<3} = {counts:>5} counts -> {:>7.1} px  ({:.2} px/count)", b.0 - a.0, (b.0 - a.0) / counts);
    }
    // Does y behave the same as x?
    for _ in 0..400 { s.mouse_move(0, -10).unwrap(); std::thread::sleep(Duration::from_millis(2)); }
    wait();
    let a = pos(&serial).unwrap();
    for _ in 0..40 { s.mouse_move(0, 5).unwrap(); std::thread::sleep(Duration::from_millis(8)); }
    wait();
    let b = pos(&serial).unwrap();
    println!("y: 200 counts (step 5) -> {:.1} px", b.1 - a.1);
}
