//! Overlay-cursor spike: connect to the companion's cursor service, sweep our own cursor
//! across the phone (exact positions, no Android acceleration), with matching hover events.
//! No clicks are sent. Pass a path as the 2nd argument to save a screenshot mid-sweep.
mod common;
use glide_core::overlay::OverlayClient;
use glide_core::protocol::{inject_touch, ACTION_HOVER_MOVE, POINTER_ID_MOUSE};
use glide_core::session::GlideSession;
use std::process::Command;
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let serial = args.next().expect("usage: glide_overlay_spike <serial> [screenshot.png]");
    let shot = args.next();
    let adb = common::adb();
    println!("companion installed: {}", OverlayClient::is_installed(&adb, &serial));
    let t = Instant::now();
    let ov = OverlayClient::start(&adb, &serial).expect("overlay");
    println!("connected in {} ms; screen={:?} overlay_allowed={:?}", t.elapsed().as_millis(), ov.screen(), ov.overlay_allowed());
    let session = GlideSession::start(&adb, &serial, &common::jar()).expect("session");
    let s = ov.screen().unwrap();
    let (w, h) = (s.width as i32, s.height as i32);

    ov.style(26, 0xffffffff).unwrap();
    ov.show().unwrap();
    // Diagonal sweep corner to corner at ~120 Hz, 2 s.
    let n = 240;
    for i in 0..=n {
        let f = i as f32 / n as f32;
        let (x, y) = ((f * (w - 1) as f32) as i32, (f * (h - 1) as f32) as i32);
        ov.move_to(x, y).unwrap();
        let _ = session.send_msg(&inject_touch(ACTION_HOVER_MOVE, POINTER_ID_MOUSE, x, y, w as u16, h as u16, 0.0, 0, 0));
        std::thread::sleep(Duration::from_micros(8333));
        if i == n / 2 {
            if let Some(p) = &shot {
                let out = Command::new(&adb).args(["-s", &serial, "exec-out", "screencap", "-p"]).output().unwrap();
                std::fs::write(p, out.stdout).unwrap();
                println!("screenshot at cursor ({x},{y}) -> {p}");
            }
        }
    }
    println!("alive: overlay={} session={}", ov.is_alive(), session.is_alive());
    std::thread::sleep(Duration::from_millis(800));
    // Orange, bigger: shows customisation.
    ov.style(36, 0xffff7a00).unwrap();
    ov.move_to(w / 2, h / 2).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    println!("done");
}
