//! App icons from the phone, kept in `icons/` in the settings folder so they show at once next
//! time. `index.json` remembers which version of each app an icon belongs to; the companion app
//! only sends the ones that are new or changed.

use crate::phone_link;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Payload: [`AppIcon`].
const ICON_EVENT: &str = "app-icon";

static DIR: OnceLock<PathBuf> = OnceLock::new();
static INDEX: Mutex<Option<HashMap<String, Known>>> = Mutex::new(None);

#[derive(Clone, Serialize, Deserialize)]
struct Known {
    /// When the app was last updated on the phone.
    stamp: i64,
    name: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppIcon {
    package_name: String,
    /// Data URL.
    icon: String,
}

pub fn init(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    let _ = DIR.set(dir);
}

fn path(dir: &Path, package: &str) -> PathBuf {
    dir.join(format!("{package}.png"))
}

fn data_url(png_base64: &str) -> String {
    format!("data:image/png;base64,{png_base64}")
}

fn index<R>(f: impl FnOnce(&mut HashMap<String, Known>) -> R) -> R {
    let mut guard = INDEX.lock().unwrap_or_else(|p| p.into_inner());
    f(guard.get_or_insert_with(|| {
        let text = DIR.get().and_then(|d| std::fs::read_to_string(d.join("index.json")).ok());
        text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }))
}

/// Asks the phone for every icon this PC doesn't have yet.
pub fn request() {
    let Some(dir) = DIR.get() else { return };
    let have = index(|i| i.iter().filter(|(p, _)| path(dir, p).is_file()).map(|(p, k)| (p.clone(), k.stamp)).collect::<HashMap<_, _>>());
    let _ = phone_link::send(json!({ "type": "icons", "have": have }));
}

pub fn on_icon(package: &str, name: &str, stamp: i64, png_base64: &str) {
    let Some(dir) = DIR.get() else { return };
    if !super::is_package_name(package) {
        return;
    }
    let Ok(png) = STANDARD.decode(png_base64) else { return };
    if !png.starts_with(b"\x89PNG") || std::fs::write(path(dir, package), png).is_err() {
        return;
    }
    index(|i| i.insert(package.to_string(), Known { stamp, name: name.to_string() }));
    phone_link::emit(ICON_EVENT, AppIcon { package_name: package.to_string(), icon: data_url(png_base64) });
}

pub fn on_done() {
    if let (Some(dir), Ok(json)) = (DIR.get(), index(|i| serde_json::to_string(i))) {
        let _ = std::fs::write(dir.join("index.json"), json);
    }
}

/// The app's name on the phone, or its package name while that isn't known.
pub fn name_of(package: &str) -> String {
    index(|i| i.get(package).map(|k| k.name.clone())).filter(|n| !n.is_empty()).unwrap_or_else(|| package.to_string())
}

/// Every icon on this PC: package name -> data URL.
pub fn all() -> HashMap<String, String> {
    DIR.get().map(|d| read_all(d)).unwrap_or_default()
}

fn read_all(dir: &Path) -> HashMap<String, String> {
    let Ok(files) = std::fs::read_dir(dir) else { return HashMap::new() };
    files
        .filter_map(|f| {
            let path = f.ok()?.path();
            let package = path.file_name()?.to_str()?.strip_suffix(".png")?.to_string();
            super::is_package_name(&package).then_some(())?;
            Some((package, data_url(&STANDARD.encode(std::fs::read(&path).ok()?))))
        })
        .collect()
}

/// For Windows toasts, which take pictures from files.
pub fn file_url(package: &str) -> Option<String> {
    let path = path(DIR.get()?, package);
    path.is_file().then(|| format!("file:///{}", path.to_string_lossy().replace('\\', "/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_app_icons_from_the_folder() {
        let dir = std::env::temp_dir().join(format!("mg-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["com.whatsapp.png", "miroglide.png", "index.json"] {
            std::fs::write(dir.join(name), b"abc").unwrap();
        }
        let all = read_all(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(all, HashMap::from([("com.whatsapp".to_string(), "data:image/png;base64,YWJj".to_string())]));
    }
}
