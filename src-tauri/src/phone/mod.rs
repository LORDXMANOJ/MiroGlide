//! Live phone status for the info bar and the Home phone card: battery and storage.

use crate::adb::shell;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryStatus {
    /// 0-100.
    pub level: u8,
    /// True while the battery is actually filling up.
    pub charging: bool,
    /// True when a charger or USB power is attached (it may be full or paused).
    pub plugged: bool,
    /// Battery is full.
    pub full: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageStatus {
    pub used_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneStatus {
    pub serial: String,
    pub battery: Option<BatteryStatus>,
    pub storage: Option<StorageStatus>,
}

/// Reads battery (`dumpsys battery`) and storage (`df -k /data`) in parallel. Each part is
/// optional so one failing query never hides the other.
pub async fn read_status(serial: &str) -> PhoneStatus {
    let (battery, storage) = tokio::join!(
        shell(serial, &["dumpsys", "battery"]),
        shell(serial, &["df", "-k", "/data"]),
    );
    PhoneStatus {
        serial: serial.to_string(),
        battery: battery.ok().and_then(|o| parse_battery(&o)),
        storage: storage.ok().and_then(|o| parse_df(&o)),
    }
}

pub fn parse_battery(output: &str) -> Option<BatteryStatus> {
    let mut level: Option<u32> = None;
    let mut scale: u32 = 100;
    let mut status: u32 = 0;
    let mut plugged = false;
    for line in output.lines() {
        let Some((key, val)) = line.trim().split_once(':') else {
            continue;
        };
        let val = val.trim();
        match key.trim().to_lowercase().as_str() {
            "level" => level = val.parse().ok(),
            "scale" => scale = val.parse().unwrap_or(100),
            "status" => status = val.parse().unwrap_or(0),
            "ac powered" | "usb powered" | "wireless powered" | "dock powered" => {
                plugged |= val == "true"
            }
            _ => {}
        }
    }
    let level = level?;
    let pct = (level * 100 + scale / 2).checked_div(scale).unwrap_or(level);
    // Android BatteryManager status codes: 2 = charging, 5 = full.
    Some(BatteryStatus {
        level: pct.min(100) as u8,
        charging: status == 2,
        plugged,
        full: status == 5,
    })
}

/// Parses `df -k /data` (Filesystem 1K-blocks Used Available Use% Mounted-on).
pub fn parse_df(output: &str) -> Option<StorageStatus> {
    for line in output.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        if let (Ok(total), Ok(used)) = (parts[1].parse::<u64>(), parts[2].parse::<u64>()) {
            return Some(StorageStatus {
                used_bytes: used * 1024,
                total_bytes: total * 1024,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_charging_over_usb() {
        let s = "Current Battery Service state:
  AC powered: false
  USB powered: true
  status: 2
  level: 65
  scale: 100
";
        let b = parse_battery(s).unwrap();
        assert_eq!(b.level, 65);
        assert!(b.charging && b.plugged && !b.full);
    }

    #[test]
    fn battery_without_level_is_none() {
        assert!(parse_battery("status: 3").is_none());
    }

    #[test]
    fn df_parses_data_partition() {
        let s = "Filesystem 1K-blocks Used Available Use% Mounted on
/dev/block/dm-0 1000000 700000 300000 70% /data
";
        let d = parse_df(s).unwrap();
        assert_eq!(d.total_bytes, 1_000_000 * 1024);
        assert_eq!(d.used_bytes, 700_000 * 1024);
    }
}
