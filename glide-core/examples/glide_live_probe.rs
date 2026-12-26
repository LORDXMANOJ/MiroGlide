//! LIVE swallow probe (~1 s of blocked input, hard 3 s cap, Ctrl+Alt+Esc works).
//! Question: when the LL hook swallows a mouse move, does Raw Input still see it?
mod common;
use glide_core::capture::ReleaseReason;
use glide_core::engine::GlideEngine;
use glide_core::hooks::cursor_pos;
use std::sync::atomic::Ordering;
use std::{time::{Duration, Instant}};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

fn mouse_rel(dx: i32, dy: i32) {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_MOUSE;
    i.Anonymous.mi = MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}

fn key(vk: u16, up: bool) {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}

fn main() {
    let serial = std::env::args().nth(1).expect("usage: glide_live_probe <serial>");
    let eng = GlideEngine::start(&common::adb(), &serial, &common::jar(), false, Default::default()).expect("start");
    eng.control.set_swallow_injected_for_tests(true);
    std::thread::sleep(Duration::from_millis(500));

    let before = cursor_pos();
    let t0 = Instant::now();
    eng.capture(); // ---- input is now swallowed ----
    for _ in 0..20 {
        mouse_rel(5, 0);
        std::thread::sleep(Duration::from_millis(15));
        if t0.elapsed() > Duration::from_secs(3) { break; }
    }
    key(VK_F24, false); // harmless key, no HID mapping
    key(VK_F24, true);
    std::thread::sleep(Duration::from_millis(300));
    let during = cursor_pos();
    let raw = eng.stats.raw_deltas.load(Ordering::Relaxed);
    let keys = eng.stats.keys.load(Ordering::Relaxed);
    eng.release(ReleaseReason::UserRequested); // ---- input is back ----
    let held_ms = t0.elapsed().as_millis();
    eng.control.set_swallow_injected_for_tests(false);

    std::thread::sleep(Duration::from_millis(200));
    for _ in 0..5 { mouse_rel(5, 0); std::thread::sleep(Duration::from_millis(15)); }
    std::thread::sleep(Duration::from_millis(200));
    let after = cursor_pos();

    println!("input blocked for {held_ms} ms");
    println!("cursor before={before:?} during={during:?} after={after:?}");
    println!("PC cursor frozen while captured : {}", before == during);
    println!("raw deltas reaching the worker  : {raw} (sent 20)");
    println!("keys reaching the worker        : {keys} (sent 2)");
    println!("cursor moves again after release: {}", after != during);
    println!("events: {:?}", eng.drain_events());
}
