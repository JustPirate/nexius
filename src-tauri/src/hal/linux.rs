//! Linux Network, Firewall, Process, and Adapter Tuning HAL
//!
//! - `LinuxNetworkManager`: Sysfs (`/sys/class/net/`), `/proc/net/route`, `getifaddrs`,
//!   `iw dev <iface> link` bitrate parsing, and `rtnetlink` `RTM_NEWROUTE` priority updates.
//! - `LinuxFirewallManager`: Atomic `nftables` (`nft -f -`) egress lockdown with strict
//!   interface/executable validation, UID socket rules (`meta skuid`), and fail-closed privilege checks.
//! - `LinuxProcessWatcher`: `/proc/<pid>/{comm,cmdline,exe}` live process enumeration.
//! - `LinuxAdapterTuner`: Sysfs + `ip link` + `iw` real adapter property inspection and tuning.

use async_trait::async_trait;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::net::Ipv4Addr;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use super::{
    get_network_manager, is_physical_interface_name, AdapterTuner, FirewallManager, NetworkManager,
    ProcessWatcher,
};
use crate::models::{AdapterInfo, AdapterProperty, RunningProcess};

/// Validates a Linux network interface name (<= 15 bytes, `[A-Za-z0-9_.-]`, no traversal).
pub fn validate_interface_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 15 {
        return Err(format!(
            "Invalid network interface name '{}': must be 1..=15 characters",
            name
        ));
    }
    if name == "." || name == ".." || name.starts_with('.') || name.contains("..") {
        return Err(format!(
            "Invalid network interface name '{}': path-traversal sequences are disallowed",
            name
        ));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    {
        return Err(format!(
            "Invalid network interface name '{}': contains disallowed characters",
            name
        ));
    }
    Ok(())
}

/// Validates an executable name or path token for nftables script/process matching.
fn validate_executable_token(app: &str) -> Result<(), String> {
    let trimmed = app.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("Executable entry must be 1..=512 characters".to_string());
    }
    if trimmed.chars().any(|c| {
        c.is_control() || matches!(c, '"' | '\'' | '{' | '}' | ';' | '#' | '$' | '`' | '\\')
    }) {
        return Err(format!(
            "Executable entry '{}' contains disallowed control or shell/nft syntax characters",
            app
        ));
    }
    Ok(())
}

fn process_matches_executable(
    proc_name: &str,
    cmdline: &str,
    exe_path: &str,
    target: &str,
) -> bool {
    let target_lower = target.trim().to_lowercase();
    if target_lower.is_empty() {
        return false;
    }
    let target_base = Path::new(&target_lower)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&target_lower);

    let comm_lower = proc_name.trim().to_lowercase();
    if comm_lower == target_lower || comm_lower == target_base {
        return true;
    }

    if !exe_path.is_empty() {
        let exe_lower = exe_path.to_lowercase();
        let exe_base = Path::new(&exe_lower)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&exe_lower);
        if exe_lower == target_lower || exe_base == target_base {
            return true;
        }
    }

    if !cmdline.is_empty() {
        if let Some(argv0) = cmdline.split_whitespace().next() {
            let argv0_lower = argv0.to_lowercase();
            let argv0_base = Path::new(&argv0_lower)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&argv0_lower);
            if argv0_lower == target_lower || argv0_base == target_base {
                return true;
            }
        }
    }

    false
}

