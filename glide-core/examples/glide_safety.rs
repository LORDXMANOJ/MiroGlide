//! Safety check in DRY-RUN (nothing is swallowed): emergency hotkey + dead-session release.
mod common;
use glide_core::capture::ReleaseReason;
use glide_core::engine::GlideEngine;
use std::{process::Command, time::Duration};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

fn key(vk: u16, up: bool) {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}

fn main() {
    let serial = std::env::args().nth(1).expect("usage: glide_safety <serial>");
    let mut ok = true;

    // ---- Scenario 1: emergency hotkey ----
    let eng = GlideEngine::start(&common::adb(), &serial, &common::jar(), true, Default::default()).expect("start");
    eng.capture();
    println!("[1] captured={} swallowing={}", eng.control.is_captured(), eng.control.should_swallow());
    key(VK_CONTROL, false); key(VK_MENU, false); key(VK_ESCAPE, false);
    key(VK_ESCAPE, true); key(VK_MENU, true); key(VK_CONTROL, true);
    std::thread::sleep(Duration::from_millis(600));
    let pass1 = !eng.control.is_captured() && eng.control.last_release() == Some(ReleaseReason::Emergency);
    println!("[1] emergency hotkey released: {}  events={:?}", pass1, eng.drain_events());
    ok &= pass1;

    // ---- Scenario 2: kill the server on the phone while captured ----
    eng.capture();
    let _ = Command::new(common::adb()).args(["-s", &serial, "shell", "pkill", "-f", "com.genymobile.scrcpy.Server"]).output();
    std::thread::sleep(Duration::from_millis(1500));
    let r = eng.control.last_release();
    let pass2 = !eng.control.is_captured() && matches!(r, Some(ReleaseReason::SessionDied) | Some(ReleaseReason::DeviceGone));
    println!("[2] dead session released: {}  reason={:?}  events={:?}", pass2, r, eng.drain_events());
    ok &= pass2;

    drop(eng);
    println!("{}", if ok { "ALL SAFETY CHECKS PASSED" } else { "SAFETY CHECK FAILED" });
    std::process::exit(if ok { 0 } else { 1 });
}
