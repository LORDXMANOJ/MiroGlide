//! Binary locations for the examples. Set GLIDE_BIN to a folder holding adb.exe and
//! scrcpy-server (v4.1); defaults to MirrorForge's bundled bin folder next to this crate.
#![allow(dead_code)]
use std::path::PathBuf;

pub fn bin_dir() -> PathBuf {
    std::env::var("GLIDE_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("../MirrorForge/bin"))
}

pub fn adb() -> PathBuf {
    bin_dir().join("adb.exe")
}

pub fn jar() -> PathBuf {
    bin_dir().join("scrcpy-server")
}
