//! The manual ways to connect, tucked under "Other ways to connect" on the Connect page:
//! Android 11+ wireless debugging (pairing code + connect), a network scan, and saved phones.

use super::auto::{connect_ok, remember};
use super::{adb_text, find, now_ms, state, update, valid_address, RememberedPhone, SavedPhone, TCP_PORT};
use crate::adb::{Device, DeviceState};
use serde::Serialize;
use std::time::{Duration, Instant};

const PAIR_TIMEOUT: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a phone may take to announce its connection after pairing.
const ANNOUNCE_TIMEOUT: Duration = Duration::from_secs(12);
const BAD_ADDRESS: &str = "That address doesn't look right. It should look like 192.168.1.20:5555.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairResult {
    /// False: paired, but the connection has to be made by hand.
    pub connected: bool,
    pub message: String,
}

/// Pairs with a phone using the 6-digit code from Settings › Developer options › Wireless
/// debugging › Pair device with pairing code, then connects to it.
pub async fn pair(address: &str, code: &str) -> Result<PairResult, String> {
    let address = address.trim();
    let code = code.trim();
    if !valid_address(address) {
        return Err(BAD_ADDRESS.into());
    }
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err("The pairing code is the 6 digits shown on your phone.".into());
    }
    let out = adb_text(&["pair", address, code], PAIR_TIMEOUT).await?;
    let l = out.to_lowercase();
    if l.contains("successfully paired") || l.contains("paired to") {
        let host = address.rsplit_once(':').map(|(h, _)| h).unwrap_or(address);
        Ok(match connect_announced(host).await {
            Some(message) => PairResult { connected: true, message },
            None => PairResult {
                connected: false,
                message: "Paired, but your phone didn't show up by itself. Type the address shown under Wireless debugging on your phone.".into(),
            },
        })
    } else if l.contains("wrong password") || l.contains("protocol fault") {
        Err("The code didn't match. Check the code on your phone and try again (it changes each time).".into())
    } else {
        Err("Couldn't pair. Keep the pairing screen open on your phone and try again.".into())
    }
}

/// The address (with its other port) the phone at `host` announces for connecting.
fn announced_at<'a>(found: &'a [FoundPhone], host: &str) -> Option<&'a FoundPhone> {
    found
        .iter()
        .find(|f| f.kind == FoundKind::Ready && f.address.rsplit_once(':').is_some_and(|(h, _)| h == host))
}

fn online_as<'a>(devices: &'a [Device], serials: &[&str]) -> Option<&'a Device> {
    devices.iter().find(|d| {
        d.links
            .iter()
            .any(|l| l.state == DeviceState::Online && serials.contains(&l.serial.as_str()))
    })
}

