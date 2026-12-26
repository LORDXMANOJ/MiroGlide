//! Lists phones: one entry per physical phone, even when it is attached by USB and Wi-Fi
//! at the same time. Ported from the first prototype.

use super::{adb, shell};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const FALLBACK_NAME: &str = "Android phone";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionKind {
    Usb,
    Wifi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceState {
    /// Ready to use.
    Online,
    /// Plugged in, waiting for the user to tap "Allow" on the phone.
    Unauthorized,
    /// Seen by adb but not answering.
    Offline,
    /// Any other adb state (recovery, connecting, ...).
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// adb serial to use for commands (best transport: online USB, then online Wi-Fi).
    pub serial: String,
    /// Friendly name, e.g. "Pixel 8" (falls back to the model code).
    pub name: String,
    /// Model code from adb, e.g. "Pixel_8".
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub connection: ConnectionKind,
    pub state: DeviceState,
    /// Hardware serial (`ro.serialno`), shared by all transports of one phone.
    pub hardware_serial: Option<String>,
    /// Every adb serial attached to this phone, `serial` first.
    pub transports: Vec<String>,
    /// Each connection of this phone with its own kind and state (same order as `transports`).
    pub links: Vec<Link>,
}

/// One connection (adb transport) of a phone: its USB cable or a Wi-Fi address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub serial: String,
    pub connection: ConnectionKind,
    pub state: DeviceState,
}

/// Properties read once per transport and cached (getprop is slow-ish).
#[derive(Debug, Clone, Default)]
struct Props {
    hardware_serial: Option<String>,
    market_name: Option<String>,
    manufacturer: Option<String>,
}

fn props_cache() -> &'static Mutex<HashMap<String, Props>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Props>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `adb devices -l`, enriched with friendly names and merged per phone.
pub async fn list_devices() -> Result<Vec<Device>, String> {
    let out = adb(&["devices", "-l"]).await?;
    let mut raw = parse_devices_output(&out);
    // Offline Wi-Fi connections can't be asked for their serial; automatic Wi-Fi knows
    // which phone each remembered address belongs to.
    let remembered = crate::wireless::remembered_addresses();
    for (d, transport_id) in raw.iter_mut() {
        if d.state != DeviceState::Online {
            if d.connection == ConnectionKind::Usb {
                d.hardware_serial = Some(d.serial.clone());
            } else {
                d.hardware_serial = remembered.get(&d.serial).cloned();
            }
            continue;
        }
        let key = format!("{}|{}", d.serial, transport_id.as_deref().unwrap_or(""));
        let cached = props_cache().lock().ok().and_then(|c| c.get(&key).cloned());
        let props = match cached {
            Some(p) => p,
            None => {
                let p = read_props(&d.serial).await;
                if let Ok(mut c) = props_cache().lock() {
                    if c.len() > 128 {
                        c.clear();
                    }
                    c.insert(key, p.clone());
                }
                p
            }
        };
        d.hardware_serial = props
            .hardware_serial
            .or_else(|| (d.connection == ConnectionKind::Usb).then(|| d.serial.clone()));
        if let Some(name) = props.market_name {
            d.name = name;
        }
        if props.manufacturer.is_some() {
            d.manufacturer = props.manufacturer;
        }
    }
    Ok(merge_transports(raw.into_iter().map(|(d, _)| d).collect()))
}

async fn read_props(serial: &str) -> Props {
    // One shell call; each value is prefixed so empty values can't shift the lines.
    // Phone makers store the friendly name ("Pixel 8") under different properties.
    let script = "echo \"serial=$(getprop ro.serialno)\"; \
        echo \"name=$(getprop ro.product.marketname)\"; \
        echo \"name=$(getprop ro.vendor.oplus.market.name)\"; \
        echo \"name=$(getprop ro.oppo.market.name)\"; \
        echo \"name=$(getprop ro.product.vendor.marketname)\"; \
        echo \"name=$(getprop ro.config.marketing_name)\"; \
        echo \"maker=$(getprop ro.product.manufacturer)\"";
    match shell(serial, &[script]).await {
        Ok(out) => parse_props(&out),
        Err(_) => Props::default(),
    }
}

/// Parses the `key=value` lines printed by `read_props`. The first non-empty name wins.
fn parse_props(out: &str) -> Props {
    let mut p = Props::default();
    for line in out.lines() {
        let Some((key, val)) = line.trim().split_once('=') else {
            continue;
        };
        let val = val.trim();
        if val.is_empty() {
            continue;
        }
        match key {
            "serial" => p.hardware_serial = Some(val.to_string()),
            "name" if p.market_name.is_none() => p.market_name = Some(val.to_string()),
            "maker" => p.manufacturer = Some(pretty_maker(val)),
            _ => {}
        }
    }
    p
}

/// "ONEPLUS" / "oneplus" -> "OnePlus". Mixed-case names are kept as the phone reports them.
fn pretty_maker(raw: &str) -> String {
    const KNOWN: &[&str] = &[
        "OnePlus", "OPPO", "vivo", "realme", "Xiaomi", "Samsung", "Google", "Motorola", "Nothing",
        "HONOR", "HUAWEI",
    ];
    if let Some(k) = KNOWN.iter().find(|k| k.eq_ignore_ascii_case(raw)) {
        return (*k).to_string();
    }
    let has_upper = raw.chars().any(|c| c.is_uppercase());
    let has_lower = raw.chars().any(|c| c.is_lowercase());
    if has_upper && has_lower {
        raw.to_string()
    } else {
        title_case(raw)
    }
}

