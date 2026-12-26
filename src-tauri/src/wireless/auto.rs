//! Automatic Wi-Fi: zero-setup wireless for a phone that was plugged in once.
//!
//! * A USB phone is switched to listen on port 5555 (`adb tcpip 5555`, only when it isn't
//!   already, and never while something is running on it) and remembered by hardware serial.
//!   A failed attempt is retried with backoff.
//! * A remembered phone without a working Wi-Fi connection is looked for with backoff
//!   (2 s, 4 s ... 60 s; at once when this PC joins another network). Its last address comes
//!   first, then the other ways in [`locate`]. The hardware serial is checked before a new
//!   address is saved. This also runs while the cable is in, so pulling it interrupts nothing
//!   that can move to Wi-Fi.
//! * A phone that restarted no longer listens on port 5555. Only the cable can change that.
//!
//! Android's own "Wireless debugging" is not needed (it can't work when the PC uses the
//! phone's hotspot; port 5555 does), but a phone paired that way is found again too.

use super::find::{self, Checked, Network, Probe};
use super::manual::parse_mdns_services;
use super::{adb_text, update, RememberedPhone, TCP_PORT};
use crate::adb::{self, ConnectionKind, Device, DeviceState};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_secs(3);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const MIN_BACKOFF_SECS: u64 = 2;
const MAX_BACKOFF_SECS: u64 = 60;

/// A scan contacts every address on the network, so it runs less often than the other checks.
const SCAN_EVERY: Duration = Duration::from_secs(60);
const HEALTH_EVERY: Duration = Duration::from_secs(20);
/// Longer than the USB drop caused by switching the phone's mode.
const REPLUG_GAP: Duration = Duration::from_secs(15);

const NO_SHARED_NETWORK: &str =
    "Your phone and this PC aren't on the same network yet. Join the same Wi-Fi, or turn on the phone's hotspot and connect this PC to it. The rest happens by itself.";
const PC_OFFLINE: &str =
    "This PC isn't on Wi-Fi. Connect it to the same Wi-Fi as your phone, or to the phone's hotspot.";
const NOT_FOUND: &str =
    "Can't find your phone on this network. Check that it's on the same Wi-Fi as this PC. If the phone was restarted, plug it in with USB once.";
const NEEDS_CABLE: &str =
    "Your phone isn't accepting Wi-Fi connections, usually because it was restarted. Plug it in with USB once.";

/// Set by "Turn on" so phones already plugged in are prepared on the next tick.
static RETRY_NOW: AtomicBool = AtomicBool::new(false);

/// Last problem per hardware serial (plain language), shown on the Connect page.
fn problems() -> &'static Mutex<HashMap<String, String>> {
    static P: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}