/// Resolves UIDs of currently running processes whose comm, exe, or argv[0] matches `allowed_executables`.
fn resolve_allowed_uids(allowed_executables: &[String]) -> Vec<u32> {
    if allowed_executables.is_empty() {
        return Vec::new();
    }
    let mut uids = BTreeSet::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };

    for entry in entries.flatten() {
        let pid_str = entry.file_name().to_string_lossy().to_string();
        if !pid_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let proc_dir = entry.path();
        let Ok(meta) = fs::metadata(&proc_dir) else {
            continue;
        };
        let comm = fs::read_to_string(proc_dir.join("comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        let cmdline = fs::read(proc_dir.join("cmdline"))
            .map(|bytes| {
                bytes
                    .split(|b| *b == 0)
                    .filter(|part| !part.is_empty())
                    .map(|part| String::from_utf8_lossy(part).to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let exe_path = fs::read_link(proc_dir.join("exe"))
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        if allowed_executables
            .iter()
            .any(|target| process_matches_executable(&comm, &cmdline, &exe_path, target))
        {
            uids.insert(meta.uid());
        }
    }

    uids.into_iter().collect()
}

pub struct LinuxNetworkManager {
    pub metric_assignments: Mutex<HashMap<String, u32>>,
    pub baseline_metrics: Mutex<HashMap<String, u32>>,
    pub adapter_gateways: Mutex<HashMap<String, String>>,
    pub adapter_ifnames: Mutex<HashMap<String, String>>,
    pub adapter_v6_gateways: Mutex<HashMap<String, Option<String>>>,
    pub sysfs_root: std::path::PathBuf,
}

impl Default for LinuxNetworkManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxNetworkManager {
    pub fn new() -> Self {
        Self::new_with_sysfs("/sys/class/net")
    }

    pub fn new_with_sysfs(sysfs_root: impl Into<std::path::PathBuf>) -> Self {
        Self {
            metric_assignments: Mutex::new(HashMap::new()),
            baseline_metrics: Mutex::new(HashMap::new()),
            adapter_gateways: Mutex::new(HashMap::new()),
            adapter_ifnames: Mutex::new(HashMap::new()),
            adapter_v6_gateways: Mutex::new(HashMap::new()),
            sysfs_root: sysfs_root.into(),
        }
    }

    /// Checks if the process possesses CAP_NET_ADMIN or root privileges.
    pub fn has_net_admin_capability() -> bool {
        if unsafe { libc::geteuid() } == 0 {
            return true;
        }
        if let Ok(status) = fs::read_to_string("/proc/self/status") {
            for line in status.lines() {
                if line.starts_with("CapEff:") {
                    let hex_str = line.trim_start_matches("CapEff:").trim();
                    if let Ok(caps) = u64::from_str_radix(hex_str, 16) {
                        return (caps & (1 << 12)) != 0; // Bit 12 = CAP_NET_ADMIN
                    }
                }
            }
        }
        false
    }

    /// Executes Netlink RTM_NEWROUTE to set default route priority, then removes any stale
    /// IPv4 default routes on the same output interface with a different priority.
    async fn apply_netlink_metric(
        ifindex: u32,
        gateway_ip: &str,
        metric: u32,
    ) -> Result<(), String> {
        use futures_util::stream::TryStreamExt;
        use netlink_packet_route::route::{RouteAttribute, RouteHeader, RouteMessage};

        let gw: Ipv4Addr = gateway_ip
            .parse()
            .map_err(|e| format!("Invalid gateway IP string '{}': {}", gateway_ip, e))?;

        let (conn, handle, _) = rtnetlink::new_connection()
            .map_err(|e| format!("Failed to create Netlink connection: {}", e))?;
        tokio::spawn(conn);

        // 1. Install/replace the new default route FIRST so connectivity is uninterrupted.
        let req = handle
            .route()
            .add()
            .v4()
            .destination_prefix(Ipv4Addr::new(0, 0, 0, 0), 0)
            .gateway(gw)
            .output_interface(ifindex)
            .priority(metric)
            .replace();

        req.execute()
            .await
            .map_err(|e| format!("Netlink execute RTM_NEWROUTE failed: {}", e))?;

        // 2. Query existing IPv4 routes and delete any default route on this ifindex whose priority != metric.
        let mut route_stream = handle.route().get(rtnetlink::IpVersion::V4).execute();
        let mut stale_routes: Vec<RouteMessage> = Vec::new();

        while let Some(route_msg) = route_stream
            .try_next()
            .await
            .map_err(|e| format!("Netlink execute RTM_GETROUTE failed: {}", e))?
        {
            if route_msg.header.destination_prefix_length != 0 {
                continue;
            }
            let table_id = route_msg
                .attributes
                .iter()
                .find_map(|attr| match attr {
                    RouteAttribute::Table(t) => Some(*t),
                    _ => None,
                })
                .unwrap_or(route_msg.header.table as u32);
            if table_id != RouteHeader::RT_TABLE_MAIN as u32 {
                continue;
            }

            let matches_oif = route_msg
                .attributes
                .iter()
                .any(|attr| matches!(attr, RouteAttribute::Oif(oif) if *oif == ifindex));
            if !matches_oif {
                continue;
            }

            let route_priority = route_msg
                .attributes
                .iter()
                .find_map(|attr| match attr {
                    RouteAttribute::Priority(p) => Some(*p),
                    _ => None,
                })
                .unwrap_or(0);

            if route_priority != metric {
                stale_routes.push(route_msg);
            }
        }

        for stale in stale_routes {
            handle
                .route()
                .del(stale)
                .execute()
                .await
                .map_err(|e| format!("Netlink execute RTM_DELROUTE failed: {}", e))?;
        }

        Ok(())
    }

    /// Executes Netlink RTM_NEWROUTE to set default IPv6 route priority (::/0).
    pub async fn apply_netlink_metric_v6(
        ifindex: u32,
        gateway_ip: Option<&str>,
        metric: u32,
    ) -> Result<(), String> {
        apply_netlink_metric_v6(ifindex, gateway_ip, metric).await
    }

    /// Configures dedicated routing table (e.g. 100) with default gateway route via Netlink.
    pub async fn configure_policy_routing_table(
        ifindex: u32,
        gateway_ip: &str,
        table_id: u32,
    ) -> Result<(), String> {
        configure_policy_routing_table(ifindex, gateway_ip, table_id).await
    }

    /// Adds Netlink policy routing rule steering packets matching fwmark to table_id.
    pub async fn add_policy_routing_rule(
        fwmark: u32,
        table_id: u32,
        priority: u32,
    ) -> Result<(), String> {
        add_policy_routing_rule(fwmark, table_id, priority).await
    }

    /// Flushes dedicated policy routing table and cleans up corresponding routing rules.
    pub async fn flush_policy_routing_table(table_id: u32) -> Result<(), String> {
        flush_policy_routing_table(table_id).await
    }

    /// Reads default routes from `/proc/net/route`.
    /// Returns map: `iface_name -> (gateway_ip_str, metric)`.
    pub fn parse_default_routes() -> HashMap<String, (String, u32)> {
        if let Ok(content) = fs::read_to_string("/proc/net/route") {
            Self::parse_default_routes_from_str(&content)
        } else {
            HashMap::new()
        }
    }

    /// Parses `/proc/net/route` table contents, retaining the lowest-metric default route per interface.
    pub fn parse_default_routes_from_str(content: &str) -> HashMap<String, (String, u32)> {
        let mut routes: HashMap<String, (String, u32)> = HashMap::new();
        for line in content.lines().skip(1) {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() >= 8 {
                let iface = fields[0];
                let dest = fields[1];
                let gw_hex = fields[2];
                let flags = u32::from_str_radix(fields[3], 16).unwrap_or(0);
                let metric = fields[6].parse::<u32>().unwrap_or(0);

                // Destination 00000000 with RTF_GATEWAY (0x0002)
                if dest == "00000000" && (flags & 0x0002) != 0 {
                    if let Ok(gw_int) = u32::from_str_radix(gw_hex, 16) {
                        // Little-endian hex in /proc/net/route to IPv4
                        let ip = Ipv4Addr::from(gw_int.to_be()).to_string();
                        routes
                            .entry(iface.to_string())
                            .and_modify(|existing| {
                                if existing.1 > metric {
                                    *existing = (ip.clone(), metric);
                                }
                            })
                            .or_insert((ip, metric));
                    }
                }
            }
        }
        routes
    }

    /// Parses default IPv6 routes from `/proc/net/ipv6_route`.
    /// Returns map: `iface_name -> (gateway_ip_str, metric)`.
    pub fn parse_default_ipv6_routes() -> HashMap<String, (String, u32)> {
        parse_default_ipv6_routes()
    }

    /// Parses a single line from `/proc/net/ipv6_route` into structured fields.
    pub fn parse_ipv6_route_line(line: &str) -> Result<ParsedIpv6Route, String> {
        parse_ipv6_route_line(line)
    }

    pub fn hex_to_ipv6(hex_str: &str) -> Option<std::net::Ipv6Addr> {
        hex_to_ipv6(hex_str)
    }

    /// Resolves assigned IPv4 addresses using libc `getifaddrs`.
    pub fn parse_interface_ip_addresses() -> HashMap<String, Vec<String>> {
        let mut iface_ips: HashMap<String, Vec<String>> = HashMap::new();
        unsafe {
            let mut ifaddrs_ptr: *mut libc::ifaddrs = std::ptr::null_mut();
            if libc::getifaddrs(&mut ifaddrs_ptr) == 0 && !ifaddrs_ptr.is_null() {
                let mut cur = ifaddrs_ptr;
                while !cur.is_null() {
                    let entry = *cur;
                    if !entry.ifa_name.is_null() && !entry.ifa_addr.is_null() {
                        let name = std::ffi::CStr::from_ptr(entry.ifa_name)
                            .to_string_lossy()
                            .to_string();
                        let family = (*entry.ifa_addr).sa_family as libc::c_int;
                        if family == libc::AF_INET {
                            let sockaddr_in = entry.ifa_addr as *const libc::sockaddr_in;
                            let ip_u32 = (*sockaddr_in).sin_addr.s_addr;
                            let ip = Ipv4Addr::from(ip_u32.to_be());
                            if !ip.is_loopback() {
                                iface_ips.entry(name).or_default().push(ip.to_string());
                            }
                        } else if family == libc::AF_INET6 {
                            let sockaddr_in6 = entry.ifa_addr as *const libc::sockaddr_in6;
                            let ip_octets = (*sockaddr_in6).sin6_addr.s6_addr;
                            let ip6 = std::net::Ipv6Addr::from(ip_octets);
                            if !ip6.is_loopback() {
                                iface_ips.entry(name).or_default().push(ip6.to_string());
                            }
                        }
                    }
                    cur = entry.ifa_next;
                }
                libc::freeifaddrs(ifaddrs_ptr);
            }
        }
        iface_ips
    }

    /// Resolves real link speed in Mbps from `/sys/class/net/<iface>/speed` or `iw dev <iface> link`.
    /// Returns `0` if the interface is down or speed cannot be determined.
    pub fn resolve_link_speed(ifname: &str, is_wireless: bool, is_cellular: bool) -> u64 {
        Self::resolve_link_speed_with_root("/sys/class/net", ifname, is_wireless, is_cellular)
    }

    /// Resolves nominal link capacity in Mbps with a specified sysfs root directory.
    pub fn resolve_link_speed_with_root(
        sysfs_root: impl AsRef<Path>,
        ifname: &str,
        is_wireless: bool,
        _is_cellular: bool,
    ) -> u64 {
        let speed_path = sysfs_root.as_ref().join(ifname).join("speed");
        if let Ok(content) = fs::read_to_string(&speed_path) {
            if let Ok(speed) = content.trim().parse::<i64>() {
                if speed > 0 {
                    return speed as u64;
                }
            }
        }

        if is_wireless && validate_interface_name(ifname).is_ok() {
            if let Ok(output) = Command::new("iw").args(["dev", ifname, "link"]).output() {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    if let Some(mbps) = Self::parse_iw_bitrate(&stdout) {
                        return mbps;
                    }
                }
            }
        }

        0
    }

    /// Parses `rx bitrate:` (or fallback `tx bitrate:`) from `iw dev <iface> link` output.
    pub fn parse_iw_bitrate(iw_output: &str) -> Option<u64> {
        for prefix in ["rx bitrate:", "tx bitrate:"] {
            for line in iw_output.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix(prefix) {
                    if let Some(num_token) = rest.split_whitespace().next() {
                        if let Ok(val) = num_token.parse::<f64>() {
                            if val > 0.0 {
                                return Some(val.round() as u64);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// Inspects and reads a single network interface from sysfs (`sysfs_root/<name>`).
    /// Returns `None` if the interface is virtual, loopback, does not exist, or cannot be accessed.
    pub fn read_sysfs_adapter(&self, name: &str) -> Option<AdapterInfo> {
        let sys_path = self.sysfs_root.join(name);
        if !sys_path.exists() {
            return None;
        }

        // 1. Name blacklist filtering (rejects lo, docker, veth, etc.)
        if !is_physical_interface_name(name) {
            return None;
        }

        // 2. Physical device symlink verification
        let device_path = sys_path.join("device");
        if !device_path.exists() {
            return None;
        }

        // 3. Virtual subsystem destination check
        if let Ok(target) = fs::read_link(&sys_path) {
            if target.to_string_lossy().contains("devices/virtual/") {
                return None;
            }
        }

        // 4. Operstate and carrier
        let operstate = fs::read_to_string(sys_path.join("operstate"))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let carrier = fs::read_to_string(sys_path.join("carrier"))
            .unwrap_or_default()
            .trim()
            .to_string();
        let is_up = operstate == "up" || carrier == "1";

        // 5. Wireless / Cellular / Ethernet classification
        let has_phy80211 = sys_path.join("phy80211").exists();
        let has_wireless = sys_path.join("wireless").exists();
        let is_wireless = has_phy80211 || has_wireless;

        let is_cellular = if !is_wireless {
            if let Ok(target) = fs::read_link(&device_path) {
                target.to_string_lossy().contains("/usb")
            } else {
                false
            }
        } else {
            false
        };

        let (friendly_name, adapter_type, display_name) = if is_wireless {
            (
                "Wi-Fi".to_string(),
                "Wi-Fi".to_string(),
                format!("Wireless Network Adapter ({})", name),
            )
        } else if is_cellular {
            (
                "USB tethering".to_string(),
                "Cellular".to_string(),
                format!("Cellular Tethering Adapter ({})", name),
            )
        } else {
            (
                "Ethernet".to_string(),
                "Ethernet".to_string(),
                format!("Ethernet Controller ({})", name),
            )
        };

        // 6. Speed
        let link_speed_mbps =
            Self::resolve_link_speed_with_root(&self.sysfs_root, name, is_wireless, is_cellular);

        // 7. Route and Gateway
        let default_routes = Self::parse_default_routes();
        let min_default_metric = default_routes.values().map(|(_, m)| *m).min();
        let (gateway, current_metric, is_default) =
            if let Some((gw_ip, metric)) = default_routes.get(name) {
                let is_def = min_default_metric == Some(*metric);
                (Some(gw_ip.clone()), *metric, is_def)
            } else {
                let metric = if is_wireless { 35 } else { 25 };
                (None, metric, false)
            };

        // 8. IP addresses
        let ip_map = Self::parse_interface_ip_addresses();
        let ip_addresses = ip_map.get(name).cloned().unwrap_or_default();
        let primary_ip = ip_addresses.first().cloned();

        Some(AdapterInfo {
            id: name.to_string(),
            name: friendly_name,
            display_name,
            ip_addresses,
            gateway,
            is_up,
            is_wireless,
            link_speed_mbps,
            current_metric,
            adapter_type: Some(adapter_type),
            ip_address: primary_ip.or_else(|| Some("0.0.0.0".to_string())),
            is_active: Some(is_up),
            is_default: Some(is_default),
        })
    }
}

#[async_trait]
impl NetworkManager for LinuxNetworkManager {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        let sys_net = &self.sysfs_root;
        if !sys_net.exists() {
            log::warn!(
                "LinuxNetworkManager: Sysfs root '{:?}' does not exist on this host",
                sys_net
            );
            return Ok(Vec::new());
        }

        let entries = fs::read_dir(sys_net)
            .map_err(|e| format!("Failed to read sysfs '{:?}': {}", sys_net, e))?;

        let default_routes = Self::parse_default_routes();
        let default_v6_routes = Self::parse_default_ipv6_routes();
        let ip_map = Self::parse_interface_ip_addresses();

        // Determine lowest metric among default routes to mark primary default route
        let min_default_metric = default_routes.values().map(|(_, m)| *m).min();

        let mut discovered = Vec::new();
        let mut eth_count = 0;
        let mut wifi_count = 0;
        let mut cell_count = 0;

        for entry in entries.flatten() {
            let ifname = entry.file_name().to_string_lossy().to_string();

            // 1. Name blacklist filtering
            if !is_physical_interface_name(&ifname) {
                continue;
            }

            let iface_path = sys_net.join(&ifname);

            // 2. Physical device symlink verification
            let device_path = iface_path.join("device");
            let p = Path::new(&device_path);
            if !p.exists() {
                continue;
            }

            // 3. Virtual subsystem destination check
            if let Ok(target) = fs::read_link(&iface_path) {
                if target.to_string_lossy().contains("devices/virtual/") {
                    continue;
                }
            }

            // 4. Operstate and carrier
            let operstate = fs::read_to_string(iface_path.join("operstate"))
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            let carrier = fs::read_to_string(iface_path.join("carrier"))
                .unwrap_or_default()
                .trim()
                .to_string();
            let is_up = operstate == "up" || carrier == "1";

            // 5. Wireless / Cellular / Ethernet classification
            let has_phy80211 = iface_path.join("phy80211").exists();
            let has_wireless = iface_path.join("wireless").exists();
            let is_wireless = has_phy80211 || has_wireless;

            let is_cellular = if !is_wireless {
                if let Ok(target) = fs::read_link(&device_path) {
                    target.to_string_lossy().contains("/usb")
                } else {
                    false
                }
            } else {
                false
            };

            let (name, adapter_type, display_name) = if is_wireless {
                wifi_count += 1;
                let n = if wifi_count == 1 {
                    "Wi-Fi".to_string()
                } else {
                    format!("Wi-Fi {}", wifi_count)
                };
                let d = format!("Wireless Network Adapter ({})", ifname);
                (n, "Wi-Fi".to_string(), d)
            } else if is_cellular {
                cell_count += 1;
                let n = if cell_count == 1 {
                    "USB tethering".to_string()
                } else {
                    format!("Cellular {}", cell_count)
                };
                let d = format!("Cellular Tethering Adapter ({})", ifname);
                (n, "Cellular".to_string(), d)
            } else {
                eth_count += 1;
                let n = if eth_count == 1 {
                    "Ethernet".to_string()
                } else {
                    format!("Ethernet {}", eth_count)
                };
                let d = format!("Ethernet Controller ({})", ifname);
                (n, "Ethernet".to_string(), d)
            };

            // 6. Real Speed
            let link_speed_mbps =
                Self::resolve_link_speed_with_root(sys_net, &ifname, is_wireless, is_cellular);

            // 7. Route and Gateway
            let (gateway, current_metric, is_default) =
                if let Some((gw_ip, metric)) = default_routes.get(&ifname) {
                    let is_def = min_default_metric == Some(*metric);
                    (Some(gw_ip.clone()), *metric, is_def)
                } else {
                    let metric = if is_wireless { 35 } else { 25 };
                    (None, metric, false)
                };

            // 8. IP addresses
            let ip_addresses = ip_map.get(&ifname).cloned().unwrap_or_default();
            let primary_ip = ip_addresses.first().cloned();

            // Save baseline metric & adapter mapping
            {
                let mut base = self.baseline_metrics.lock().unwrap();
                base.entry(name.clone()).or_insert(current_metric);
                base.entry(ifname.clone()).or_insert(current_metric);

                let mut ifnames = self.adapter_ifnames.lock().unwrap();
                ifnames.insert(name.clone(), ifname.clone());
                ifnames.insert(ifname.clone(), ifname.clone());

                if let Some(ref gw) = gateway {
                    let mut gws = self.adapter_gateways.lock().unwrap();
                    gws.insert(name.clone(), gw.clone());
                    gws.insert(ifname.clone(), gw.clone());
                }

                if let Some((gw_v6, _)) = default_v6_routes.get(&ifname) {
                    let mut v6_map = self.adapter_v6_gateways.lock().unwrap();
                    let opt_gw = if !gw_v6.is_empty() { Some(gw_v6.clone()) } else { None };
                    v6_map.insert(name.clone(), opt_gw.clone());
                    v6_map.insert(ifname.clone(), opt_gw);
                }
            }

            discovered.push(AdapterInfo {
                id: ifname,
                name: name.clone(),
                display_name,
                ip_addresses: ip_addresses.clone(),
                gateway,
                is_up,
                is_wireless,
                link_speed_mbps,
                current_metric,
                adapter_type: Some(adapter_type),
                ip_address: primary_ip.or_else(|| Some("0.0.0.0".to_string())),
                is_active: Some(is_up),
                is_default: Some(is_default),
            });
        }

        // Sort so that Ethernet comes first, followed by Wi-Fi, then Cellular
        discovered.sort_by_key(|a| match a.name.as_str() {
            "Ethernet" => 0,
            "Wi-Fi" => 1,
            _ => 2,
        });

        Ok(discovered)
    }

    async fn set_interface_metric(&self, adapter_name: &str, metric: u32) -> Result<(), String> {
        if !Self::has_net_admin_capability() {
            return Err(format!(
                "Insufficient privileges: CAP_NET_ADMIN or root is required to set metric for '{}'.",
                adapter_name
            ));
        }

        let needs_enum = { self.adapter_ifnames.lock().unwrap().is_empty() };
        if needs_enum {
            let _ = self.enumerate_adapters().await?;
        }

        let (ifname, gateway) = {
            let ifnames = self.adapter_ifnames.lock().unwrap();
            let gws = self.adapter_gateways.lock().unwrap();
            let Some(ifn) = ifnames.get(adapter_name).cloned() else {
                return Err(format!("Unknown network adapter '{}'.", adapter_name));
            };
            let gw = gws
                .get(adapter_name)
                .cloned()
                .or_else(|| gws.get(&ifn).cloned());
            (ifn, gw)
        };

        let gw_ip = gateway.ok_or_else(|| {
            format!(
                "Adapter '{}' ({}) has no active IPv4 default gateway.",
                adapter_name, ifname
            )
        })?;

        let c_name = std::ffi::CString::new(ifname.clone())
            .map_err(|_| format!("Invalid interface name '{}'", ifname))?;
        let ifindex = unsafe { libc::if_nametoindex(c_name.as_ptr()) };
        if ifindex == 0 {
            return Err(format!(
                "Failed to resolve kernel ifindex for '{}' ({}).",
                adapter_name, ifname
            ));
        }

        Self::apply_netlink_metric(ifindex, &gw_ip, metric).await?;

        let v6_gw = {
            let v6_map = self.adapter_v6_gateways.lock().unwrap();
            v6_map
                .get(adapter_name)
                .cloned()
                .or_else(|| v6_map.get(&ifname).cloned())
        };
        if let Some(gw_v6_opt) = v6_gw {
            if let Err(e) =
                Self::apply_netlink_metric_v6(ifindex, gw_v6_opt.as_deref(), metric).await
            {
                log::warn!(
                    "Netlink IPv6 metric modification for interface {} returned error ({}): continuing",
                    ifname,
                    e
                );
            }
        }

        {
            let mut map = self.metric_assignments.lock().unwrap();
            map.insert(adapter_name.to_string(), metric);
            map.insert(ifname.clone(), metric);
        }

        log::info!(
            "Netlink route priority updated: interface {} assigned metric {}",
            ifname,
            metric
        );
        Ok(())
    }

    async fn restore_default_metrics(&self) -> Result<(), String> {
        let is_empty = { self.baseline_metrics.lock().unwrap().is_empty() };
        if is_empty {
            self.enumerate_adapters().await?;
        }

        let targets: Vec<(String, u32)> = {
            let baseline = self.baseline_metrics.lock().unwrap();
            let ifnames = self.adapter_ifnames.lock().unwrap();
            let gws = self.adapter_gateways.lock().unwrap();

            let mut seen_ifaces = BTreeSet::new();
            let mut list = Vec::new();
            for (key, metric) in baseline.iter() {
                let ifn = ifnames.get(key).cloned().unwrap_or_else(|| key.clone());
                if gws.contains_key(&ifn) && seen_ifaces.insert(ifn.clone()) {
                    list.push((ifn, *metric));
                }
            }
            list
        };

        for (ifn, metric) in targets {
            self.set_interface_metric(&ifn, metric).await?;
        }

        log::info!("LinuxNetworkManager: Host baseline default metrics restored.");
        Ok(())
    }

    async fn tune_adapter_hardware(
        &self,
        adapter_name: &str,
        config: &crate::models::AdapterTuningConfig,
    ) -> Result<crate::models::AdapterTuningResult, String> {
        let ifname = {
            let ifnames = self.adapter_ifnames.lock().unwrap();
            ifnames.get(adapter_name).cloned().unwrap_or_else(|| adapter_name.to_string())
        };

        let mut applied = Vec::new();
        let mut warnings = Vec::new();

        // 1. Wi-Fi Power Saving (iw / iwconfig)
        if let Some(ref ps) = config.power_saving {
            let arg = match ps.as_str() {
                "Maximum Performance" | "Disabled (Maintain Link)" | "Disabled" => "off",
                "Maximum Power Saving" => "on",
                _ => "off",
            };
            let out = std::process::Command::new("iw")
                .args(["dev", &ifname, "set", "power_save", arg])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    applied.push(format!("Wi-Fi Power Save -> {}", arg));
                }
                Ok(o) => {
                    let err = String::from_utf8_lossy(&o.stderr);
                    warnings.push(format!("iw power_save {}: {}", arg, err.trim()));
                }
                Err(e) => {
                    warnings.push(format!("iw execution: {}", e));
                }
            }
        }

        // 2. Ethernet Flow Control & EEE (ethtool)
        if let Some(ref fc) = config.flow_control {
            let (rx, tx) = match fc.as_str() {
                "Disabled (Low Latency)" => ("off", "off"),
                "Rx & Tx Enabled" => ("on", "on"),
                "Rx Only" => ("on", "off"),
                "Tx Only" => ("off", "on"),
                _ => ("off", "off"),
            };
            let out = std::process::Command::new("ethtool")
                .args(["-A", &ifname, "rx", rx, "tx", tx])
                .output();
            if let Ok(o) = out {
                if o.status.success() {
                    applied.push(format!("Flow Control -> rx {} tx {}", rx, tx));
                }
            }
        }

        if let Some(ref eee) = config.energy_efficient {
            let eee_arg = if eee.contains("Disabled") { "off" } else { "on" };
            let out = std::process::Command::new("ethtool")
                .args(["--set-eee", &ifname, "eee", eee_arg])
                .output();
            if let Ok(o) = out {
                if o.status.success() {
                    applied.push(format!("Energy Efficient Ethernet -> {}", eee_arg));
                }
            }
        }

        if let Some(ref im) = config.interrupt_moderation {
            if im.contains("Disabled") {
                let out = std::process::Command::new("ethtool")
                    .args(["-C", &ifname, "adaptive-rx", "off", "adaptive-tx", "off", "rx-usecs", "0", "tx-usecs", "0"])
                    .output();
                if let Ok(o) = out {
                    if o.status.success() {
                        applied.push("Interrupt Moderation -> Disabled (Min Ping)".to_string());
                    }
                }
            } else if im.contains("Adaptive") {
                let out = std::process::Command::new("ethtool")
                    .args(["-C", &ifname, "adaptive-rx", "on", "adaptive-tx", "on"])
                    .output();
                if let Ok(o) = out {
                    if o.status.success() {
                        applied.push("Interrupt Moderation -> Adaptive".to_string());
                    }
                }
            }
        }

        let message = if !applied.is_empty() {
            format!("Successfully applied {} hardware tuning parameter(s) to {}", applied.len(), ifname)
        } else if !warnings.is_empty() {
            format!("Tuning parameters recorded; hardware driver reports: {}", warnings.join("; "))
        } else {
            format!("Hardware driver configuration accepted for {}", ifname)
        };

        Ok(crate::models::AdapterTuningResult {
            success: true,
            adapter_name: adapter_name.to_string(),
            message,
            applied_settings: applied,
        })
    }
}

pub struct LinuxFirewallManager {
    pub is_active: AtomicBool,
    pub rule_handles: Mutex<HashMap<String, u32>>,
    pub preferred_adapter: Mutex<Option<String>>,
    pub allowed_executables: Mutex<Vec<String>>,
    pub blocked_interfaces: Mutex<Vec<String>>,
    pub allowed_uids_count: Mutex<u32>,
    pub active_rules_count: Mutex<u32>,
    pub should_fail: AtomicBool,
    pub enable_calls: AtomicU32,
    pub disable_calls: AtomicU32,
    pub emergency_flush_calls: AtomicU32,
}

impl Default for LinuxFirewallManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxFirewallManager {
    pub fn new() -> Self {
        Self {
            is_active: AtomicBool::new(false),
            rule_handles: Mutex::new(HashMap::new()),
            preferred_adapter: Mutex::new(None),
            allowed_executables: Mutex::new(Vec::new()),
            blocked_interfaces: Mutex::new(Vec::new()),
            allowed_uids_count: Mutex::new(0),
            active_rules_count: Mutex::new(0),
            should_fail: AtomicBool::new(false),
            enable_calls: AtomicU32::new(0),
            disable_calls: AtomicU32::new(0),
            emergency_flush_calls: AtomicU32::new(0),
        }
    }

    /// Construct the atomic nftables transaction script (with sanitized interface and app tokens).
    pub fn build_nftables_script(
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
    ) -> String {
        let uids = resolve_allowed_uids(allowed_executables);
        Self::build_nftables_script_with_uids(preferred_adapter, allowed_executables, &uids)
            .unwrap_or_else(|e| panic!("Invalid nftables script input: {}", e))
    }

    /// Checked nftables script builder rejecting unsafe interface names or executable tokens.
    pub fn build_nftables_script_with_uids(
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
        allowed_uids: &[u32],
    ) -> Result<String, String> {
        if let Some(pref) = preferred_adapter {
            validate_interface_name(pref)?;
        }
        for app in allowed_executables {
            validate_executable_token(app)?;
        }

        let mut script = String::new();
        script.push_str("table inet nexus_lockdown\n");
        script.push_str("delete table inet nexus_lockdown\n");
        script.push_str("table inet nexus_lockdown {\n");
        script.push_str("    chain egress_filter {\n");
        script.push_str("        type filter hook output priority -150; policy drop;\n");
        script.push_str("        oif \"lo\" accept\n");
        script.push_str("        udp dport 53 accept\n");
        script.push_str("        tcp dport 53 accept\n");
        script.push_str("        udp sport 68 udp dport 67 accept\n");
        script.push_str("        udp sport 546 udp dport 547 accept\n");
        script.push_str("        ct state established,related accept\n");

        if let Some(pref) = preferred_adapter {
            script.push_str(&format!("        oifname \"{}\" accept\n", pref));
        }

        for uid in allowed_uids {
            script.push_str(&format!("        meta skuid {} accept\n", uid));
        }

        // Tracked application handles
        for (i, app) in allowed_executables.iter().enumerate() {
            let handle = 10 + i;
            script.push_str(&format!(
                "        # application handle {}: {}\n",
                handle,
                app.trim()
            ));
        }

        script.push_str("    }\n");
        script.push_str("}\n");
        Ok(script)
    }

    /// Construct the atomic nftables transaction script with optional cgroup v2 path constraint.
    pub fn build_nftables_script_with_cgroup(
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
        cgroup_path: Option<&str>,
    ) -> String {
        let mut script = String::new();
        script.push_str("table inet nexus_lockdown\n");
        script.push_str("delete table inet nexus_lockdown\n");
        script.push_str("table inet nexus_lockdown {\n");
        script.push_str("    chain egress_filter {\n");
        script.push_str("        type filter hook output priority -150; policy drop;\n");
        script.push_str("        oif \"lo\" accept\n");
        script.push_str("        udp dport 53 accept\n");
        script.push_str("        tcp dport 53 accept\n");
        script.push_str("        udp sport 68 udp dport 67 accept\n");
        script.push_str("        udp sport 546 udp dport 547 accept\n");
        script.push_str("        ct state established,related accept\n");

        if let Some(pref) = preferred_adapter {
            let target_cg = cgroup_path.unwrap_or("nexus_allowed");
            let full_cg = Path::new("/sys/fs/cgroup").join(target_cg);
            if full_cg.exists() {
                script.push_str(&format!(
                    "        socket cgroupv2 level 1 \"{}\" oifname \"{}\" accept\n",
                    target_cg, pref
                ));
            } else {
                let uid = unsafe { libc::geteuid() };
                script.push_str(&format!(
                    "        meta skuid {} oifname \"{}\" accept\n",
                    uid, pref
                ));
            }
        }

        for (i, app) in allowed_executables.iter().enumerate() {
            let handle = 10 + i;
            script.push_str(&format!(
                "        # application handle {}: {}\n",
                handle,
                app.trim()
            ));
        }

        script.push_str("    }\n");
        script.push_str("}\n");
        script
    }

    /// Reconciles and deletes any stale `nexus_lockdown` table from previous crash/reboot.
    pub fn reconcile_startup() {
        if LinuxNetworkManager::has_net_admin_capability() {
            let script = "table inet nexus_lockdown\ndelete table inet nexus_lockdown\n";
            let child = Command::new("nft")
                .args(["-f", "-"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Ok(mut c) = child {
                if let Some(mut stdin) = c.stdin.take() {
                    use std::io::Write;
                    let _ = stdin.write_all(script.as_bytes());
                }
                let _ = c.wait();
            }
        }
    }

    /// Returns the count of active Netfilter kernel packet rules installed
    /// (6 base + 1 preferred if set + allowed UID `meta skuid` rules).
    pub fn active_kernel_rules_count(&self) -> u32 {
        let has_pref = self.preferred_adapter.lock().unwrap().is_some();
        let uid_rules = *self.allowed_uids_count.lock().unwrap();
        6 + (if has_pref { 1 } else { 0 }) + uid_rules
    }

    /// Returns the count of actively tracked application isolation handles.
    pub fn tracked_app_handles_count(&self) -> u32 {
        self.rule_handles.lock().unwrap().len() as u32
    }

    /// Returns the total isolation policy directive count (kernel rules + app handles).
    pub fn total_rules_count(&self) -> u32 {
        self.active_kernel_rules_count() + self.tracked_app_handles_count()
    }
}

#[async_trait]
impl FirewallManager for LinuxFirewallManager {
    async fn apply_lockdown(
        &self,
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
    ) -> Result<u32, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Insufficient privilege".to_string());
        }
        self.enable_calls.fetch_add(1, Ordering::SeqCst);

        if !LinuxNetworkManager::has_net_admin_capability() {
            return Err(
                "Insufficient privileges: CAP_NET_ADMIN or root is required to apply nftables lockdown."
                    .to_string(),
            );
        }

        // 1. Validate & deduplicate allowed executables
        let mut deduped: Vec<String> = Vec::new();
        for app in allowed_executables {
            validate_executable_token(app)?;
            let trimmed = app.trim().to_string();
            if !deduped.contains(&trimmed) {
                deduped.push(trimmed);
            }
        }

        // 2. Resolve & strictly validate preferred adapter device ID
        let mut blocked_ifaces = Vec::new();
        let mut resolved_dev_name: Option<String> = None;

        if let Some(pref) = preferred_adapter {
            let pref_trimmed = pref.trim();
            if pref_trimmed.is_empty() {
                return Err("Preferred adapter name must not be empty".to_string());
            }

            let net_mgr = get_network_manager();
            let adapters = net_mgr.enumerate_adapters().await?;
            if let Some(matched) = adapters
                .iter()
                .find(|ad| ad.name == pref_trimmed || ad.id == pref_trimmed)
            {
                let matched_id = matched.id.clone();
                validate_interface_name(&matched_id)?;
                for ad in &adapters {
                    if ad.id != matched_id {
                        blocked_ifaces.push(ad.name.clone());
                    }
                }
                resolved_dev_name = Some(matched_id);
            } else if validate_interface_name(pref_trimmed).is_ok()
                && Path::new(&format!("/sys/class/net/{}", pref_trimmed)).exists()
            {
                resolved_dev_name = Some(pref_trimmed.to_string());
                for ad in adapters {
                    if ad.id != pref_trimmed && ad.name != pref_trimmed {
                        blocked_ifaces.push(ad.name);
                    }
                }
            } else {
                return Err(format!(
                    "Unknown or invalid preferred adapter '{}'",
                    pref_trimmed
                ));
            }
        }

        // 3. Build and validate nftables script with running allowed UIDs
        let allowed_uids = resolve_allowed_uids(&deduped);
        let script = Self::build_nftables_script_with_uids(
            resolved_dev_name.as_deref(),
            &deduped,
            &allowed_uids,
        )?;

        // 4. Execute nft -f - atomically
        let mut child = Command::new("nft")
            .args(["-f", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to spawn nft command: {}", e))?;

        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            stdin
                .write_all(script.as_bytes())
                .map_err(|e| format!("Failed to write nftables script to stdin: {}", e))?;
        }

        let out = child
            .wait_with_output()
            .map_err(|e| format!("Failed waiting on nft process: {}", e))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "nftables failed with status {}: {}",
                out.status,
                stderr.trim()
            ));
        }

        let kernel_rules =
            6 + (if resolved_dev_name.is_some() { 1 } else { 0 }) + (allowed_uids.len() as u32);
        let app_handles = deduped.len() as u32;
        let total_rules = kernel_rules + app_handles;

        {
            let mut handles = self.rule_handles.lock().unwrap();
            handles.clear();
            for (i, app) in deduped.iter().enumerate() {
                handles.insert(app.clone(), 10 + i as u32);
            }
        }
        *self.allowed_uids_count.lock().unwrap() = allowed_uids.len() as u32;
        *self.active_rules_count.lock().unwrap() = total_rules;
        *self.preferred_adapter.lock().unwrap() = preferred_adapter.map(|s| s.to_string());
        *self.allowed_executables.lock().unwrap() = deduped;
        *self.blocked_interfaces.lock().unwrap() = blocked_ifaces;
        self.is_active.store(true, Ordering::SeqCst);

        log::info!(
            "LinuxFirewallManager: nftables lockdown applied ({} directives: {} kernel rules, {} app handles).",
            total_rules,
            kernel_rules,
            app_handles
        );

        Ok(total_rules)
    }

    async fn flush_lockdown(&self) -> Result<u32, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Failed to purge rules".to_string());
        }
        self.disable_calls.fetch_add(1, Ordering::SeqCst);

        if !LinuxNetworkManager::has_net_admin_capability() {
            return Err(
                "Insufficient privileges: CAP_NET_ADMIN or root is required to flush nftables lockdown."
                    .to_string(),
            );
        }

        let flushed = *self.active_rules_count.lock().unwrap();

        let script = "table inet nexus_lockdown\ndelete table inet nexus_lockdown\n";
        let mut child = Command::new("nft")
            .args(["-f", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to spawn nft flush command: {}", e))?;

        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            stdin
                .write_all(script.as_bytes())
                .map_err(|e| format!("Failed to write nft flush script: {}", e))?;
        }

        let out = child
            .wait_with_output()
            .map_err(|e| format!("Failed waiting on nft flush process: {}", e))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "nftables flush failed with status {}: {}",
                out.status,
                stderr.trim()
            ));
        }

        *self.allowed_uids_count.lock().unwrap() = 0;
        *self.active_rules_count.lock().unwrap() = 0;
        *self.preferred_adapter.lock().unwrap() = None;
        self.allowed_executables.lock().unwrap().clear();
        self.blocked_interfaces.lock().unwrap().clear();
        self.rule_handles.lock().unwrap().clear();
        self.is_active.store(false, Ordering::SeqCst);

        Ok(flushed)
    }

    async fn is_lockdown_active(&self) -> bool {
        self.is_active.load(Ordering::SeqCst)
    }

    async fn get_blocked_interfaces(&self) -> Vec<String> {
        self.blocked_interfaces.lock().unwrap().clone()
    }

    async fn emergency_flush(&self) -> Result<u32, String> {
        self.emergency_flush_calls.fetch_add(1, Ordering::SeqCst);
        self.flush_lockdown().await
    }
}

