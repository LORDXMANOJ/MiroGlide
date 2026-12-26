//! Copying files between the phone and the PC (`adb pull` / `adb push`), one background
//! thread per copy. Progress is measured by watching the size of the copy grow, because
//! adb only prints progress when it runs in a console.

use super::{exists, name_of, normalize_remote, sh_quote, unique_local, ROOT};
use crate::adb::{adb_path, discovery::MISSING_MESSAGE, shell};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub id: u64,
    /// "download" (phone to PC) or "upload" (PC to phone).
    pub direction: String,
    pub name: String,
    pub from: String,
    pub to: String,
    pub total_bytes: u64,
    pub done_bytes: u64,
    /// "running", "done", "failed" or "cancelled".
    pub state: String,
    pub error: Option<String>,
    pub started_ms: u64,
}

struct Entry {
    info: Transfer,
    cancel: Arc<AtomicBool>,
}

static TRANSFERS: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn update(id: u64, f: impl FnOnce(&mut Transfer)) {
    if let Ok(mut list) = TRANSFERS.lock() {
        if let Some(e) = list.iter_mut().find(|e| e.info.id == id) {
            f(&mut e.info);
        }
    }
}

pub fn list() -> Vec<Transfer> {
    TRANSFERS
        .lock()
        .map(|l| l.iter().rev().map(|e| e.info.clone()).collect())
        .unwrap_or_default()
}

pub fn cancel(id: u64) {
    if let Ok(list) = TRANSFERS.lock() {
        if let Some(e) = list.iter().find(|e| e.info.id == id) {
            e.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Removes finished, failed and cancelled copies from the list.
pub fn clear_finished() {
    if let Ok(mut list) = TRANSFERS.lock() {
        list.retain(|e| e.info.state == "running");
    }
}

/// A finished download's PC path, so the UI may only open files it copied.
pub fn downloaded_path(id: u64) -> Option<PathBuf> {
    TRANSFERS.lock().ok()?.iter().find_map(|e| {
        (e.info.id == id && e.info.direction == "download" && e.info.state == "done")
            .then(|| PathBuf::from(&e.info.to))
    })
}

fn register(direction: &str, name: String, from: String, to: String, total: u64) -> (Transfer, Arc<AtomicBool>) {
    let info = Transfer {
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        direction: direction.into(),
        name,
        from,
        to,
        total_bytes: total,
        done_bytes: 0,
        state: "running".into(),
        error: None,
        started_ms: now_ms(),
    };
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut list) = TRANSFERS.lock() {
        // Keep the list short: drop the oldest finished copies.
        while list.len() >= 60 {
            match list.iter().position(|e| e.info.state != "running") {
                Some(i) => {
                    list.remove(i);
                }
                None => break,
            }
        }
        list.push(Entry {
            info: info.clone(),
            cancel: cancel.clone(),
        });
    }
    (info, cancel)
}

/// Phone to PC. `size` is the file size from the listing (ignored for folders).
pub async fn start_download(
    serial: &str,
    remote: &str,
    is_dir: bool,
    size: u64,
    dest_dir: &Path,
) -> Result<Transfer, String> {
    let remote = normalize_remote(remote)?;
    if remote == ROOT {
        return Err("Pick a file or folder inside the storage to copy".into());
    }
    let adb = adb_path().ok_or_else(|| MISSING_MESSAGE.to_string())?;
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("Couldn't use the Downloads folder: {e}"))?;
    let name = name_of(&remote).to_string();
    let local = unique_local(dest_dir, &name);
    let total = if is_dir {
        shell(serial, &[&format!("du -sk {} 2>/dev/null", sh_quote(&remote))])
            .await
            .ok()
            .and_then(|o| o.split_whitespace().next().and_then(|k| k.parse::<u64>().ok()))
            .map(|kb| kb * 1024)
            .unwrap_or(0)
    } else {
        size
    };
    let (info, cancel) = register(
        "download",
        name,
        remote.clone(),
        local.to_string_lossy().to_string(),
        total,
    );
    let id = info.id;
    let serial = serial.to_string();
    std::thread::spawn(move || {
        let args = vec![
            "-s".to_string(),
            serial,
            "pull".into(),
            remote,
            local.to_string_lossy().to_string(),
        ];
        let local_for_size = local.clone();
        let result = run_copy(&adb, &args, &cancel, id, move || local_size(&local_for_size));
        if result.is_err() || cancel.load(Ordering::Relaxed) {
            // Don't leave half-copied files behind.
            if local.is_dir() {
                let _ = std::fs::remove_dir_all(&local);
            } else {
                let _ = std::fs::remove_file(&local);
            }
        }
        finish(id, result, &cancel);
    });
    Ok(info)
}

/// PC to phone: copies `local` into the phone folder `remote_dir`.
pub async fn start_upload(serial: &str, local: &str, remote_dir: &str) -> Result<Transfer, String> {
    let remote_dir = normalize_remote(remote_dir)?;
    let local = PathBuf::from(local);
    if !local.exists() {
        return Err("That file isn't on the PC any more".into());
    }
    let adb = adb_path().ok_or_else(|| MISSING_MESSAGE.to_string())?;
    let name = local
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "That can't be copied".to_string())?;
    let target = unique_remote(serial, &remote_dir, &name).await?;
    let total = tokio::task::spawn_blocking({
        let l = local.clone();
        move || local_size(&l)
    })
    .await
    .unwrap_or(0);
    let (info, cancel) = register(
        "upload",
        name_of(&target).to_string(),
        local.to_string_lossy().to_string(),
        target.clone(),
        total,
    );
    let id = info.id;
    let serial = serial.to_string();
    let is_dir = local.is_dir();
    std::thread::spawn(move || {
        let args = vec![
            "-s".to_string(),
            serial.clone(),
            "push".into(),
            local.to_string_lossy().to_string(),
            target.clone(),
        ];
        let adb2 = adb.clone();
        let (s2, t2) = (serial.clone(), target.clone());
        let mut last_poll = Instant::now() - Duration::from_secs(5);
        let mut last = 0u64;
        let result = run_copy(&adb, &args, &cancel, id, move || {
            // Asking the phone costs a round-trip; do it every ~1.5 s.
            if last_poll.elapsed() >= Duration::from_millis(1500) {
                last_poll = Instant::now();
                last = remote_size(&adb2, &s2, &t2, is_dir).unwrap_or(last);
            }
            last
        });
        if result.is_err() || cancel.load(Ordering::Relaxed) {
            // Remove the half-copied item we created (only that path).
            let _ = blocking_adb(
                &adb,
                &["-s", &serial, "shell", &format!("rm -rf {}", sh_quote(&target))],
                Duration::from_secs(10),
            );
        }
        finish(id, result, &cancel);
    });
    Ok(info)
}

