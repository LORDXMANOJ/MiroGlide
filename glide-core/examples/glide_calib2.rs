//! px-per-count vs. report spacing and step size, with the slam done the same way the engine does.
mod common;
use glide_core::session::GlideSession;
use std::{process::Command, time::{Duration, Instant}};

fn pos(serial: &str) -> Option<(f32, f32)> {
    let out = Command::new(common::adb()).args(["-s", serial, "shell", "dumpsys", "input"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let k = "hoveringPointers=[Pointer(id=0, MOUSE) at (";
    let rest = &s[s.find(k)? + k.len()..];
    let (x, y) = rest[..rest.find(')')?].split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Sleep that actually honours sub-15ms values on Windows (spin for the tail).
fn precise_sleep(d: Duration) {
    let end = Instant::now() + d;
    while Instant::now() < end { std::hint::spin_loop(); }
}

fn main() {
    let serial = std::env::args().nth(1).unwrap();
    let s = GlideSession::start(&common::adb(), &serial, &common::jar()).unwrap();
    std::thread::sleep(Duration::from_millis(800));
    println!("step spacing_ms  counts -> px   px/count");
    for (step, spacing) in [(5, 0u64), (5, 2), (5, 4), (5, 8), (5, 16), (2, 4), (2, 8), (1, 4)] {
        // engine-style slam
        s.mouse_move(-4000, -4000).unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let a = pos(&serial).unwrap_or((f32::NAN, f32::NAN));
        let n = 400 / step;
        for _ in 0..n {
            s.mouse_move_fine(0, step).unwrap();
            if spacing > 0 { precise_sleep(Duration::from_millis(spacing)); }
        }
        std::thread::sleep(Duration::from_millis(700));
        let b = pos(&serial).unwrap_or((f32::NAN, f32::NAN));
        let counts = (step * n) as f32;
        println!("{step:>4} {spacing:>10}  {counts:>6} -> {:>7.1}  {:.2}   (start y={:.0})", b.1 - a.1, (b.1 - a.1) / counts, a.1);
    }
}