fn set_problem(hw: &str, msg: Option<String>) {
    if let Ok(mut p) = problems().lock() {
        match msg {
            Some(m) => p.insert(hw.to_string(), m),
            None => p.remove(hw),
        };
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoWifiStatus {
    pub enabled: bool,
    pub phones: Vec<RememberedPhone>,
    /// Hardware serial -> what went wrong last time (plain language).
    pub problems: HashMap<String, String>,
}

pub fn status() -> AutoWifiStatus {
    let s = super::state();
    AutoWifiStatus {
        enabled: s.auto_enabled,
        phones: s.remembered,
        problems: problems().lock().map(|p| p.clone()).unwrap_or_default(),
    }
}

pub fn set_enabled(enabled: bool) -> AutoWifiStatus {
    update(|s| s.auto_enabled = enabled);
    if enabled {
        if let Ok(mut t) = turned_off().lock() {
            t.clear();
        }
        RETRY_NOW.store(true, Ordering::SeqCst);
    }
    status()
}

pub(super) fn remember(phone: RememberedPhone) {
    update(|s| {
        if s.remembered.iter().any(|p| *p == phone) {
            return;
        }
        s.remembered.retain(|p| p.hardware_serial != phone.hardware_serial);
        s.remembered.push(phone);
    });
}

fn forget(hw: &str) {
    update(|s| s.remembered.retain(|p| p.hardware_serial != hw));
}

// ---------------------------------------------------------------------------------------------
// Pure helpers (unit-tested)
// ---------------------------------------------------------------------------------------------

/// Parses `getprop service.adb.tcp.port`. Empty, `0` or `-1` mean "not listening".
pub fn parse_getprop_port(output: &str) -> Option<u16> {
    match output.trim().parse::<i64>() {
        Ok(p) if p > 0 && p <= u16::MAX as i64 => Some(p as u16),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneAddr {
    pub iface: String,
    pub ip: Ipv4Addr,
    pub prefix: u8,
}

/// Interfaces that can't carry Wi-Fi traffic once the cable is pulled: loopback, mobile
/// data, VPNs/tunnels and USB tethering.
const SKIPPED_IFACES: &[&str] = &[
    "lo", "rmnet", "r_rmnet", "v4-", "ccmni", "seth", "wwan", "tun", "vgate", "ipsec", "ppp",
    "clat", "dummy", "rndis", "usb", "ncm", "ifb",
];

fn iface_skipped(iface: &str) -> bool {
    SKIPPED_IFACES.iter().any(|p| iface.starts_with(p))
}

/// Parses `ip -4 -o addr` into usable phone addresses.
pub fn parse_ip_addr_output(output: &str) -> Vec<PhoneAddr> {
    let mut out = Vec::new();
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 4 {
            continue;
        }
        let iface = tokens[1]
            .split('@')
            .next()
            .unwrap_or("")
            .trim_end_matches(':');
        if iface.is_empty() || iface_skipped(iface) {
            continue;
        }
        let Some(pos) = tokens.iter().position(|t| *t == "inet") else {
            continue;
        };
        let Some(cidr) = tokens.get(pos + 1) else {
            continue;
        };
        let (ip_s, prefix_s) = cidr.split_once('/').unwrap_or((cidr, "32"));
        let (Ok(ip), Ok(prefix)) = (ip_s.parse::<Ipv4Addr>(), prefix_s.parse::<u8>()) else {
            continue;
        };
        if prefix > 32 || ip.is_loopback() || ip.is_unspecified() || ip.is_link_local() {
            continue;
        }
        out.push(PhoneAddr {
            iface: iface.to_string(),
            ip,
            prefix,
        });
    }
    out
}

pub fn same_subnet(a: Ipv4Addr, b: Ipv4Addr, prefix: u8) -> bool {
    if prefix == 0 {
        return true;
    }
    let mask = if prefix >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix)
    };
    (u32::from(a) & mask) == (u32::from(b) & mask)
}

fn iface_rank(iface: &str) -> u8 {
    if ["wlan", "swlan", "wifi", "ap"].iter().any(|p| iface.starts_with(p)) {
        0
    } else if iface.starts_with("eth") {
        1
    } else {
        2
    }
}

/// Picks the phone address that shares a subnet with the PC. `local_for(ip)` is the PC
/// address the OS would use to reach `ip`. Wi-Fi interfaces win ties.
pub fn pick_phone_ip(
    addrs: &[PhoneAddr],
    local_for: impl Fn(Ipv4Addr) -> Option<Ipv4Addr>,
) -> Option<Ipv4Addr> {
    let mut candidates: Vec<&PhoneAddr> = addrs
        .iter()
        .filter(|a| a.prefix > 0 && a.prefix < 32)
        .collect();
    candidates.sort_by_key(|a| iface_rank(&a.iface));
    candidates
        .into_iter()
        .find(|a| local_for(a.ip).is_some_and(|pc| pc != a.ip && same_subnet(pc, a.ip, a.prefix)))
        .map(|a| a.ip)
}

/// The PC address the routing table picks for `target` (no packet is sent).
pub fn local_ip_for(target: Ipv4Addr) -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    sock.connect((target, TCP_PORT)).ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v) if !v.is_unspecified() => Some(v),
        _ => None,
    }
}

/// 2 s, 4 s, 8 s ... capped at 60 s.
pub fn next_backoff(current_secs: u64) -> u64 {
    (current_secs.max(MIN_BACKOFF_SECS / 2) * 2).clamp(MIN_BACKOFF_SECS, MAX_BACKOFF_SECS)
}

