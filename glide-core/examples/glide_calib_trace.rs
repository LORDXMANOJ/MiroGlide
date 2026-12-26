//! Trace each calibration step to see where it fails.
mod common;
use glide_core::calibrate::{calibrate, device_id, pointer_position};
use glide_core::session::GlideSession;
use std::time::Duration;

fn main() {
    let serial = std::env::args().nth(1).unwrap();
    let (adb, jar) = (common::adb(), common::jar());
    println!("device id: {:?}", device_id(&adb, &serial));
    let s = GlideSession::start(&adb, &serial, &jar).unwrap();
    println!("right after start   : {:?}", pointer_position(&adb, &serial));
    s.mouse_move(-4000, -4000).unwrap();
    for ms in [0u64, 100, 300, 700] {
        std::thread::sleep(Duration::from_millis(ms));
        println!("after slam +{ms:>3}ms : {:?}", pointer_position(&adb, &serial));
    }
    s.mouse_move_paced(100, 100).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    println!("after +100,+100     : {:?}", pointer_position(&adb, &serial));
    println!("full calibrate()    : {:?}", calibrate(&s, &adb, &serial));
    println!("full calibrate() #2 : {:?}", calibrate(&s, &adb, &serial));
}
