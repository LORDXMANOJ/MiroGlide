//! Gives apps their normal size on the phone back after their PC window closed.
//!
//! A resizable window has a smaller density than the phone. Some apps (seen with Instagram) keep
//! those sizes for as long as they run, so on the phone everything was half as big. Such an app is
//! ended, so it starts fresh the next time, but only while nobody uses it. First with `am kill`;
//! that leaves apps alone that still do some work in the background (Instagram does, for more than
//! a minute), so then with `am stop-app`. Neither is a "force stop": messages, alarms and jobs stay.
//!
//! The apps still to do are kept in a file, because the phone or MiroGlide may be gone first.

use super::sessions;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Waits before each try, in seconds: the user may have the app open on the phone right now.
const TRIES: [u64; 5] = [1, 5, 20, 60, 180];

static FILE: OnceLock<PathBuf> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());

pub fn init(config_dir: &Path) {
    let _ = FILE.set(config_dir.join("desktop-leftover.json"));
}

fn load() -> BTreeSet<String> {
    let text = FILE.get().and_then(|f| std::fs::read_to_string(f).ok());
    text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn change(f: impl FnOnce(&mut BTreeSet<String>)) {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut all = load();
    f(&mut all);
    if let (Some(file), Ok(json)) = (FILE.get(), serde_json::to_string(&all)) {
        let _ = std::fs::write(file, json);
    }
}

/// `package` opens with another size than on the phone.
pub fn add(package: &str) {
    change(|all| {
        all.insert(package.to_string());
    });
}

fn has_window(package: &str) -> bool {
    sessions().lock().unwrap().values().any(|e| e.info.package_name == package)
}

#[derive(Debug, PartialEq)]
enum Old {
    Gone,
    /// Still there, but only working in the background.
    Idle,
    InUse,
}

/// The output has three lines: the app's process numbers before and after, and its process states.
fn old_process(output: &str) -> Old {
    let mut lines = output.lines().map(|l| l.split_whitespace().collect::<BTreeSet<_>>());
    let (Some(before), Some(after)) = (lines.next(), lines.next()) else { return Old::InUse };
    // A new process has the right sizes: only the old ones count.
    if before.is_disjoint(&after) {
        return Old::Gone;
    }
    // Android's numbers: below 10 is on the screen, playing, in a call or a backup; 12 is on the
    // screen while the phone sleeps.
    let states = lines.next().unwrap_or_default();
    let idle = |s: &&str| s.parse::<u32>().is_ok_and(|n| n >= 10 && n != 12);
    if !states.is_empty() && states.iter().all(idle) { Old::Idle } else { Old::InUse }
}

async fn end(serial: &str, package: &str) -> bool {
    let script = |stop: &str| {
        format!(
            "echo $(pidof {package}); am {stop} {package} >/dev/null 2>&1; sleep 1; echo $(pidof {package}); \
             echo $(dumpsys activity processes {package} | grep -oE ' curProcState=[0-9]+' | cut -d= -f2)"
        )
    };
    let run = |stop: &'static str| {
        let script = script(stop);
        async move { crate::adb::shell(serial, &[&script]).await.map_or(Old::InUse, |out| old_process(&out)) }
    };
    let mut old = run("kill").await;
    if old == Old::Idle && !has_window(package) {
        old = run("stop-app").await;
    }
    let done = old == Old::Gone;
    if done {
        change(|all| {
            all.remove(package);
        });
    }
    done
}

/// Call after windows closed, or when a phone has connected.
pub fn clean_up(serial: &str) {
    if load().is_empty() {
        return;
    }
    let serial = serial.to_string();
    tauri::async_runtime::spawn(async move {
        for wait in TRIES {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            let mut left = false;
            for package in load().into_iter().filter(|p| !has_window(p)) {
                left |= !end(&serial, &package).await;
            }
            if !left {
                return;
            }
        }
    });
}

/// MiroGlide is about to quit: one try for all, now. Blocking, a few seconds at most.
pub fn clean_up_now(serial: &str) {
    let all = load();
    if all.is_empty() {
        return;
    }
    std::thread::sleep(Duration::from_millis(800)); // the windows are just closing
    tauri::async_runtime::block_on(async {
        let work = async {
            for package in &all {
                end(serial, package).await;
            }
        };
        let _ = tokio::time::timeout(Duration::from_secs(8), work).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_old_process_counts() {
        assert_eq!(old_process("123 456\n\n\n"), Old::Gone);
        assert_eq!(old_process("123\n789\n10\n"), Old::Gone); // started again by a message
        assert_eq!(old_process("\n\n\n"), Old::Gone); // did not run
    }

    #[test]
    fn an_app_in_use_is_left_alone() {
        assert_eq!(old_process("123\n123\n10\n"), Old::Idle);
        assert_eq!(old_process("123\n123\n15 19\n"), Old::Idle);
        assert_eq!(old_process("123\n123\n2\n"), Old::InUse); // on the screen
        assert_eq!(old_process("123\n123\n15 4\n"), Old::InUse); // plays music in a second process
        assert_eq!(old_process("123\n123\n12\n"), Old::InUse); // on the screen, phone sleeps
        assert_eq!(old_process("123\n123\n\n"), Old::InUse); // state unknown
        assert_eq!(old_process(""), Old::InUse); // the phone didn't answer
    }
}