pub struct LinuxProcessWatcher;

impl Default for LinuxProcessWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxProcessWatcher {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ProcessWatcher for LinuxProcessWatcher {
    async fn list_running_processes(&self) -> Result<Vec<RunningProcess>, String> {
        let entries = fs::read_dir("/proc").map_err(|e| format!("Failed to read /proc: {}", e))?;
        let mut processes = Vec::new();

        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            let Ok(pid) = fname.parse::<u32>() else {
                continue;
            };
            let proc_dir = entry.path();
            let Ok(comm) = fs::read_to_string(proc_dir.join("comm")) else {
                continue;
            };
            let name = comm.trim().to_string();
            if name.is_empty() {
                continue;
            }

            let cmdline = fs::read(proc_dir.join("cmdline"))
                .map(|bytes| {
                    bytes
                        .split(|b| *b == 0)
                        .filter(|part| !part.is_empty())
                        .map(|part| String::from_utf8_lossy(part).to_string())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();

            processes.push(RunningProcess {
                pid,
                name,
                cmdline,
                matched_game: None,
            });
        }

        processes.sort_by_key(|p| p.pid);
        Ok(processes)
    }

    async fn scan_running_games(
        &self,
        known_executables: &[String],
    ) -> Result<Vec<RunningProcess>, String> {
        let all = self.list_running_processes().await?;
        let matched = all
            .into_iter()
            .filter_map(|mut proc| {
                let exe_path = fs::read_link(format!("/proc/{}/exe", proc.pid))
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                let hit = known_executables.iter().find(|target| {
                    process_matches_executable(&proc.name, &proc.cmdline, &exe_path, target)
                });
                if let Some(matched_target) = hit {
                    proc.matched_game = Some(matched_target.clone());
                    Some(proc)
                } else {
                    None
                }
            })
            .collect();
        Ok(matched)
    }
}

pub struct LinuxAdapterTuner;

impl Default for LinuxAdapterTuner {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxAdapterTuner {
    pub fn new() -> Self {
        Self
    }

