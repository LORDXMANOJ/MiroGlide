//! The phone's photos and videos, read from Android's media library (MediaStore) with
//! `content query`. Thumbnails come from the phone's own thumbnail cache, so a grid of
//! hundreds of pictures only moves small JPEGs over the cable.

use super::{exec_out, looks_like_image};
use serde::Serialize;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneMedia {
    /// MediaStore id.
    pub id: u64,
    pub path: String,
    pub name: String,
    pub size: u64,
    /// Unix seconds.
    pub modified: i64,
    pub video: bool,
    /// "camera", "screenshots" or "other".
    pub album: String,
}

const QUERY: &str = "content query --uri content://media/external/file \
--projection _id:_size:date_modified:media_type:_data \
--where \"media_type IN (1,3) AND (_data LIKE '%/DCIM/%' OR _data LIKE '%/Pictures/%') AND _data NOT LIKE '%/.%' AND mime_type != 'image/svg+xml'\" \
--sort \"date_modified DESC\"";

pub async fn list(serial: &str) -> Result<Vec<PhoneMedia>, String> {
    let bytes = exec_out(serial, QUERY, Duration::from_secs(30)).await?;
    let out = String::from_utf8_lossy(&bytes);
    if out.trim_start().starts_with("Error") {
        return Err("Couldn't read your phone's photos. Unlock the phone and try again.".into());
    }
    Ok(out.lines().filter_map(parse_row).collect())
}

/// `Row: 0 _id=1, _size=2, date_modified=3, media_type=1, _data=/storage/…`
pub fn parse_row(line: &str) -> Option<PhoneMedia> {
    let line = line.trim_end_matches('\r');
    let rest = line.strip_prefix("Row: ")?;
    let rest = rest.split_once(' ')?.1;
    let mut it = rest.splitn(5, ", ");
    let id = it.next()?.strip_prefix("_id=")?.parse::<u64>().ok()?;
    let size = it.next()?.strip_prefix("_size=")?.parse::<u64>().unwrap_or(0);
    let modified = it.next()?.strip_prefix("date_modified=")?.parse::<i64>().unwrap_or(0);
    let video = it.next()?.strip_prefix("media_type=")? == "3";
    let path = it.next()?.strip_prefix("_data=")?.to_string();
    let name = path.rsplit('/').next().unwrap_or(&path).to_string();
    let lower = path.to_lowercase();
    let album = if lower.contains("/dcim/camera/") {
        "camera"
    } else if lower.contains("/screenshots/") || lower.contains("/screenrecord") {
        "screenshots"
    } else {
        "other"
    };
    Some(PhoneMedia {
        id,
        path,
        name,
        size,
        modified,
        video,
        album: album.into(),
    })
}

fn uri(id: u64, video: bool) -> String {
    format!(
        "content://media/external/{}/media/{id}",
        if video { "video" } else { "images" }
    )
}

/// A small preview picture. Cached on the PC so scrolling back is instant.
pub async fn thumbnail(serial: &str, id: u64, modified: i64, video: bool, cache_dir: &Path) -> Result<Vec<u8>, String> {
    let file = cache_dir.join(format!("{id}_{modified}.jpg"));
    if let Ok(bytes) = std::fs::read(&file) {
        if looks_like_image(&bytes) {
            return Ok(bytes);
        }
    }
    let bytes = exec_out(
        serial,
        &format!("content read --uri {}/thumbnail", uri(id, video)),
        Duration::from_secs(15),
    )
    .await?;
    if !looks_like_image(&bytes) {
        return Err("No preview for this one".into());
    }
    if std::fs::create_dir_all(cache_dir).is_ok() {
        let _ = std::fs::write(&file, &bytes);
    }
    Ok(bytes)
}

/// The full-size photo (photos only; videos are saved to the PC to watch).
pub async fn full_image(serial: &str, id: u64) -> Result<Vec<u8>, String> {
    let bytes = exec_out(
        serial,
        &format!("content read --uri {}", uri(id, false)),
        Duration::from_secs(40),
    )
    .await?;
    if bytes.is_empty() || bytes.starts_with(b"Error") {
        return Err("Couldn't open this photo".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rows() {
        let row = "Row: 0 _id=145998, _size=1472192, date_modified=1795194868, media_type=1, _data=/storage/emulated/0/Pictures/Screenshots/Shot, one.jpg";
        let m = parse_row(row).unwrap();
        assert_eq!(m.id, 145998);
        assert_eq!(m.size, 1472192);
        assert!(!m.video);
        assert_eq!(m.album, "screenshots");
        assert_eq!(m.name, "Shot, one.jpg");
        let v = parse_row("Row: 3 _id=7, _size=NULL, date_modified=5, media_type=3, _data=/storage/emulated/0/DCIM/Camera/VID.mp4").unwrap();
        assert!(v.video);
        assert_eq!(v.size, 0);
        assert_eq!(v.album, "camera");
        assert!(parse_row("No result found.").is_none());
    }
}
