//! Keyboard spike: types "Hello World 123" into the focused field via the HID keyboard.
mod common;
use glide_core::session::GlideSession;
use std::{time::Duration};

fn main() {
    let serial = std::env::args().nth(1).expect("usage: glide_keys <serial>");
    let s = GlideSession::start(&common::adb(), &serial, &common::jar()).expect("start");
    std::thread::sleep(Duration::from_millis(1500));
    let tap = |vk: u32, shift: bool| {
        if shift { s.key(0xA0, true).unwrap(); }
        s.key(vk, true).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        s.key(vk, false).unwrap();
        if shift { s.key(0xA0, false).unwrap(); }
        std::thread::sleep(Duration::from_millis(60));
    };
    for (i, ch) in "Hello World 123".chars().enumerate() {
        let _ = i;
        match ch {
            ' ' => tap(0x20, false),
            '0'..='9' => tap(ch as u32, false),
            c => tap(c.to_ascii_uppercase() as u32, c.is_ascii_uppercase()),
        }
    }
    println!("alive: {}", s.is_alive());
    std::thread::sleep(Duration::from_secs(2));
}
