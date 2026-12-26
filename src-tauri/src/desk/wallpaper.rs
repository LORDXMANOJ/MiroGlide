//! The desktop's pictures, kept as files in MiroGlide's settings folder: one the user chose, and
//! the one copied from the phone.

use std::path::{Path, PathBuf};

const MAX_BYTES: usize = 24 * 1024 * 1024;

/// One of the two pictures.
#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Picture {
    Own,
    Phone,
}

fn file(config_dir: &Path, which: Picture) -> PathBuf {
    config_dir.join(if which == Picture::Own { "desk-wallpaper" } else { "desk-wallpaper-phone" })
}

fn is_picture(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xff, 0xd8, 0xff]) || bytes.starts_with(b"\x89PNG") || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
}

/// Empty when there is none.
pub fn load(config_dir: &Path, which: Picture) -> Vec<u8> {
    std::fs::read(file(config_dir, which)).unwrap_or_default()
}

pub fn save(config_dir: &Path, which: Picture, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_BYTES {
        return Err("That picture is too big.".into());
    }
    if !is_picture(bytes) {
        return Err("That file isn't a picture MiroGlide can show. Use a JPG, PNG or WebP.".into());
    }
    let _ = std::fs::create_dir_all(config_dir);
    let tmp = config_dir.join("desk-wallpaper.tmp");
    std::fs::write(&tmp, bytes)
        .and_then(|_| std::fs::rename(&tmp, file(config_dir, which)))
        .map_err(|e| format!("Couldn't save the picture: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures() {
        assert!(is_picture(b"\x89PNG\r\n"));
        assert!(is_picture(&[0xff, 0xd8, 0xff, 0xe0]));
        assert!(is_picture(b"RIFF\0\0\0\0WEBPVP8 "));
        assert!(!is_picture(b"RIFF"));
        assert!(!is_picture(b"<html>"));
        assert!(!is_picture(b""));
    }
}