/// Connects to a phone that was just paired, without asking for its second port. adb may
/// connect to it on its own first, under the announced name instead of the address.
async fn connect_announced(host: &str) -> Option<String> {
    let deadline = Instant::now() + ANNOUNCE_TIMEOUT;
    while Instant::now() < deadline {
        let services = adb_text(&["mdns", "services"], Duration::from_secs(5)).await.unwrap_or_default();
        if let Some(f) = announced_at(&parse_mdns_services(&services), host) {
            let by_name = format!("{}._adb-tls-connect._tcp", f.name.as_deref().unwrap_or_default());
            let known = [f.address.as_str(), by_name.as_str()];
            let mut devices = crate::adb::list_devices().await.unwrap_or_default();
            if online_as(&devices, &known).is_none() && connect(&f.address).await.is_ok() {
                devices = crate::adb::list_devices().await.unwrap_or_default();
            }
            if let Some(d) = online_as(&devices, &known) {
                if let Some(hw) = &d.hardware_serial {
                    remember(RememberedPhone {
                        hardware_serial: hw.clone(),
                        address: f.address.clone(),
                        name: Some(d.name.clone()),
                    });
                }
                return Some(format!("Paired and connected to {}.", d.name));
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    None
}

/// `adb connect`, then remembers the phone under "saved phones".
pub async fn connect(address: &str) -> Result<String, String> {
    let address = address.trim();
    if !valid_address(address) {
        return Err(BAD_ADDRESS.into());
    }
    let out = adb_text(&["connect", address], CONNECT_TIMEOUT).await?;
    if !connect_ok(&out) {
        let l = out.to_lowercase();
        return Err(if l.contains("authenticate") || l.contains("unauthorized") {
            "Your phone asked for permission. Tap Allow on your phone, then try again.".into()
        } else {
            "Couldn't reach your phone. Make sure it's on the same Wi-Fi as this PC and try again.".into()
        });
    }
    let name = crate::adb::list_devices()
        .await
        .ok()
        .and_then(|list| list.into_iter().find(|d| d.links.iter().any(|l| l.serial == address)))
        .map(|d| d.name);
    let saved = SavedPhone {
        address: address.to_string(),
        name: name.clone(),
        last_connected: now_ms(),
    };
    update(|s| {
        s.saved.retain(|p| p.address != saved.address);
        s.saved.insert(0, saved);
        s.saved.truncate(20);
    });
    Ok(match name {
        Some(n) => format!("Connected to {n} over Wi-Fi."),
        None => "Connected over Wi-Fi.".into(),
    })
}

pub async fn disconnect(address: &str) -> Result<String, String> {
    let address = address.trim();
    if !valid_address(address) {
        return Err(BAD_ADDRESS.into());
    }
    adb_text(&["disconnect", address], CONNECT_TIMEOUT).await?;
    Ok("Disconnected.".into())
}

pub fn saved() -> Vec<SavedPhone> {
    state().saved
}

pub fn forget(address: &str) -> Vec<SavedPhone> {
    update(|s| s.saved.retain(|p| p.address != address));
    state().saved
}

// ---------------------------------------------------------------------------------------------
// Scan
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FoundKind {
    /// Can be connected right away.
    Ready,
    /// Showing "Pair device with pairing code" (needs the code).
    Pairing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundPhone {
    pub address: String,
    pub kind: FoundKind,
    /// Name the phone announces, if any.
    pub name: Option<String>,
}

/// Parses `adb mdns services`:
/// `adb-0A1B-xyz\t_adb-tls-connect._tcp\t192.168.1.20:37103`
pub fn parse_mdns_services(out: &str) -> Vec<FoundPhone> {
    let mut found = Vec::new();
    for line in out.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let kind = if parts[1].starts_with("_adb-tls-pairing") {
            FoundKind::Pairing
        } else if parts[1].starts_with("_adb-tls-connect") || parts[1].starts_with("_adb._tcp") {
            FoundKind::Ready
        } else {
            continue;
        };
        let address = parts[2].to_string();
        if !valid_address(&address) {
            continue;
        }
        found.push(FoundPhone { address, kind, name: Some(parts[0].to_string()) });
    }
    found
}

/// Looks for phones: phones announcing wireless debugging, plus anything on the local
/// network answering on port 5555. Takes a few seconds.
pub async fn scan() -> Result<Vec<FoundPhone>, String> {
    let mut found = adb_text(&["mdns", "services"], Duration::from_secs(5))
        .await
        .map(|o| parse_mdns_services(&o))
        .unwrap_or_default();
    let hits = find::scan(find::networks()).await;

    for ip in hits {
        let address = format!("{ip}:{TCP_PORT}");
        if !found.iter().any(|f| f.address == address) {
            found.push(FoundPhone { address, kind: FoundKind::Ready, name: None });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mdns_services() {
        let out = "List of discovered mdns services
adb-0A1B-AbCd\t_adb-tls-connect._tcp\t192.168.1.20:37103
adb-0A1B-AbCd\t_adb-tls-pairing._tcp\t192.168.1.20:41011
junk line
";
        let f = parse_mdns_services(out);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].kind, FoundKind::Ready);
        assert_eq!(f[0].address, "192.168.1.20:37103");
        assert_eq!(f[1].kind, FoundKind::Pairing);
    }

    #[test]
    fn finds_the_second_port_of_a_paired_phone() {
        let out = "adb-AAAA-1\t_adb-tls-connect._tcp\t192.168.1.7:40000
adb-0A1B-AbCd\t_adb-tls-pairing._tcp\t192.168.1.20:41011
adb-0A1B-AbCd\t_adb-tls-connect._tcp\t192.168.1.20:37103
";
        let f = parse_mdns_services(out);
        assert_eq!(announced_at(&f, "192.168.1.20").unwrap().address, "192.168.1.20:37103");
        assert!(announced_at(&f, "192.168.1.2").is_none());
    }
}