async fn unique_remote(serial: &str, dir: &str, name: &str) -> Result<String, String> {
    let first = format!("{dir}/{name}");
    if !exists(serial, &first).await? {
        return Ok(first);
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1..100 {
        let p = format!("{dir}/{stem} ({n}){ext}");
        if !exists(serial, &p).await? {
            return Ok(p);
        }
    }
    Err("Too many copies with that name already".into())
}

fn finish(id: u64, result: Result<(), String>, cancel: &AtomicBool) {
    update(id, |t| {
        if cancel.load(Ordering::Relaxed) {
            t.state = "cancelled".into();
        } else {
            match result {
                Ok(()) => {
                    t.state = "done".into();
                    if t.total_bytes == 0 || t.done_bytes > t.total_bytes {
                        t.total_bytes = t.done_bytes.max(t.total_bytes);
                    }
                    t.done_bytes = t.total_bytes;
                }
                Err(e) => {
                    t.state = "failed".into();
                    t.error = Some(e);
                }
            }
        }
    });
}

/// Runs adb until it ends or the copy is cancelled, updating `done_bytes` from `progress`.
fn run_copy(
    adb: &Path,
    args: &[String],
    cancel: &AtomicBool,
    id: u64,
    mut progress: impl FnMut() -> u64,
) -> Result<(), String> {
    let mut cmd = Command::new(adb);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(super::CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't start the copy: {e}"))?;
    let mut stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = stderr.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let mut last_progress = Instant::now() - Duration::from_secs(5);
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cancelled".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let err = reader.join().unwrap_or_default();
                return if status.success() {
                    Ok(())
                } else {
                    Err(friendly_copy_error(&err))
                };
            }
            Ok(None) => {}
            Err(e) => return Err(format!("The copy stopped: {e}")),
        }
        if last_progress.elapsed() >= Duration::from_millis(500) {
            last_progress = Instant::now();
            let done = progress();
            update(id, |t| t.done_bytes = done.min(t.total_bytes.max(done)));
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn friendly_copy_error(stderr: &str) -> String {
    let lower = stderr.to_lowercase();
    if lower.contains("no devices") || lower.contains("not found") && lower.contains("device") {
        "The phone was disconnected. Connect it and try again.".into()
    } else if lower.contains("permission denied") || lower.contains("read-only") {
        "Your phone didn't allow that folder. Try another folder, like Download.".into()
    } else if lower.contains("no space") {
        "There isn't enough free space.".into()
    } else {
        let last = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
        if last.is_empty() {
            "The copy didn't finish. Try again.".into()
        } else {
            format!("The copy didn't finish ({})", last.trim_start_matches("adb: error: "))
        }
    }
}

/// Size of a PC file, or of everything inside a PC folder.
fn local_size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            match entry.file_type() {
                Ok(ft) if ft.is_dir() => stack.push(entry.path()),
                Ok(ft) if ft.is_file() => total += entry.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    total
}

fn remote_size(adb: &Path, serial: &str, path: &str, is_dir: bool) -> Option<u64> {
    let line = if is_dir {
        format!("du -sk {} 2>/dev/null", sh_quote(path))
    } else {
        format!("stat -c %s {} 2>/dev/null", sh_quote(path))
    };
    let out = blocking_adb(adb, &["-s", serial, "shell", &line], Duration::from_secs(4))?;
    let n: u64 = out.split_whitespace().next()?.parse().ok()?;
    Some(if is_dir { n * 1024 } else { n })
}

/// Blocking adb call with a time limit (for the copy threads).
fn blocking_adb(adb: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut cmd = Command::new(adb);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(super::CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return reader.join().ok(),
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}
