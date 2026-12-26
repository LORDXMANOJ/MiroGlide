//! Finding a known phone again when its address changed: which networks this PC is on, who
//! answers there, and whether an answer really is the phone we know (by hardware serial).

use super::manual::{FoundKind, FoundPhone};
use super::{adb_text, auto::connect_ok, TCP_PORT};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
/// Long enough for Windows to report "refused" (it retries for about 2 s first).
const PROBE_TIMEOUT: Duration = Duration::from_millis(3000);
const SCAN_TIMEOUT: Duration = Duration::from_millis(400);
const SCAN_THREADS: usize = 64;

// ---------------------------------------------------------------------------------------------
// This PC's networks
// ---------------------------------------------------------------------------------------------

/// One Wi-Fi or LAN connection of this PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub ip: Ipv4Addr,
    pub prefix: u8,
    /// On a phone's hotspot this is the phone itself.
    pub gateway: Option<Ipv4Addr>,
}

const IF_ETHERNET: u32 = 6;
const IF_WIFI: u32 = 71;

/// Wi-Fi and LAN only. USB tethering ends with the cable, and virtual adapters lead to
/// VPNs or virtual machines. "Wi-Fi Direct" is this PC's own hotspot, so it stays.
fn adapter_usable(if_type: u32, description: &str) -> bool {
    if if_type != IF_ETHERNET && if_type != IF_WIFI {
        return false;
    }
    let d = description.to_lowercase();
    if d.contains("wi-fi direct") {
        return true;
    }
    !["ndis", "usbncm", "virtual", "hyper-v", "vmware", "vpn", "tap-", "wintun", "wireguard", "bluetooth"]
        .iter()
        .any(|s| d.contains(s))
}

#[cfg(windows)]
pub fn networks() -> Vec<Network> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR, SOCKADDR_IN};

    const UP: i32 = 1;
    const ERROR_BUFFER_OVERFLOW: u32 = 111;

    /// Safety: `sa` is null or a valid address from GetAdaptersAddresses.
    unsafe fn ipv4(sa: *const SOCKADDR) -> Option<Ipv4Addr> {
        if sa.is_null() || (*sa).sa_family != AF_INET {
            return None;
        }
        Some(Ipv4Addr::from(u32::from_be((*sa.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr)))
    }

    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 32 * 1024;
    let mut buf: Vec<u64> = Vec::new(); // u64: keeps the structs aligned
    let mut rc = ERROR_BUFFER_OVERFLOW;
    for _ in 0..3 {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        // Safety: `buf` holds at least `size` bytes; the call writes only inside it.
        rc = unsafe {
            GetAdaptersAddresses(AF_INET as u32, flags, std::ptr::null(), buf.as_mut_ptr().cast(), &mut size)
        };
        if rc != ERROR_BUFFER_OVERFLOW {
            break;
        }
    }
    if rc != 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    // Safety: on success `buf` holds a linked list whose pointers all point into `buf`,
    // which outlives this loop.
    unsafe {
        let mut a = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !a.is_null() {
            let adapter = &*a;
            a = adapter.Next;
            let mut text = String::new();
            if !adapter.Description.is_null() {
                let len = (0..512).take_while(|&i| *adapter.Description.add(i) != 0).count();
                text = String::from_utf16_lossy(std::slice::from_raw_parts(adapter.Description, len));
            }
            if adapter.OperStatus != UP || !adapter_usable(adapter.IfType, &text) {
                continue;
            }
            let gateway = match adapter.FirstGatewayAddress.is_null() {
                true => None,
                false => ipv4((*adapter.FirstGatewayAddress).Address.lpSockaddr),
            };
            let mut u = adapter.FirstUnicastAddress;
            while !u.is_null() {
                if let Some(ip) = ipv4((*u).Address.lpSockaddr).filter(Ipv4Addr::is_private) {
                    out.push(Network { ip, prefix: (*u).OnLinkPrefixLength, gateway });
                }
                u = (*u).Next;
            }
        }
    }
    out.sort_by_key(|n| n.ip);
    out
}

#[cfg(not(windows))]
pub fn networks() -> Vec<Network> {
    Vec::new()
}

/// Addresses to try on one network: the (at most) 254 around this PC, without the PC itself.
pub fn hosts(n: &Network) -> Vec<Ipv4Addr> {
    let prefix = n.prefix.clamp(24, 30);
    let mask = u32::MAX << (32 - prefix);
    let first = u32::from(n.ip) & mask;
    let last = first | !mask;
    (first + 1..last).map(Ipv4Addr::from).filter(|ip| *ip != n.ip).collect()
}

// ---------------------------------------------------------------------------------------------
// Who answers
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    /// Something listens there.
    Open,
    /// A device is there, but it doesn't accept connections on that port.
    Refused,
    /// Nobody answered.
    Silent,
}

/// Cheap check before `adb connect`, which waits much longer for an address nobody uses.
pub async fn probe(address: &str) -> Probe {
    let Ok(addr) = address.parse::<SocketAddr>() else {
        return Probe::Silent;
    };
    tauri::async_runtime::spawn_blocking(move || match TcpStream::connect_timeout(&addr, PROBE_TIMEOUT) {
        Ok(_) => Probe::Open,
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => Probe::Refused,
        Err(_) => Probe::Silent,
    })
    .await
    .unwrap_or(Probe::Silent)
}

