//! Real-phone clipboard check (session only: no hooks, the PC mouse/keyboard are untouched).
//! Sets the phone clipboard to a marker string, reads it back over the scrcpy control socket and
//! prints both. Note: this overwrites the phone's clipboard.
//!
//! usage: cargo run --example glide_clipboard_check -- <serial>
mod common;
use glide_core::session::GlideSession;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() {
    let serial = std::env::args().nth(1).expect("usage: glide_clipboard_check <serial>");
    let s = GlideSession::start(&common::adb(), &serial, &common::jar()).expect("start session");

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let marker = format!("MiroGlide clipboard check {stamp} ✓ héllo\nsecond line");
    let seq = s.set_clipboard(&marker, false).expect("SET_CLIPBOARD");
    let acked = s.wait_clipboard_ack(seq, Duration::from_secs(2));
    println!("sent:     {marker:?}");
    println!("ack:      {} (sequence {seq})", if acked { "received" } else { "NOT received" });

    let started = std::time::Instant::now();
    let got = s.get_clipboard(Duration::from_secs(2));
    println!("received: {got:?} after {:?}", started.elapsed());
    if let Some(e) = s.device_stream_error() {
        println!("device stream error: {e}");
    }
    let ok = acked && matches!(&got, Ok(Some(t)) if *t == marker);
    println!("{}", if ok { "PASS: phone clipboard round trip works" } else { "FAIL" });
    println!("session alive: {}", s.is_alive());
}
