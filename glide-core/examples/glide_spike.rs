//! Phase 1 spike (no UI): launch a control-only scrcpy-server and wiggle the phone pointer.
//! Usage: cargo run --example glide_spike -- <serial> [path-to-scrcpy-server]
mod common;
use glide_core::session::GlideSession;
use std::path::PathBuf;
use std::time::Duration;

fn main() {
    let mut args = std::env::args().skip(1);
    let serial = args.next().expect("usage: glide_spike <serial> [server]");
    let jar = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(common::jar);

    println!("starting session on {serial} ...");
    let s = match GlideSession::start(&common::adb(), &serial, &jar) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("FAILED to start: {e}");
            std::process::exit(1);
        }
    };
    println!("connected; slam to top-left, then draw a square");
    std::thread::sleep(Duration::from_millis(800));
    s.mouse_move(-3000, -3000).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    s.mouse_move(400, 400).unwrap();
    for (dx, dy) in [(40, 0), (0, 40), (-40, 0), (0, -40)] {
        for _ in 0..6 {
            s.mouse_move(dx, dy).unwrap();
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    println!("alive after wiggle: {}", s.is_alive());
    std::thread::sleep(Duration::from_secs(2));
    println!("done; closing");
}