/// Every device on `nets` that accepts connections on port 5555. Takes 2 to 3 seconds.
pub async fn scan(nets: Vec<Network>) -> Vec<Ipv4Addr> {
    let mut targets: Vec<Ipv4Addr> = nets.iter().flat_map(hosts).collect();
    targets.sort();
    targets.dedup();
    tauri::async_runtime::spawn_blocking(move || {
        let mut hits = Vec::new();
        for chunk in targets.chunks(SCAN_THREADS) {
            let results: Vec<Option<Ipv4Addr>> = std::thread::scope(|s| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|&ip| {
                        s.spawn(move || {
                            let addr = SocketAddr::from((ip, TCP_PORT));
                            TcpStream::connect_timeout(&addr, SCAN_TIMEOUT).ok().map(|_| ip)
                        })
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().ok().flatten()).collect()
            });
            hits.extend(results.into_iter().flatten());
        }
        hits
    })
    .await
    .unwrap_or_default()
}

/// Addresses the phone with this hardware serial announces (Android names its service
/// `adb-<serial>-<random>`).
pub fn announced_by(found: &[FoundPhone], hw: &str) -> Vec<String> {
    let exact = format!("adb-{hw}");
    let prefix = format!("adb-{hw}-");
    found
        .iter()
        .filter(|f| f.kind == FoundKind::Ready)
        .filter(|f| f.name.as_deref().is_some_and(|n| n == exact || n.starts_with(&prefix)))
        .map(|f| f.address.clone())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Is it our phone?
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    Ours,
    /// Another device answered. It has been disconnected again.
    Other,
    Failed,
}

/// Connects and keeps the connection only if the phone has hardware serial `hw`. An address
/// can belong to somebody else's phone after the router hands it out again.
pub async fn connect_checked(address: &str, hw: &str) -> Checked {
    let out = adb_text(&["connect", address], CONNECT_TIMEOUT).await.unwrap_or_default();
    let mut result = Checked::Failed;
    if connect_ok(&out) {
        match crate::adb::shell(address, &["getprop", "ro.serialno"]).await {
            Ok(serial) if serial.trim() == hw => return Checked::Ours,
            Ok(serial) if !serial.trim().is_empty() => result = Checked::Other,
            _ => {}
        }
    } else if out.to_lowercase().contains("authenticate") {
        // It doesn't know this PC, so it isn't a phone that was set up here.
        result = Checked::Other;
    }
    let _ = adb_text(&["disconnect", address], CONNECT_TIMEOUT).await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(ip: &str, prefix: u8) -> Network {
        Network { ip: ip.parse().unwrap(), prefix, gateway: None }
    }

    #[test]
    fn only_real_wifi_and_lan_adapters() {
        assert!(adapter_usable(71, "Realtek RTL8852BE WiFi 6 802.11ax PCIe Adapter"));
        assert!(adapter_usable(6, "Realtek PCIe GbE Family Controller"));
        assert!(adapter_usable(71, "Microsoft Wi-Fi Direct Virtual Adapter #2"));
        assert!(!adapter_usable(6, "Remote NDIS based Internet Sharing Device"));
        assert!(!adapter_usable(6, "Hyper-V Virtual Ethernet Adapter"));
        assert!(!adapter_usable(6, "Bluetooth Device (Personal Area Network)"));
        assert!(!adapter_usable(24, "Software Loopback Interface 1"));
    }

    #[test]
    fn hosts_stay_inside_the_network() {
        let h = hosts(&net("172.20.10.242", 24));
        assert_eq!(h.len(), 253);
        assert_eq!(h[0], "172.20.10.1".parse::<Ipv4Addr>().unwrap());
        assert!(!h.contains(&"172.20.10.242".parse().unwrap()));
        assert_eq!(hosts(&net("10.1.2.3", 16)).len(), 253); // never more than a /24
        assert_eq!(hosts(&net("10.1.2.5", 30)), vec!["10.1.2.6".parse::<Ipv4Addr>().unwrap()]);
    }

    #[test]
    fn announcements_match_by_serial() {
        let f = |name: &str, kind, address: &str| FoundPhone { address: address.into(), kind, name: Some(name.into()) };
        let list = vec![
            f("adb-0A1B-AbCd", FoundKind::Ready, "192.168.1.20:37103"),
            f("adb-0A1B-AbCd", FoundKind::Pairing, "192.168.1.20:41011"),
            f("adb-0A1B1-Zz", FoundKind::Ready, "192.168.1.21:37000"),
        ];
        assert_eq!(announced_by(&list, "0A1B"), vec!["192.168.1.20:37103"]);
        assert!(announced_by(&list, "FFFF").is_empty());
    }

    #[test]
    fn probe_tells_open_from_refused() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        assert_eq!(tauri::async_runtime::block_on(probe(&addr)), Probe::Open);
        drop(l);
        assert_eq!(tauri::async_runtime::block_on(probe(&addr)), Probe::Refused);
        assert_eq!(tauri::async_runtime::block_on(probe("not an address")), Probe::Silent);
    }
}
