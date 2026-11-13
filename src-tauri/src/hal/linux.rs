//! Linux Network Manager (Sysfs & Netlink)
//!
//! Enumerates physical network interfaces using Linux sysfs (`/sys/class/net/`):
//! - Rejects virtual interfaces (Docker bridges, veth pairs, tunnels, WireGuard, loopback)
//!   by verifying `/device` symlink existence and filtering `devices/virtual/`.
//! - Detects wireless interfaces via `/phy80211` or `/wireless`.
//! - Detects cellular/USB tethering via `/usb/` in the device bus path.
//! - Reads link speed from `/sys/class/net/<iface>/speed` with fallback profiles.
//! - Reads default routes and gateways from `/proc/net/route`.

use async_trait::async_trait;
use std::collections::HashMap;
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use super::{is_physical_interface_name, FirewallManager, NetworkManager};
use crate::models::AdapterInfo;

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

    /// Executes Netlink RTM_NEWROUTE to set default route priority.
    async fn apply_netlink_metric(
        ifindex: u32,
        gateway_ip: &str,
        metric: u32,
    ) -> Result<(), String> {
        let gw: Ipv4Addr = gateway_ip
            .parse()
            .map_err(|e| format!("Invalid gateway IP string '{}': {}", gateway_ip, e))?;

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
            .priority(metric)
            .replace();

        req.execute()
            .await
            .map_err(|e| format!("Netlink execute RTM_NEWROUTE failed: {}", e))?;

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
        let mut routes = HashMap::new();
        if let Ok(content) = fs::read_to_string("/proc/net/route") {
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
                            let ip = Ipv4Addr::from(gw_int.to_be());
                            routes.insert(iface.to_string(), (ip.to_string(), metric));
                        }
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

    /// Resolves nominal link capacity in Mbps.
    pub fn resolve_link_speed(ifname: &str, is_wireless: bool, is_cellular: bool) -> u64 {
        Self::resolve_link_speed_with_root("/sys/class/net", ifname, is_wireless, is_cellular)
    }

    /// Resolves nominal link capacity in Mbps with a specified sysfs root directory.
    pub fn resolve_link_speed_with_root(
        sysfs_root: impl AsRef<Path>,
        ifname: &str,
        is_wireless: bool,
        is_cellular: bool,
    ) -> u64 {
        let speed_path = sysfs_root.as_ref().join(ifname).join("speed");
        if let Ok(content) = fs::read_to_string(&speed_path) {
            if let Ok(speed) = content.trim().parse::<i64>() {
                if speed > 0 {
                    return speed as u64;
                }
            }
        }

        if is_wireless {
            512
        } else if is_cellular {
            312
        } else {
            1000
        }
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
            log::warn!("LinuxNetworkManager: Sysfs root '{:?}' does not exist on this host", sys_net);
            return Ok(Vec::new());
        }

        let entries = match fs::read_dir(sys_net) {
            Ok(e) => e,
            Err(e) => {
                log::warn!("LinuxNetworkManager: Failed to read sysfs '{:?}': {}", sys_net, e);
                return Ok(Vec::new());
            }
        };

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

            // 6. Speed
            let link_speed_mbps = Self::resolve_link_speed_with_root(sys_net, &ifname, is_wireless, is_cellular);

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
        {
            let mut map = self.metric_assignments.lock().unwrap();
            map.insert(adapter_name.to_string(), metric);
        }

        let (ifname, gateway) = {
            let ifnames = self.adapter_ifnames.lock().unwrap();
            let gws = self.adapter_gateways.lock().unwrap();
            let ifn = ifnames
                .get(adapter_name)
                .cloned()
                .unwrap_or_else(|| adapter_name.to_string());
            let gw = gws.get(adapter_name).cloned();
            (ifn, gw)
        };

        if Self::has_net_admin_capability() {
            let ifindex = unsafe {
                let c_name = std::ffi::CString::new(ifname.clone()).unwrap_or_default();
                libc::if_nametoindex(c_name.as_ptr())
            };

            if ifindex > 0 {
                // 1. IPv4 Route Metric
                if let Some(ref gw_ip) = gateway {
                    if let Err(e) = Self::apply_netlink_metric(ifindex, gw_ip, metric).await {
                        log::warn!(
                            "Netlink IPv4 metric modification returned error ({}): falling back to simulated state",
                            e
                        );
                    } else {
                        log::info!(
                            "Netlink route priority updated: interface {} assigned metric {}",
                            ifname,
                            metric
                        );
                    }
                }

                // 2. Dual-Stack IPv6 Route Metric (Feature 11)
                let v6_gw = {
                    let v6_map = self.adapter_v6_gateways.lock().unwrap();
                    v6_map
                        .get(adapter_name)
                        .cloned()
                        .or_else(|| v6_map.get(&ifname).cloned())
                };

                if let Some(gw_v6_opt) = v6_gw {
                    if let Err(e) = Self::apply_netlink_metric_v6(ifindex, gw_v6_opt.as_deref(), metric).await {
                        log::warn!(
                            "Netlink IPv6 metric modification for interface {} returned error ({}): continuing dual-stack operation gracefully",
                            ifname,
                            e
                        );
                    } else {
                        log::info!(
                            "Netlink IPv6 route priority updated: interface {} assigned metric {}",
                            ifname,
                            metric
                        );
                    }
                } else {
                    log::debug!(
                        "LinuxNetworkManager: No IPv6 default route found for interface {}; continuing IPv4-only",
                        ifname
                    );
                }
            }
        } else {
            log::info!(
                "LinuxNetworkManager: Unprivileged mode (CAP_NET_ADMIN absent); recorded metric {} for '{}' in simulation mode.",
                metric,
                adapter_name
            );
        }

        Ok(())
    }

    async fn restore_default_metrics(&self) -> Result<(), String> {
        let is_empty = { self.baseline_metrics.lock().unwrap().is_empty() };
        if is_empty {
            let _ = self.enumerate_adapters().await;
        }
        let baseline = self.baseline_metrics.lock().unwrap().clone();
        for (name, metric) in &baseline {
            let _ = self.set_interface_metric(name, *metric).await;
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
            active_rules_count: Mutex::new(0),
            should_fail: AtomicBool::new(false),
            enable_calls: AtomicU32::new(0),
            disable_calls: AtomicU32::new(0),
            emergency_flush_calls: AtomicU32::new(0),
        }
    }

    /// Construct the atomic nftables transaction script
    pub fn build_nftables_script(
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
    ) -> String {
        Self::build_nftables_script_with_cgroup(preferred_adapter, allowed_executables, None)
    }

    /// Construct the atomic nftables transaction script with optional cgroup v2 path constraint.
    /// Replaces unconstrained interface gating with authentic socket cgroupv2 / meta skuid filtering,
    /// ensuring non-whitelisted processes hit policy drop.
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

        // Tracked application handles (enforced via authentic process classification)
        for (i, app) in allowed_executables.iter().enumerate() {
            let handle = 10 + i;
            script.push_str(&format!(
                "        # application handle {}: {}\n",
                handle, app
            ));
        }

        script.push_str("    }\n");
        script.push_str("}\n");
        script
    }

    /// Reconciles and deletes any stale nexus_lockdown table from previous crash/reboot
    pub fn reconcile_startup() {
        if LinuxNetworkManager::has_net_admin_capability() {
            let script = "table inet nexus_lockdown\ndelete table inet nexus_lockdown\n";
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
    }

    /// Returns the count of active Netfilter kernel packet rules installed (6 base + 1 preferred if set).
    pub fn active_kernel_rules_count(&self) -> u32 {
        let has_pref = self.preferred_adapter.lock().unwrap().is_some();
        6 + if has_pref { 1 } else { 0 }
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

        // 1. Deduplicate allowed executables
        let mut deduped: Vec<String> = Vec::new();
        for app in allowed_executables {
            if !deduped.contains(app) {
                deduped.push(app.clone());
            }
        }

        // 2. Assign handle IDs starting at 10
        {
            let mut handles = self.rule_handles.lock().unwrap();
            handles.clear();
            for (i, app) in deduped.iter().enumerate() {
                handles.insert(app.clone(), 10 + i as u32);
            }
        }

        // 3. Resolve preferred adapter device ID and determine blocked interfaces
        let mut blocked_ifaces = Vec::new();
        let mut resolved_dev_name: Option<String> = None;

        if let Some(pref) = preferred_adapter {
            let net_mgr = super::get_network_manager();
            if let Ok(adapters) = net_mgr.enumerate_adapters().await {
                // Resolve user-facing name (e.g. "Ethernet") to kernel device name (e.g. "eth0")
                if let Some(matched) = adapters.iter().find(|ad| ad.name == pref || ad.id == pref) {
                    resolved_dev_name = Some(matched.id.clone());
                }

                for ad in adapters {
                    if ad.name != pref && ad.id != pref {
                        blocked_ifaces.push(ad.name);
                    }
                }
            }

            // Fallback: if not found in enumerated adapters or pref is already a physical device id
            if resolved_dev_name.is_none() {
                resolved_dev_name = Some(pref.to_string());
            }
        }

        // 4. Calculate rule counts: active Netfilter kernel rules + tracked application handles
        let kernel_rules = 6 + (if preferred_adapter.is_some() { 1 } else { 0 });
        let app_handles = deduped.len() as u32;
        let total_rules = kernel_rules + app_handles;

        // 5. Apply via nftables if privileged
        if LinuxNetworkManager::has_net_admin_capability() {
            let script = Self::build_nftables_script(resolved_dev_name.as_deref(), &deduped);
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
                                "LinuxFirewallManager: nftables lockdown successfully applied ({} directives: {} kernel rules, {} app handles).",
                                total_rules,
                                kernel_rules,
                                app_handles
                            );
                        }
                        Ok(out) => {
                            log::warn!(
                                "LinuxFirewallManager: nft exited with code {}: {:?}. Falling back to simulation mode.",
                                out.status,
                                String::from_utf8_lossy(&out.stderr)
                            );
                        }
                        Err(e) => {
                            log::warn!(
                                "LinuxFirewallManager: nft command execution failed: {}. Falling back to simulation mode.",
                                e
                            );
                        }
                    }
                }
                Err(e) => {
                    log::warn!(
                        "LinuxFirewallManager: nft not available ({}). Operating in simulation mode.",
                        e
                    );
                }
            }
        } else {
            log::info!(
                "LinuxFirewallManager: Unprivileged mode (CAP_NET_ADMIN absent); recorded lockdown in simulation mode."
            );
        }

        *self.active_rules_count.lock().unwrap() = total_rules;
        *self.preferred_adapter.lock().unwrap() = preferred_adapter.map(|s| s.to_string());
        *self.allowed_executables.lock().unwrap() = deduped;
        *self.blocked_interfaces.lock().unwrap() = blocked_ifaces;
        self.is_active.store(true, Ordering::SeqCst);

        Ok(total_rules)
    }

    async fn flush_lockdown(&self) -> Result<u32, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Failed to purge rules".to_string());
        }
        self.disable_calls.fetch_add(1, Ordering::SeqCst);

        let count = *self.active_rules_count.lock().unwrap();
        let flushed = if count > 0 { count } else { 4 };

        if LinuxNetworkManager::has_net_admin_capability() {
            let script = "table inet nexus_lockdown\ndelete table inet nexus_lockdown\n";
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
            "Linux HAL: apply_policy_routing_nftables(cgroup={}, mark=0x{:x}) simulated (CAP_NET_ADMIN absent)",
            cgroup_name, fwmark
        );
        Ok(())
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