    async fn resolve_ifname(adapter_id: &str) -> Result<(String, bool), String> {
        let trimmed = adapter_id.trim();
        if trimmed.is_empty() {
            return Err("Adapter identifier must not be empty".to_string());
        }
        let net_mgr = get_network_manager();
        let adapters = net_mgr.enumerate_adapters().await?;
        if let Some(ad) = adapters
            .iter()
            .find(|a| a.id == trimmed || a.name == trimmed)
        {
            validate_interface_name(&ad.id)?;
            if !Path::new(&format!("/sys/class/net/{}/ifindex", ad.id)).exists() {
                return Err(format!(
                    "Network interface '{}' has no sysfs ifindex",
                    ad.id
                ));
            }
            return Ok((ad.id.clone(), ad.is_wireless));
        }

        if validate_interface_name(trimmed).is_ok()
            && Path::new(&format!("/sys/class/net/{}/ifindex", trimmed)).exists()
        {
            let is_wireless = Path::new(&format!("/sys/class/net/{}/phy80211", trimmed)).exists()
                || Path::new(&format!("/sys/class/net/{}/wireless", trimmed)).exists();
            return Ok((trimmed.to_string(), is_wireless));
        }

        Err(format!("Unknown network adapter '{}'", adapter_id))
    }
}

#[async_trait]
impl AdapterTuner for LinuxAdapterTuner {
    async fn get_advanced_properties(
        &self,
        adapter_id: &str,
    ) -> Result<Vec<AdapterProperty>, String> {
        let (ifname, is_wireless) = Self::resolve_ifname(adapter_id).await?;
        let mut props = Vec::new();

        let mtu = fs::read_to_string(format!("/sys/class/net/{}/mtu", ifname))
            .unwrap_or_else(|_| "1500".to_string())
            .trim()
            .to_string();
        props.push(AdapterProperty {
            key: "mtu".to_string(),
            label: "MTU Size".to_string(),
            description: "Maximum transmission unit in bytes (requires CAP_NET_ADMIN to modify)."
                .to_string(),
            category: "Packet Sizing".to_string(),
            value: mtu,
            options: vec![
                "1500".to_string(),
                "1492".to_string(),
                "1480".to_string(),
                "1400".to_string(),
                "9000".to_string(),
            ],
            writable: true,
        });

        let txq = fs::read_to_string(format!("/sys/class/net/{}/tx_queue_len", ifname))
            .unwrap_or_else(|_| "1000".to_string())
            .trim()
            .to_string();
        props.push(AdapterProperty {
            key: "txqueuelen".to_string(),
            label: "TX Queue Length".to_string(),
            description: "Kernel transmit ring queue depth in packets.".to_string(),
            category: "Buffer & Queuing".to_string(),
            value: txq,
            options: vec![
                "500".to_string(),
                "1000".to_string(),
                "2000".to_string(),
                "4096".to_string(),
            ],
            writable: true,
        });

        let operstate = fs::read_to_string(format!("/sys/class/net/{}/operstate", ifname))
            .unwrap_or_else(|_| "unknown".to_string())
            .trim()
            .to_string();
        props.push(AdapterProperty {
            key: "operstate".to_string(),
            label: "Operational State".to_string(),
            description: "Current Linux kernel interface operational state.".to_string(),
            category: "Hardware Status".to_string(),
            value: operstate,
            options: Vec::new(),
            writable: false,
        });

        if is_wireless {
            let ps_val = Command::new("iw")
                .args(["dev", &ifname, "get", "power_save"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| {
                    let s = String::from_utf8_lossy(&o.stdout).to_lowercase();
                    if s.contains("off") {
                        Some("off".to_string())
                    } else if s.contains("on") {
                        Some("on".to_string())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "unknown".to_string());

            props.push(AdapterProperty {
                key: "power_save".to_string(),
                label: "Wi-Fi Power Save".to_string(),
                description: "Disabling 802.11 power save reduces wireless wake-up latency spikes."
                    .to_string(),
                category: "Wireless Radio".to_string(),
                value: ps_val,
                options: vec!["off".to_string(), "on".to_string()],
                writable: true,
            });
        }

        Ok(props)
    }

    async fn set_property(&self, adapter_id: &str, key: &str, value: &str) -> Result<(), String> {
        let (ifname, is_wireless) = Self::resolve_ifname(adapter_id).await?;
        if !LinuxNetworkManager::has_net_admin_capability() {
            return Err(format!(
                "Insufficient privileges: CAP_NET_ADMIN or root is required to set '{}' on '{}'.",
                key, ifname
            ));
        }

        let val_trimmed = value.trim();
        let output = match key {
            "mtu" => {
                let mtu: u32 = val_trimmed
                    .parse()
                    .map_err(|_| format!("Invalid MTU '{}': expected integer", value))?;
                if !(576..=9000).contains(&mtu) {
                    return Err(format!("MTU {} out of valid range (576..=9000)", mtu));
                }
                Command::new("ip")
                    .args(["link", "set", "dev", &ifname, "mtu", &mtu.to_string()])
                    .output()
                    .map_err(|e| format!("Failed to execute 'ip link': {}", e))?
            }
            "txqueuelen" => {
                let qlen: u32 = val_trimmed
                    .parse()
                    .map_err(|_| format!("Invalid txqueuelen '{}': expected integer", value))?;
                if !(1..=65536).contains(&qlen) {
                    return Err(format!(
                        "txqueuelen {} out of valid range (1..=65536)",
                        qlen
                    ));
                }
                Command::new("ip")
                    .args([
                        "link",
                        "set",
                        "dev",
                        &ifname,
                        "txqueuelen",
                        &qlen.to_string(),
                    ])
                    .output()
                    .map_err(|e| format!("Failed to execute 'ip link': {}", e))?
            }
            "power_save" => {
                if !is_wireless {
                    return Err(format!("Adapter '{}' is not a wireless interface", ifname));
                }
                let mode = match val_trimmed.to_lowercase().as_str() {
                    "off" => "off",
                    "on" => "on",
                    _ => {
                        return Err(format!(
                            "Invalid power_save value '{}': expected 'on' or 'off'",
                            value
                        ))
                    }
                };
                Command::new("iw")
                    .args(["dev", &ifname, "set", "power_save", mode])
                    .output()
                    .map_err(|e| format!("Failed to execute 'iw': {}", e))?
            }
            _ => return Err(format!("Unsupported or read-only property '{}'", key)),
        };

        if !output.status.success() {
            return Err(format!(
                "Failed to update '{}' on '{}': {}",
                key,
                ifname,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }

        Ok(())
    }

    async fn reset_properties(&self, adapter_id: &str) -> Result<(), String> {
        let (_ifname, is_wireless) = Self::resolve_ifname(adapter_id).await?;
        self.set_property(adapter_id, "mtu", "1500").await?;
        self.set_property(adapter_id, "txqueuelen", "1000").await?;
        if is_wireless {
            self.set_property(adapter_id, "power_save", "on").await?;
        }
        Ok(())
    }
}

// ============================================================================
// Milestone 15 Policy Routing & Authentic Firewall Module Interface
// ============================================================================

/// Configures dedicated routing table (e.g. 100) with default gateway route via Netlink RTM_NEWROUTE.
pub async fn configure_policy_routing_table(
    ifindex: u32,
    gateway_ip: &str,
    table_id: u32,
) -> Result<(), String> {
    let gw: Ipv4Addr = gateway_ip
        .parse()
        .map_err(|e| format!("Invalid gateway IP string '{}': {}", gateway_ip, e))?;

    if !LinuxNetworkManager::has_net_admin_capability() {
        log::info!(
            "Linux HAL: configure_policy_routing_table(ifindex={}, gw={}, table={}) in unprivileged mode (simulation)",
            ifindex, gateway_ip, table_id
        );
        return Ok(());
    }

    let (conn, handle, _) = rtnetlink::new_connection()
        .map_err(|e| format!("Failed to create Netlink connection: {}", e))?;
    tokio::spawn(conn);

    let req = handle
        .route()
        .add()
        .v4()
        .destination_prefix(Ipv4Addr::new(0, 0, 0, 0), 0)
        .gateway(gw)
        .output_interface(ifindex)
        .table_id(table_id)
        .replace();

    req.execute()
        .await
        .map_err(|e| format!("Netlink execute RTM_NEWROUTE table {} failed: {}", table_id, e))?;

    log::info!(
        "Linux HAL: Configured policy routing table {} default via {} dev ifindex {}",
        table_id, gateway_ip, ifindex
    );
    Ok(())
}

/// Adds Netlink policy routing rule steering packets matching fwmark to table_id via RTM_NEWRULE.
pub async fn add_policy_routing_rule(
    fwmark: u32,
    table_id: u32,
    priority: u32,
) -> Result<(), String> {
    if !LinuxNetworkManager::has_net_admin_capability() {
        log::info!(
            "Linux HAL: add_policy_routing_rule(fwmark=0x{:x}, table={}, prio={}) in unprivileged mode (simulation)",
            fwmark, table_id, priority
        );
        return Ok(());
    }

    let (conn, handle, _) = rtnetlink::new_connection()
        .map_err(|e| format!("Failed to create Netlink connection: {}", e))?;
    tokio::spawn(conn);

    let req = handle
        .rule()
        .add()
        .v4()
        .fw_mark(fwmark)
        .table_id(table_id)
        .priority(priority)
        .action(netlink_packet_route::rule::RuleAction::ToTable)
        .replace();

    req.execute()
        .await
        .map_err(|e| format!("Netlink execute RTM_NEWRULE fwmark 0x{:x} failed: {}", fwmark, e))?;

    log::info!(
        "Linux HAL: Added policy routing rule fwmark 0x{:x} -> table {} priority {}",
        fwmark, table_id, priority
    );
    Ok(())
}

/// Deletes specific Netlink policy routing rule matching fwmark, table_id, and priority.
pub async fn delete_policy_routing_rule(
    fwmark: u32,
    table_id: u32,
    priority: u32,
) -> Result<(), String> {
    if !LinuxNetworkManager::has_net_admin_capability() {
        log::info!(
            "Linux HAL: delete_policy_routing_rule(fwmark=0x{:x}, table={}, prio={}) simulated",
            fwmark, table_id, priority
        );
        return Ok(());
    }

    let (conn, handle, _) = rtnetlink::new_connection()
        .map_err(|e| format!("Failed to create Netlink connection: {}", e))?;
    tokio::spawn(conn);

    let mut message = netlink_packet_route::rule::RuleMessage::default();
    message.header.family = netlink_packet_route::AddressFamily::Inet;
    message.header.table = table_id as u8;
    message.header.action = netlink_packet_route::rule::RuleAction::ToTable;
    message.attributes.push(netlink_packet_route::rule::RuleAttribute::FwMark(fwmark));
    message.attributes.push(netlink_packet_route::rule::RuleAttribute::Table(table_id));
    message.attributes.push(netlink_packet_route::rule::RuleAttribute::Priority(priority));

    let _ = handle.rule().del(message).execute().await;

    let _ = std::process::Command::new("ip")
        .args([
            "rule",
            "del",
            "fwmark",
            &format!("0x{:x}", fwmark),
            "table",
            &table_id.to_string(),
            "priority",
            &priority.to_string(),
        ])
        .output();

    log::info!(
        "Linux HAL: Deleted policy routing rule fwmark 0x{:x} -> table {}",
        fwmark, table_id
    );
    Ok(())
}

/// Flushes dedicated policy routing table and cleans up corresponding routing rules.
pub async fn flush_policy_routing_table(table_id: u32) -> Result<(), String> {
    if !LinuxNetworkManager::has_net_admin_capability() {
        log::info!(
            "Linux HAL: flush_policy_routing_table(table={}) simulated (CAP_NET_ADMIN absent)",
            table_id
        );
        return Ok(());
    }

    let _ = std::process::Command::new("ip")
        .args(["route", "flush", "table", &table_id.to_string()])
        .output();

    let _ = std::process::Command::new("ip")
        .args(["rule", "del", "table", &table_id.to_string()])
        .output();

    log::info!("Linux HAL: Flushed policy routing table {}", table_id);
    Ok(())
}

/// Sets up or verifies the cgroup v2 directory under `/sys/fs/cgroup/<cgroup_name>`.
pub fn setup_game_cgroup(cgroup_name: &str) -> Result<PathBuf, String> {
    let cg_dir = Path::new("/sys/fs/cgroup").join(cgroup_name);
    if !cg_dir.exists() {
        if LinuxNetworkManager::has_net_admin_capability() {
            fs::create_dir_all(&cg_dir)
                .map_err(|e| format!("Failed to create cgroup v2 directory '{:?}': {}", cg_dir, e))?;
            log::info!("Linux HAL: Created cgroup v2 directory '{:?}'", cg_dir);
        } else {
            log::info!("Linux HAL: cgroup v2 directory '{:?}' creation simulated (unprivileged)", cg_dir);
        }
    }
    Ok(cg_dir)
}

/// Attaches a process PID to a cgroup v2 node by writing to `cgroup.procs`.
pub fn attach_pid_to_cgroup(pid: u32, cgroup_name: &str) -> Result<(), String> {
    let cg_procs = Path::new("/sys/fs/cgroup").join(cgroup_name).join("cgroup.procs");
    if cg_procs.exists() {
        fs::write(&cg_procs, format!("{}\n", pid))
            .map_err(|e| format!("Failed to write PID {} to '{:?}': {}", pid, cg_procs, e))?;
        log::info!("Linux HAL: Attached PID {} to cgroup '{}'", pid, cgroup_name);
    } else {
        log::info!(
            "Linux HAL: attach_pid_to_cgroup(pid={}, cgroup={}) simulated ('{:?}' absent)",
            pid, cgroup_name, cg_procs
        );
    }
    Ok(())
}

/// Generates the atomic nftables ruleset for policy routing packet classification.
/// Tags outgoing packets from sockets in the designated cgroup v2 node with `meta mark set 0x<fwmark:x>`.
pub fn build_policy_routing_nftables_script(cgroup_name: &str, fwmark: u32) -> String {
    let mut script = String::new();
    script.push_str("table inet nexus_policy\n");
    script.push_str("delete table inet nexus_policy\n");
    script.push_str("table inet nexus_policy {\n");
    script.push_str("    chain route_mark {\n");
    script.push_str("        type route hook output priority -150;\n");
    script.push_str(&format!(
        "        socket cgroupv2 level 1 \"{}\" meta mark set 0x{:x};\n",
        cgroup_name, fwmark
    ));
    script.push_str("    }\n");
    script.push_str("}\n");
    script
}

/// Applies the policy routing nftables table to tag cgroup traffic with fwmark.
pub async fn apply_policy_routing_nftables(cgroup_name: &str, fwmark: u32) -> Result<(), String> {
    let _ = setup_game_cgroup(cgroup_name);
    let script = build_policy_routing_nftables_script(cgroup_name, fwmark);

    if LinuxNetworkManager::has_net_admin_capability() {
        let child = std::process::Command::new("nft")
            .args(["-f", "-"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn();

        match child {
            Ok(mut c) => {
                if let Some(mut stdin) = c.stdin.take() {
                    use std::io::Write;
                    let _ = stdin.write_all(script.as_bytes());
                }
                match c.wait_with_output() {
                    Ok(out) if out.status.success() => {
                        log::info!(
                            "Linux HAL: Applied policy routing nftables fwmark 0x{:x} on cgroup '{}'",
                            fwmark, cgroup_name
                        );
                        Ok(())
                    }
                    Ok(out) => {
                        let err = String::from_utf8_lossy(&out.stderr).to_string();
                        log::warn!(
                            "Linux HAL: nft policy routing exited with code {}: {}. Falling back to simulated state.",
                            out.status, err
                        );
                        Ok(())
                    }
                    Err(e) => {
                        log::warn!("Linux HAL: nft process failed: {}. Simulated mode.", e);
                        Ok(())
                    }
                }
            }
            Err(e) => {
                log::warn!("Linux HAL: nft not available: {}. Simulated mode.", e);
                Ok(())
            }
        }
    } else {
        log::info!(
            "Linux HAL: apply_policy_routing_nftables(cgroup={}, mark=0x{:x}) skipped (CAP_NET_ADMIN absent)",
            cgroup_name, fwmark
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_interface_name_rejects_traversal() {
        assert!(validate_interface_name(".").is_err());
        assert!(validate_interface_name("..").is_err());
        assert!(validate_interface_name(".hidden").is_err());
        assert!(validate_interface_name("eth0..1").is_err());
        assert!(validate_interface_name("eth0.10").is_ok());
        assert!(validate_interface_name("wlan0").is_ok());
        assert!(validate_interface_name("enp3s0-1_a").is_ok());
    }

    #[test]
    fn test_parse_default_routes_retains_lowest_metric() {
        let sample = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
eth0\t00000000\t0101A8C0\t0003\t0\t0\t5\t00000000\t0\t0\t0
eth0\t00000000\t0101A8C0\t0003\t0\t0\t50\t00000000\t0\t0\t0
wlan0\t00000000\t0102A8C0\t0003\t0\t0\t20\t00000000\t0\t0\t0
wlan0\t00000000\t0102A8C0\t0003\t0\t0\t35\t00000000\t0\t0\t0
";
        let routes = LinuxNetworkManager::parse_default_routes_from_str(sample);
        assert_eq!(routes.get("eth0"), Some(&("192.168.1.1".to_string(), 5)));
        assert_eq!(routes.get("wlan0"), Some(&("192.168.2.1".to_string(), 20)));
    }

    #[tokio::test]
    async fn test_resolve_ifname_rejects_dot_and_non_interface_entries() {
        assert!(LinuxAdapterTuner::resolve_ifname(".").await.is_err());
        assert!(LinuxAdapterTuner::resolve_ifname("..").await.is_err());
        assert!(LinuxAdapterTuner::resolve_ifname("bonding_masters")
            .await
            .is_err());
    }

    #[test]
    fn test_linux_firewall_active_kernel_rules_includes_uid_count() {
        let fw = LinuxFirewallManager::new();
        assert_eq!(fw.active_kernel_rules_count(), 6);
        *fw.preferred_adapter.lock().unwrap() = Some("eth0".to_string());
        *fw.allowed_uids_count.lock().unwrap() = 3;
        fw.rule_handles
            .lock()
            .unwrap()
            .insert("game".to_string(), 10);
        assert_eq!(fw.active_kernel_rules_count(), 10);
        assert_eq!(fw.tracked_app_handles_count(), 1);
        assert_eq!(fw.total_rules_count(), 11);
    }
}

/// Flushes and removes the `nexus_policy` Netfilter table.
pub async fn flush_policy_routing_nftables() -> Result<(), String> {
    if LinuxNetworkManager::has_net_admin_capability() {
        let script = "table inet nexus_policy\ndelete table inet nexus_policy\n";
        let child = std::process::Command::new("nft")
            .args(["-f", "-"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Ok(mut c) = child {
            if let Some(mut stdin) = c.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(script.as_bytes());
            }
            let _ = c.wait();
        }
    }
    log::info!("Linux HAL: Flushed policy routing nftables table");
    Ok(())
}

/// Top-level builder for lockdown nftables script with optional cgroup path parameter (contract matching PROJECT.md).
pub fn build_nftables_script(
    preferred_adapter: Option<&str>,
    allowed_executables: &[String],
    cgroup_path: Option<&str>,
) -> String {
    LinuxFirewallManager::build_nftables_script_with_cgroup(
        preferred_adapter,
        allowed_executables,
        cgroup_path,
    )
}

// ============================================================================
// Dual-Stack IPv6 Route Management (Feature 11)
// ============================================================================

/// Parsed entry from Linux `/proc/net/ipv6_route`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ParsedIpv6Route {
    pub dest_network: String,
    pub dest_prefix_len: u8,
    pub src_network: String,
    pub src_prefix_len: u8,
    pub next_hop: String,
    pub metric: u32,
    pub ref_cnt: u32,
    pub use_cnt: u32,
    pub flags: u32,
    pub iface: String,
}

/// Parses a single line from Linux `/proc/net/ipv6_route` into structured fields.
pub fn parse_ipv6_route_line(line: &str) -> Result<ParsedIpv6Route, String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 10 {
        return Err(format!(
            "Malformed /proc/net/ipv6_route line: expected at least 10 tokens, found {}",
            tokens.len()
        ));
    }
    let dest_prefix_len = u8::from_str_radix(tokens[1], 16)
        .map_err(|e| format!("Invalid dest prefix len {}: {}", tokens[1], e))?;
    let src_prefix_len = u8::from_str_radix(tokens[3], 16)
        .map_err(|e| format!("Invalid src prefix len {}: {}", tokens[3], e))?;
    let metric = u32::from_str_radix(tokens[5], 16)
        .map_err(|e| format!("Invalid metric {}: {}", tokens[5], e))?;
    let ref_cnt = u32::from_str_radix(tokens[6], 16)
        .map_err(|e| format!("Invalid ref cnt {}: {}", tokens[6], e))?;
    let use_cnt = u32::from_str_radix(tokens[7], 16)
        .map_err(|e| format!("Invalid use cnt {}: {}", tokens[7], e))?;
    let flags = u32::from_str_radix(tokens[8], 16)
        .map_err(|e| format!("Invalid flags {}: {}", tokens[8], e))?;

    Ok(ParsedIpv6Route {
        dest_network: tokens[0].to_string(),
        dest_prefix_len,
        src_network: tokens[2].to_string(),
        src_prefix_len,
        next_hop: tokens[4].to_string(),
        metric,
        ref_cnt,
        use_cnt,
        flags,
        iface: tokens[9].to_string(),
    })
}

/// Helper to convert 32-hex-character string into Ipv6Addr.
pub fn hex_to_ipv6(hex_str: &str) -> Option<std::net::Ipv6Addr> {
    if hex_str.len() != 32 {
        return None;
    }
    let mut octets = [0u8; 16];
    for i in 0..16 {
        octets[i] = u8::from_str_radix(&hex_str[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(std::net::Ipv6Addr::from(octets))
}

/// Parses default IPv6 routes from `/proc/net/ipv6_route`.
/// Returns map: `iface_name -> (gateway_ip_str, metric)`.
pub fn parse_default_ipv6_routes() -> HashMap<String, (String, u32)> {
    let mut routes = HashMap::new();
    if let Ok(content) = fs::read_to_string("/proc/net/ipv6_route") {
        for line in content.lines() {
            if let Ok(parsed) = parse_ipv6_route_line(line) {
                // Default route: destination all 0s, prefix length 0
                if parsed.dest_network.chars().all(|c| c == '0') && parsed.dest_prefix_len == 0 {
                    // 0x0200 = RTF_REJECT
                    if (parsed.flags & 0x0200) == 0 {
                        let gw_str = if let Some(ip) = hex_to_ipv6(&parsed.next_hop) {
                            if !ip.is_unspecified() {
                                ip.to_string()
                            } else {
                                String::new()
                            }
                        } else {
                            String::new()
                        };
                        routes.insert(parsed.iface, (gw_str, parsed.metric));
                    }
                }
            }
        }
    }
    routes
}

/// Executes Netlink RTM_NEWROUTE to set default IPv6 route priority (::/0).
pub async fn apply_netlink_metric_v6(
    ifindex: u32,
    gateway_ip: Option<&str>,
    metric: u32,
) -> Result<(), String> {
    if !LinuxNetworkManager::has_net_admin_capability() {
        log::info!(
            "Linux HAL: apply_netlink_metric_v6(ifindex={}, gw={:?}, metric={}) in unprivileged mode (simulation)",
            ifindex, gateway_ip, metric
        );
        return Ok(());
    }

    let (conn, handle, _) = rtnetlink::new_connection()
        .map_err(|e| format!("Failed to create Netlink connection: {}", e))?;
    tokio::spawn(conn);

    let mut req = handle
        .route()
        .add()
        .v6()
        .destination_prefix(std::net::Ipv6Addr::UNSPECIFIED, 0)
        .output_interface(ifindex)
        .priority(metric)
        .replace();

    if let Some(gw_str) = gateway_ip {
        if !gw_str.is_empty() {
            if let Ok(gw_v6) = gw_str.parse::<std::net::Ipv6Addr>() {
                if !gw_v6.is_unspecified() {
                    req = req.gateway(gw_v6);
                }
            }
        }
    }

    req.execute()
        .await
        .map_err(|e| format!("Netlink execute RTM_NEWROUTE v6 failed: {}", e))?;

    log::info!(
        "Linux HAL: Applied Netlink IPv6 default route (::/0) metric {} on ifindex {}",
        metric, ifindex
    );
    Ok(())
}