fn title_case(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut c = lower.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Parses `adb devices -l`. Returns each device with its adb transport id.
pub fn parse_devices_output(output: &str) -> Vec<(Device, Option<String>)> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("List of devices") || trimmed.starts_with('*')
        {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let serial = parts[0].to_string();
        let state = match parts[1] {
            "device" => DeviceState::Online,
            "unauthorized" => DeviceState::Unauthorized,
            "offline" => DeviceState::Offline,
            _ => DeviceState::Other,
        };
        let connection = if serial.contains(':') || serial.contains("._adb-tls-connect") {
            ConnectionKind::Wifi
        } else {
            ConnectionKind::Usb
        };
        let mut model = None;
        let mut transport_id = None;
        for token in &parts[2..] {
            if let Some((k, v)) = token.split_once(':') {
                match k {
                    "model" => model = Some(v.replace('_', " ")),
                    "transport_id" => transport_id = Some(v.to_string()),
                    _ => {}
                }
            }
        }
        let name = model.clone().unwrap_or_else(|| FALLBACK_NAME.to_string());
        devices.push((
            Device {
                serial,
                name,
                model,
                manufacturer: None,
                connection,
                state,
                hardware_serial: None,
                transports: Vec::new(),
                links: Vec::new(),
            },
            transport_id,
        ));
    }
    devices
}

fn rank(d: &Device) -> u8 {
    match (d.state == DeviceState::Online, d.connection) {
        (true, ConnectionKind::Usb) => 0,
        (true, ConnectionKind::Wifi) => 1,
        (false, ConnectionKind::Usb) => 2,
        (false, ConnectionKind::Wifi) => 3,
    }
}

fn group_key(d: &Device) -> String {
    d.hardware_serial
        .clone()
        .unwrap_or_else(|| d.serial.clone())
}

/// Puts the phone chosen as "main phone" (by hardware serial) first; the rest keep their order.
pub fn put_main_first(devices: &mut [Device], main: Option<&str>) {
    if let Some(main) = main {
        devices.sort_by_key(|d| d.hardware_serial.as_deref() != Some(main));
    }
}

/// Merges transports of the same phone into one entry using the best transport.
pub fn merge_transports(devices: Vec<Device>) -> Vec<Device> {
    let mut groups: Vec<Vec<Device>> = Vec::new();
    for d in devices {
        let key = group_key(&d);
        match groups.iter_mut().find(|g| group_key(&g[0]) == key) {
            Some(g) => g.push(d),
            None => groups.push(vec![d]),
        }
    }
    groups
        .into_iter()
        .map(|mut g| {
            g.sort_by_key(rank); // stable: keeps adb order within a rank
            let mut primary = g[0].clone();
            primary.transports = g.iter().map(|d| d.serial.clone()).collect();
            primary.links = g
                .iter()
                .map(|d| Link {
                    serial: d.serial.clone(),
                    connection: d.connection,
                    state: d.state,
                })
                .collect();
            for other in &g[1..] {
                if primary.model.is_none() {
                    primary.model = other.model.clone();
                }
                if primary.manufacturer.is_none() {
                    primary.manufacturer = other.manufacturer.clone();
                }
                if primary.name == FALLBACK_NAME {
                    primary.name = other.name.clone();
                }
            }
            primary
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usb_wifi_and_unauthorized() {
        let sample = "List of devices attached
0A1B2C3D4E5F6789       device product:shiba model:Pixel_8 device:shiba transport_id:48
192.168.1.150:5555     device product:coral model:Pixel_4_XL device:coral transport_id:49
R58M340XYZ             unauthorized transport_id:51
";
        let d = parse_devices_output(sample);
        assert_eq!(d.len(), 3);
        assert_eq!(d[0].0.connection, ConnectionKind::Usb);
        assert_eq!(d[0].1.as_deref(), Some("48"));
        assert_eq!(d[1].0.connection, ConnectionKind::Wifi);
        assert_eq!(d[1].0.model.as_deref(), Some("Pixel 4 XL"));
        assert_eq!(d[2].0.state, DeviceState::Unauthorized);
        assert_eq!(d[2].0.name, FALLBACK_NAME);
    }

    #[test]
    fn props_take_first_friendly_name() {
        let p = parse_props("serial=0A1B\nname=\nname=Pixel 8\nname=Other\nmaker=GOOGLE\n");
        assert_eq!(p.hardware_serial.as_deref(), Some("0A1B"));
        assert_eq!(p.market_name.as_deref(), Some("Pixel 8"));
        assert_eq!(p.manufacturer.as_deref(), Some("Google"));
        assert_eq!(pretty_maker("FAIRPHONE"), "Fairphone");
    }

    #[test]
    fn merges_usb_and_wifi_of_one_phone() {
        let sample = "10.0.0.5:5555 device model:Pixel_8 transport_id:8
0A1B2C3D4E5F6789 device model:Pixel_8 transport_id:7
";
        let mut raw: Vec<Device> = parse_devices_output(sample)
            .into_iter()
            .map(|(d, _)| d)
            .collect();
        for d in raw.iter_mut() {
            d.hardware_serial = Some("0A1B2C3D4E5F6789".into());
        }
        let merged = merge_transports(raw);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].serial, "0A1B2C3D4E5F6789");
        assert_eq!(merged[0].connection, ConnectionKind::Usb);
        assert_eq!(
            merged[0].transports,
            vec!["0A1B2C3D4E5F6789", "10.0.0.5:5555"]
        );
        assert_eq!(merged[0].links[1].connection, ConnectionKind::Wifi);
        assert_eq!(merged[0].links[1].state, DeviceState::Online);
    }
}
