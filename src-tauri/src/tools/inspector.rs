//! Inspector: running processes and package details (read-only).

use serde::Serialize;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub pid: u32,
    pub user: String,
    pub memory_kb: u64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PackageDetails {
    pub package_name: String,
    pub version_name: Option<String>,
    pub version_code: Option<String>,
    pub target_sdk: Option<String>,
    pub min_sdk: Option<String>,
    pub installer: Option<String>,
    pub first_install: Option<String>,
    pub last_update: Option<String>,
    pub code_path: Option<String>,
    pub is_system: bool,
    pub uid: Option<String>,
    pub granted_permissions: Vec<String>,
}

pub fn parse_ps(out: &str) -> Vec<ProcessInfo> {
    let mut list: Vec<ProcessInfo> = out
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let user = parts.next()?.to_string();
            let pid = parts.next()?.parse().ok()?;
            let memory_kb = parts.next()?.parse().ok()?;
            let name = parts.collect::<Vec<_>>().join(" ");
            (!name.is_empty()).then_some(ProcessInfo {
                pid,
                user,
                memory_kb,
                name,
            })
        })
        .collect();
    list.sort_by(|a, b| b.memory_kb.cmp(&a.memory_kb));
    list
}

pub async fn processes(serial: &str) -> Result<Vec<ProcessInfo>, String> {
    super::check_serial(serial)?;
    let out = crate::adb::adb_with_timeout(
        &["-s", serial, "shell", "ps", "-A", "-o", "USER,PID,RSS,NAME"],
        Duration::from_secs(10),
    )
    .await?;
    let list = parse_ps(&out);
    if list.is_empty() {
        return Err("The phone did not return a process list.".into());
    }
    Ok(list)
}

pub fn valid_package(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'))
}

pub async fn packages(serial: &str, include_system: bool) -> Result<Vec<String>, String> {
    super::check_serial(serial)?;
    let mut args = vec!["-s", serial, "shell", "pm", "list", "packages"];
    if !include_system {
        args.push("-3");
    }
    let out = crate::adb::adb_with_timeout(&args, Duration::from_secs(15)).await?;
    let mut list: Vec<String> = out
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .map(|s| s.to_string())
        .collect();
    list.sort();
    Ok(list)
}

/// Parses `dumpsys package <name>`. The first occurrence of a field wins (an updated
/// system app lists the update first, then the factory copy).
pub fn parse_package(package: &str, out: &str) -> PackageDetails {
    fn set(slot: &mut Option<String>, v: &str) {
        if slot.is_none() && !v.is_empty() {
            *slot = Some(v.to_string());
        }
    }
    let mut d = PackageDetails {
        package_name: package.to_string(),
        ..Default::default()
    };
    let mut in_perms = false;
    for raw in out.lines() {
        let t = raw.trim();
        if t.starts_with("runtime permissions:") || t.starts_with("install permissions:") {
            in_perms = true;
            continue;
        }
        if in_perms {
            if let Some((perm, rest)) = t.split_once(':') {
                if perm.contains('.') && rest.contains("granted=") {
                    if rest.contains("granted=true")
                        && !d.granted_permissions.iter().any(|p| p == perm)
                    {
                        d.granted_permissions.push(perm.to_string());
                    }
                    continue;
                }
            }
            in_perms = false;
        }
        if let Some(v) = t.strip_prefix("firstInstallTime=") {
            set(&mut d.first_install, v);
            continue;
        }
        if let Some(v) = t.strip_prefix("lastUpdateTime=") {
            set(&mut d.last_update, v);
            continue;
        }
        for token in t.split_whitespace() {
            if let Some((k, v)) = token.split_once('=') {
                match k {
                    "versionName" => set(&mut d.version_name, v),
                    "versionCode" => set(&mut d.version_code, v),
                    "targetSdk" => set(&mut d.target_sdk, v),
                    "minSdk" => set(&mut d.min_sdk, v),
                    "userId" => set(&mut d.uid, v),
                    "codePath" => set(&mut d.code_path, v),
                    "installerPackageName" => set(&mut d.installer, v),
                    _ => {}
                }
            }
        }
    }
    d.is_system = d
        .code_path
        .as_deref()
        .map(|p| {
            ["/system", "/vendor", "/product", "/apex", "/system_ext"]
                .iter()
                .any(|s| p.starts_with(s))
        })
        .unwrap_or(false);
    d.granted_permissions.sort();
    d
}

pub async fn package_details(serial: &str, package: &str) -> Result<PackageDetails, String> {
    super::check_serial(serial)?;
    if !valid_package(package) {
        return Err("That is not a valid app name.".into());
    }
    let out = crate::adb::adb_with_timeout(
        &["-s", serial, "shell", "dumpsys", "package", package],
        Duration::from_secs(15),
    )
    .await?;
    if !out.contains("Package [") {
        return Err("That app is not installed on the phone.".into());
    }
    Ok(parse_package(package, &out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_parse() {
        let out = "USER PID RSS NAME\nroot 1 7780 init\nu0_a1 200 99000 com.app\nbad line\n";
        let l = parse_ps(out);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].name, "com.app");
    }

    #[test]
    fn package_parse() {
        let out = "Packages:\n  Package [com.x] (abc):\n    userId=10123\n    codePath=/data/app/x\n    versionCode=5 minSdk=29 targetSdk=36\n    versionName=1.2\n    firstInstallTime=2026-01-01 10:00:00\n    runtime permissions:\n      android.permission.CAMERA: granted=true, flags=[]\n      android.permission.CALL_PHONE: granted=false\n    disabledComponents:\n    codePath=/product/app/x\n    versionName=0.9\n";
        let d = parse_package("com.x", out);
        assert_eq!(d.version_name.as_deref(), Some("1.2"));
        assert_eq!(d.target_sdk.as_deref(), Some("36"));
        assert_eq!(d.uid.as_deref(), Some("10123"));
        assert_eq!(d.first_install.as_deref(), Some("2026-01-01 10:00:00"));
        assert!(!d.is_system);
        assert_eq!(
            d.granted_permissions,
            vec!["android.permission.CAMERA".to_string()]
        );
        assert!(valid_package("com.x_y.z"));
        assert!(!valid_package("com.x;ls"));
    }
}