/// True when `adb connect` reports success.
pub fn connect_ok(out: &str) -> bool {
    let l = out.to_lowercase();
    l.contains("connected to") && !l.contains("cannot") && !l.contains("failed")
}

// ---------------------------------------------------------------------------------------------
// adb work
// ---------------------------------------------------------------------------------------------

fn online_link(d: &Device, kind: ConnectionKind) -> Option<&str> {
    d.links
        .iter()
        .find(|l| l.connection == kind && l.state == DeviceState::Online)
        .map(|l| l.serial.as_str())
}

/// Is a mirroring or Glide session connected, judging by the phone's `/proc/net/unix`?
///
/// `adb forward --list` can't tell: adb keeps a tunnel listed after the program that made it
/// is gone. Here a session in use shows as a connected socket (state `03`); a service that
/// only waits for a connection is `01`. MiroGlide's own notification tunnel has another
/// socket name, so it never counts.
pub fn session_connected(proc_net_unix: &str) -> bool {
    proc_net_unix.lines().any(|line| {
        let t: Vec<&str> = line.split_whitespace().collect();
        t.len() >= 8 && t[5] == "03" && (t[7].starts_with("@scrcpy_") || t[7] == "@mirrorforge_glide")
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Busy {
    No,
    /// Only Glide is on and the mouse is on the PC: a short pause goes unnoticed.
    GlideIdle,
    Yes,
}

/// Switching the phone's adb mode cuts every running session. What would it interrupt?
async fn phone_busy(usb: &str, serials: &[String]) -> Busy {
    let ours = |s: &str| serials.iter().any(|x| x == s);
    let mirror = crate::mirror::status().await;
    if mirror.running && mirror.serial.as_deref().is_some_and(ours)
        || crate::desktop::list().iter().any(|w| ours(&w.serial))
        || crate::captures::is_recording()
        || crate::files::transfers::list().iter().any(|t| t.state == "running")
    {
        return Busy::Yes;
    }
    match crate::glide::activity() {
        Some((serial, captured)) if ours(&serial) => {
            return if captured { Busy::Yes } else { Busy::GlideIdle };
        }
        _ => {}
    }
    // Sessions of other programs (or of a second copy of this app).
    let sockets = adb::shell(usb, &["grep -E '@(scrcpy_|mirrorforge_glide)' /proc/net/unix || true"]).await;
    if sockets.is_ok_and(|s| session_connected(&s)) {
        Busy::Yes
    } else {
        Busy::No
    }
}

enum Prepared {
    Done,
    /// Something is running on the phone. Ask again soon.
    Later,
}

/// Preparation of a USB phone: port 5555 (only if needed) + remember its address.
async fn prepare(usb: &str, hw: &str, name: &str, serials: &[String]) -> Result<Prepared, String> {
    let failed = |_: String| "Couldn't get your phone ready for Wi-Fi. Trying again by itself.".to_string();
    let port = adb::shell(usb, &["getprop", "service.adb.tcp.port"]).await.map_err(failed)?;
    if parse_getprop_port(&port) != Some(TCP_PORT) {
        match phone_busy(usb, serials).await {
            Busy::Yes => return Ok(Prepared::Later),
            // The Control page starts Glide again by itself.
            Busy::GlideIdle => {
                let _ = tauri::async_runtime::spawn_blocking(crate::glide::stop).await;
            }
            Busy::No => {}
        }
        adb::adb(&["-s", usb, "tcpip", &TCP_PORT.to_string()]).await.map_err(failed)?;
        // The phone drops off USB for a moment while it switches (and not right away).
        tokio::time::sleep(Duration::from_millis(1500)).await;
        adb::adb_with_timeout(&["-s", usb, "wait-for-device"], CONNECT_TIMEOUT).await.map_err(failed)?;
    }
    // From here on the phone can be found again, even if its address isn't known yet.
    let known = super::state().remembered.into_iter().find(|p| p.hardware_serial == hw);
    let ip_out = adb::shell(usb, &["ip", "-4", "-o", "addr"]).await.map_err(failed)?;
    let ip = pick_phone_ip(&parse_ip_addr_output(&ip_out), local_ip_for);
    remember(RememberedPhone {
        hardware_serial: hw.to_string(),
        address: match ip {
            Some(ip) => format!("{ip}:{TCP_PORT}"),
            None => known.map(|p| p.address).unwrap_or_default(),
        },
        name: Some(name.to_string()),
    });
    if ip.is_none() {
        return Err(NO_SHARED_NETWORK.to_string());
    }
    Ok(Prepared::Done)
}

// ---------------------------------------------------------------------------------------------
// Background loop
// ---------------------------------------------------------------------------------------------

struct Backoff {
    next_at: Instant,
    delay_secs: u64,
}

impl Backoff {
    fn now() -> Self {
        Self { next_at: Instant::now(), delay_secs: 0 }
    }
    fn due(&self) -> bool {
        Instant::now() >= self.next_at
    }
    fn failed(&mut self) {
        self.delay_secs = next_backoff(self.delay_secs);
        self.next_at = Instant::now() + Duration::from_secs(self.delay_secs);
    }
}

struct UsbPhone {
    done: bool,
    retry: Backoff,
}

struct Search {
    retry: Backoff,
    failures: u32,
    next_scan: Instant,
}

impl Search {
    fn new() -> Self {
        Self { retry: Backoff::now(), failures: 0, next_scan: Instant::now() }
    }
}

struct Health {
    next_at: Instant,
    misses: u32,
}

/// Phones whose Wi-Fi access the user just turned off, with when USB was last seen. They are
/// set up again only after the cable was really pulled, not after the short USB drop that
/// switching causes.
fn turned_off() -> &'static Mutex<HashMap<String, Instant>> {
    static T: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_turned_off(hw: &str) -> bool {
    turned_off().lock().is_ok_and(|mut t| match t.get_mut(hw) {
        Some(seen) if seen.elapsed() < REPLUG_GAP => {
            *seen = Instant::now();
            true
        }
        Some(_) => {
            t.remove(hw);
            false
        }
        None => false,
    })
}

#[derive(Default)]
struct Auto {
    networks: Vec<Network>,
    /// By USB serial, while plugged in.
    usb: HashMap<String, UsbPhone>,
    /// By hardware serial, while without Wi-Fi.
    searches: HashMap<String, Search>,
    /// By Wi-Fi address.
    health: HashMap<String, Health>,
    /// Addresses on the current networks that turned out to be other devices.
    others: HashSet<String>,
}

impl Auto {
    /// A new network (or "Turn on"): everything is worth trying again right away.
    fn start_over(&mut self) {
        self.usb.clear();
        self.searches.clear();
        self.others.clear();
    }

    async fn tick(&mut self) {
        if !super::state().auto_enabled {
            self.start_over();
            return;
        }
        let networks = find::networks();
        if RETRY_NOW.swap(false, Ordering::SeqCst) || networks != self.networks {
            self.start_over();
            self.networks = networks;
        }
        let Ok(devices) = adb::list_devices().await else {
            return;
        };
        self.prepare_usb_phones(&devices).await;
        self.connect_remembered(&devices).await;
        self.drop_dead_links(&devices).await;
    }

    async fn prepare_usb_phones(&mut self, devices: &[Device]) {
        let mut current = HashSet::new();
        for d in devices {
            let (Some(usb), Some(hw)) = (online_link(d, ConnectionKind::Usb), d.hardware_serial.as_deref()) else {
                continue;
            };
            if is_turned_off(hw) {
                continue;
            }
            current.insert(usb.to_string());
            let phone = self
                .usb
                .entry(usb.to_string())
                .or_insert(UsbPhone { done: false, retry: Backoff::now() });
            if phone.done || !phone.retry.due() {
                continue;
            }
            let serials: Vec<String> = d.links.iter().map(|l| l.serial.clone()).collect();
            match prepare(usb, hw, &d.name, &serials).await {
                Ok(Prepared::Done) => {
                    phone.done = true;
                    set_problem(hw, None);
                    self.searches.remove(hw);
                }
                Ok(Prepared::Later) => {}
                Err(e) => {
                    phone.retry.failed();
                    set_problem(hw, Some(e));
                }
            }
        }
        self.usb.retain(|k, _| current.contains(k));
    }

    async fn connect_remembered(&mut self, devices: &[Device]) {
        for phone in super::state().remembered {
            let hw = phone.hardware_serial.as_str();
            let device = devices.iter().find(|d| d.hardware_serial.as_deref() == Some(hw));
            if device.is_some_and(|d| online_link(d, ConnectionKind::Wifi).is_some()) {
                self.searches.remove(hw);
                set_problem(hw, None);
                continue;
            }
            let search = self.searches.entry(hw.to_string()).or_insert_with(Search::new);
            if !search.retry.due() {
                continue;
            }
            let scan = Instant::now() >= search.next_scan;
            if scan {
                search.next_scan = Instant::now() + SCAN_EVERY;
            }
            let result = locate(&phone, devices, &self.networks, &mut self.others, scan).await;
            let usb = device.and_then(|d| online_link(d, ConnectionKind::Usb));
            match result {
                Ok(address) => {
                    remember(RememberedPhone { address, ..phone.clone() });
                    set_problem(hw, None);
                    self.searches.remove(hw);
                }
                Err(message) => {
                    search.failures += 1;
                    search.retry.failed();
                    let wait = search.retry.next_at;
                    if let Some(u) = usb.and_then(|s| self.usb.get_mut(s)).filter(|u| u.done) {
                        // The cable is in: ask the phone for its address and port again.
                        u.done = false;
                        u.retry.next_at = wait;
                    } else if usb.is_none() && search.failures >= 2 {
                        set_problem(hw, Some(message.to_string()));
                    }
                }
            }
        }
    }

    /// adb can list a Wi-Fi phone as connected long after it left. Ask now and then, and
    /// disconnect one that stays quiet so it is looked for again.
    async fn drop_dead_links(&mut self, devices: &[Device]) {
        let links: Vec<&str> = devices
            .iter()
            .flat_map(|d| &d.links)
            .filter(|l| l.connection == ConnectionKind::Wifi && l.state == DeviceState::Online)
            .map(|l| l.serial.as_str())
            .collect();
        self.health.retain(|k, _| links.contains(&k.as_str()));
        for address in links {
            let h = self
                .health
                .entry(address.to_string())
                .or_insert(Health { next_at: Instant::now() + HEALTH_EVERY, misses: 0 });
            if Instant::now() < h.next_at {
                continue;
            }
            if adb::shell(address, &["echo", "ok"]).await.is_ok() {
                h.misses = 0;
                h.next_at = Instant::now() + HEALTH_EVERY;
                continue;
            }
            h.misses += 1;
            if h.misses >= 2 {
                let _ = adb_text(&["disconnect", address], CONNECT_TIMEOUT).await;
            }
        }
    }
}

/// Connects a remembered phone, cheapest way first: its last address, the gateway of this
/// PC's networks (on a hotspot that is the phone), what phones announce, then a scan.
/// Returns the address that worked, or what to tell the user.
async fn locate(
    phone: &RememberedPhone,
    devices: &[Device],
    networks: &[Network],
    others: &mut HashSet<String>,
    scan: bool,
) -> Result<String, &'static str> {
    if networks.is_empty() {
        return Err(PC_OFFLINE);
    }
    let hw = phone.hardware_serial.as_str();
    let links: Vec<_> = devices.iter().flat_map(|d| &d.links).collect();
    // Addresses of phones that are connected already are left alone.
    let in_use = |a: &str| links.iter().any(|l| l.serial == a && l.state == DeviceState::Online);

    let mut tried: HashSet<String> = HashSet::new();
    let mut refused = false;

    let mut quick: Vec<String> = Vec::new();
    if !phone.address.is_empty() {
        // A stale "offline" connection makes `adb connect` answer "already connected".
        if links.iter().any(|l| l.serial == phone.address && l.state != DeviceState::Online) {
            let _ = adb_text(&["disconnect", &phone.address], CONNECT_TIMEOUT).await;
        }
        quick.push(phone.address.clone());
    }
    quick.extend(networks.iter().filter_map(|n| n.gateway).map(|g| format!("{g}:{TCP_PORT}")));
    let announced = adb_text(&["mdns", "services"], Duration::from_secs(5)).await.unwrap_or_default();
    quick.extend(find::announced_by(&parse_mdns_services(&announced), hw));

    for address in quick {
        if in_use(&address) || others.contains(&address) || !tried.insert(address.clone()) {
            continue;
        }
        match find::probe(&address).await {
            Probe::Open => match find::connect_checked(&address, hw).await {
                Checked::Ours => return Ok(address),
                Checked::Other => {
                    others.insert(address);
                }
                Checked::Failed => {}
            },
            Probe::Refused => refused |= address == phone.address,
            Probe::Silent => {}
        }
    }

    if scan {
        for ip in find::scan(networks.to_vec()).await {
            let address = format!("{ip}:{TCP_PORT}");
            if in_use(&address) || others.contains(&address) || !tried.insert(address.clone()) {
                continue;
            }
            match find::connect_checked(&address, hw).await {
                Checked::Ours => return Ok(address),
                Checked::Other => {
                    others.insert(address);
                }
                Checked::Failed => {}
            }
        }
    }
    Err(if refused { NEEDS_CABLE } else { NOT_FOUND })
}

/// Started once from `lib.rs` setup.
pub fn spawn() {
    tauri::async_runtime::spawn(async move {
        let mut auto = Auto::default();
        loop {
            tokio::time::sleep(TICK).await;
            auto.tick().await;
        }
    });
}

/// "Turn off Wi-Fi access": `adb usb` on the phone (it stops listening on Wi-Fi) and forget
/// its address. It is set up again the next time the phone is plugged in while automatic
/// Wi-Fi is on.
pub async fn turn_off(hw: &str) -> Result<String, String> {
    let devices = adb::list_devices().await?;
    if let Ok(mut t) = turned_off().lock() {
        t.insert(hw.to_string(), Instant::now());
    }
    forget(hw);
    set_problem(hw, None);
    let Some(d) = devices.iter().find(|d| d.hardware_serial.as_deref() == Some(hw)) else {
        return Ok("Wi-Fi access is off. The phone forgets it completely when it restarts.".into());
    };
    let target = online_link(d, ConnectionKind::Usb).or_else(|| online_link(d, ConnectionKind::Wifi));
    let Some(target) = target else {
        return Ok("Wi-Fi access is off. The phone forgets it completely when it restarts.".into());
    };
    adb::adb(&["-s", target, "usb"])
        .await
        .map_err(|_| "Couldn't reach your phone. Plug it in with USB and try again.".to_string())?;
    // Drop the Wi-Fi connections that now lead nowhere.
    for l in d.links.iter().filter(|l| l.connection == ConnectionKind::Wifi) {
        let _ = adb_text(&["disconnect", &l.serial], CONNECT_TIMEOUT).await;
    }
    Ok("Wi-Fi access is off. Your phone now works only with the cable.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const IP_OUT: &str = "\
1: lo    inet 127.0.0.1/8 scope host lo\\       valid_lft forever preferred_lft forever
32: vgate0    inet 172.16.5.10/32 scope global vgate0\\       valid_lft forever preferred_lft forever
60: rmnet_data4    inet 192.0.0.2/27 scope global rmnet_data4\\       valid_lft forever preferred_lft forever
1890: tun0    inet 172.17.5.10/18 scope global tun0\\       valid_lft forever preferred_lft forever
1891: wlan1    inet 10.20.30.118/24 brd 10.20.30.255 scope global wlan1\\       valid_lft forever preferred_lft forever
1892: rndis0    inet 10.40.50.178/24 brd 10.40.50.255 scope global rndis0\\       valid_lft forever preferred_lft forever";

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn getprop_port() {
        assert_eq!(parse_getprop_port("5555\n"), Some(5555));
        assert_eq!(parse_getprop_port(""), None);
        assert_eq!(parse_getprop_port("-1"), None);
        assert_eq!(parse_getprop_port("0"), None);
        assert_eq!(parse_getprop_port("garbage"), None);
    }

    #[test]
    fn parses_real_ip_output_and_skips_unusable_interfaces() {
        let addrs = parse_ip_addr_output(IP_OUT);
        assert_eq!(
            addrs,
            vec![PhoneAddr { iface: "wlan1".into(), ip: ip("10.20.30.118"), prefix: 24 }]
        );
        let at = parse_ip_addr_output("5: wlan0@if3    inet 192.168.1.20/24 brd x scope global wlan0");
        assert_eq!(at[0].iface, "wlan0");
    }

    #[test]
    fn subnet_matching() {
        assert!(same_subnet(ip("10.20.30.242"), ip("10.20.30.118"), 24));
        assert!(!same_subnet(ip("10.40.50.11"), ip("10.20.30.118"), 24));
        assert!(same_subnet(ip("192.168.1.5"), ip("192.168.0.9"), 16));
        assert!(same_subnet(ip("1.2.3.4"), ip("9.9.9.9"), 0));
    }

    #[test]
    fn picks_same_subnet_address_preferring_wifi() {
        let addrs = vec![
            PhoneAddr { iface: "eth0".into(), ip: ip("192.168.5.2"), prefix: 24 },
            PhoneAddr { iface: "wlan0".into(), ip: ip("192.168.1.20"), prefix: 24 },
        ];
        let both = |t: Ipv4Addr| Some(if t.octets()[2] == 1 { ip("192.168.1.5") } else { ip("192.168.5.9") });
        assert_eq!(pick_phone_ip(&addrs, both), Some(ip("192.168.1.20")));
        assert_eq!(pick_phone_ip(&addrs, |_| Some(ip("10.0.0.3"))), None);
        assert_eq!(pick_phone_ip(&addrs, |_| None), None);
    }

    #[test]
    fn pc_on_the_phones_hotspot() {
        let addrs = parse_ip_addr_output(IP_OUT);
        assert_eq!(pick_phone_ip(&addrs, |_| Some(ip("10.20.30.242"))), Some(ip("10.20.30.118")));
    }

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(next_backoff(0), 2);
        assert_eq!(next_backoff(2), 4);
        assert_eq!(next_backoff(32), 60);
        assert_eq!(next_backoff(60), 60);
    }

    #[test]
    fn leftover_tunnels_are_not_sessions() {
        // Real line from the phone: the companion waits for a connection, nobody is connected.
        let waiting = "0000000000000000: 00000002 00000000 00010000 0001 01 2859070 @mirrorforge_glide";
        assert!(!session_connected(waiting));
        assert!(!session_connected(""));
        let glide = "0000000000000000: 00000003 00000000 00000000 0001 03 2859071 @mirrorforge_glide";
        let scrcpy = "0000000000000000: 00000003 00000000 00000000 0001 03 2859072 @scrcpy_45fc370d";
        assert!(session_connected(&format!("{waiting}\n{glide}")));
        assert!(session_connected(scrcpy));
        // The notification tunnel is always there and must never block Wi-Fi setup.
        let notify = "0000000000000000: 00000003 00000000 00000000 0001 03 2859073 @mirrorforge_notify";
        assert!(!session_connected(notify));
    }

    #[test]
    fn retry_waits_longer_each_time() {
        let mut b = Backoff::now();
        assert!(b.due());
        b.failed();
        assert_eq!(b.delay_secs, 2);
        assert!(!b.due());
        b.failed();
        assert_eq!(b.delay_secs, 4);
    }

    #[test]
    fn turned_off_phone_stays_off_until_replugged() {
        assert!(!is_turned_off("HW-OFF"));
        turned_off().lock().unwrap().insert("HW-OFF".into(), Instant::now());
        assert!(is_turned_off("HW-OFF"));
        let long_ago = Instant::now().checked_sub(REPLUG_GAP * 2).unwrap();
        turned_off().lock().unwrap().insert("HW-OFF".into(), long_ago);
        assert!(!is_turned_off("HW-OFF"));
    }

    #[test]
    fn connect_output() {
        assert!(connect_ok("connected to 10.0.0.5:5555"));
        assert!(connect_ok("already connected to 10.0.0.5:5555"));
        assert!(!connect_ok("cannot connect to 10.0.0.5:5555: refused"));
        assert!(!connect_ok("failed to connect to '10.0.0.5:5555': timed out"));
    }
}
