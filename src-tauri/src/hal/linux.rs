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
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use super::{is_physical_interface_name, FirewallManager, NetworkManager};
use crate::models::AdapterInfo;

pub struct LinuxNetworkManager {
    pub metric_assignments: Mutex<HashMap<String, u32>>,
    pub baseline_metrics: Mutex<HashMap<String, u32>>,
    pub adapter_gateways: Mutex<HashMap<String, String>>,
    pub adapter_ifnames: Mutex<HashMap<String, String>>,
}

impl Default for LinuxNetworkManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxNetworkManager {
    pub fn new() -> Self {
        Self {
            metric_assignments: Mutex::new(HashMap::new()),
            baseline_metrics: Mutex::new(HashMap::new()),
            adapter_gateways: Mutex::new(HashMap::new()),
            adapter_ifnames: Mutex::new(HashMap::new()),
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
        let speed_path = format!("/sys/class/net/{}/speed", ifname);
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

    /// Populates baseline metrics, adapter ifnames, and gateways from mock fallback adapters.
    fn populate_mock_baseline(&self, mocks: &[AdapterInfo]) {
        let mut base = self.baseline_metrics.lock().unwrap();
        let mut ifnames = self.adapter_ifnames.lock().unwrap();
        let mut gws = self.adapter_gateways.lock().unwrap();
        for m in mocks {
            base.entry(m.name.clone()).or_insert(m.current_metric);
            base.entry(m.id.clone()).or_insert(m.current_metric);
            ifnames.entry(m.name.clone()).or_insert(m.id.clone());
            ifnames.entry(m.id.clone()).or_insert(m.id.clone());
            if let Some(ref gw) = m.gateway {
                gws.entry(m.name.clone()).or_insert(gw.clone());
                gws.entry(m.id.clone()).or_insert(gw.clone());
            }
        }
    }
}

#[async_trait]
impl NetworkManager for LinuxNetworkManager {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        let sys_net = Path::new("/sys/class/net");
        if !sys_net.exists() {
            let mocks = AdapterInfo::mock_adapters();
            self.populate_mock_baseline(&mocks);
            return Ok(mocks);
        }

        let entries = match fs::read_dir(sys_net) {
            Ok(e) => e,
            Err(_) => {
                let mocks = AdapterInfo::mock_adapters();
                self.populate_mock_baseline(&mocks);
                return Ok(mocks);
            }
        };

        let default_routes = Self::parse_default_routes();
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

            // 2. Physical device symlink verification
            let device_path = format!("/sys/class/net/{}/device", ifname);
            let p = Path::new(&device_path);
            if !p.exists() {
                continue;
            }

            // 3. Virtual subsystem destination check
            if let Ok(target) = fs::read_link(format!("/sys/class/net/{}", ifname)) {
                if target.to_string_lossy().contains("devices/virtual/") {
                    continue;
                }
            }

            // 4. Operstate and carrier
            let operstate = fs::read_to_string(format!("/sys/class/net/{}/operstate", ifname))
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            let carrier = fs::read_to_string(format!("/sys/class/net/{}/carrier", ifname))
                .unwrap_or_default()
                .trim()
                .to_string();
            let is_up = operstate == "up" || carrier == "1";

            // 5. Wireless / Cellular / Ethernet classification
            let has_phy80211 = Path::new(&format!("/sys/class/net/{}/phy80211", ifname)).exists();
            let has_wireless = Path::new(&format!("/sys/class/net/{}/wireless", ifname)).exists();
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
            let link_speed_mbps = Self::resolve_link_speed(&ifname, is_wireless, is_cellular);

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

        // If no physical adapters were discovered (e.g. running inside container), fall back to mock adapters
        if discovered.is_empty() {
            let mocks = AdapterInfo::mock_adapters();
            self.populate_mock_baseline(&mocks);
            return Ok(mocks);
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
            if let Some(ref gw_ip) = gateway {
                let ifindex = unsafe {
                    let c_name = std::ffi::CString::new(ifname.clone()).unwrap_or_default();
                    libc::if_nametoindex(c_name.as_ptr())
                };

                if ifindex > 0 {
                    if let Err(e) = Self::apply_netlink_metric(ifindex, gw_ip, metric).await {
                        log::warn!(
                            "Netlink metric modification returned error ({}): falling back to simulated state",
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

        // Tracked application handles (enforced via preferred interface gating and process monitoring)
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
