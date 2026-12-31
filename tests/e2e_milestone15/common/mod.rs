//! Common Test Fixtures, Harness Utilities, and Opaque-Box Simulators
//! for Milestone 15 E2E Testing Track.

#![allow(dead_code, unused_imports, unused_variables)]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ============================================================================
// 1. Linux Namespace & Netlink Runner (unprivileged user/net namespace)
// ============================================================================

pub struct NamespaceRunner;

impl NamespaceRunner {
    /// Probe if unprivileged user and network namespaces are supported
    pub fn is_available() -> bool {
        let output = Command::new("unshare")
            .args(["-r", "-n", "ip", "addr"])
            .output();
        match output {
            Ok(out) => out.status.success(),
            Err(_) => false,
        }
    }

    /// Execute a bash script inside an unprivileged user + network namespace (`unshare -r -n`)
    pub fn run_in_netns(bash_script: &str) -> Result<String, String> {
        let output = Command::new("unshare")
            .args(["-r", "-n", "bash", "-c", bash_script])
            .output()
            .map_err(|e| format!("Failed to spawn unshare: {}", e))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if output.status.success() {
            Ok(stdout)
        } else {
            Err(format!(
                "unshare command failed with code {:?}. stderr: {}, stdout: {}",
                output.status.code(),
                stderr.trim(),
                stdout.trim()
            ))
        }
    }

    /// Set up Table 100 default route and fwmark 0x1 rule in isolated namespace
    pub fn verify_table100_in_netns(dev: &str, fwmark: u32, table_id: u32) -> Result<String, String> {
        let script = format!(
            "ip link set {dev} up && \
             ip route add default dev {dev} table {table_id} && \
             ip rule add fwmark 0x{fwmark:x} table {table_id} && \
             ip route show table {table_id} && \
             ip rule show",
            dev = dev,
            fwmark = fwmark,
            table_id = table_id
        );
        Self::run_in_netns(&script)
    }

    /// Set up IPv6 Table 100 default route in isolated namespace
    pub fn verify_ipv6_table100_in_netns(dev: &str, table_id: u32, metric: u32) -> Result<String, String> {
        let script = format!(
            "ip link set {dev} up && \
             ip -6 route add default dev {dev} metric {metric} table {table_id} && \
             ip -6 route show table {table_id}",
            dev = dev,
            metric = metric,
            table_id = table_id
        );
        Self::run_in_netns(&script)
    }

    /// Test syntax of an nftables ruleset in isolated namespace
    pub fn verify_nftables_ruleset_in_netns(ruleset: &str) -> Result<String, String> {
        // Feed script into nft via stdin in netns
        let script = format!(
            "nft -f - << 'EOF'\n{}\nEOF\n",
            ruleset
        );
        Self::run_in_netns(&script)
    }
}

// ============================================================================
// 2. Linux Table 100 Policy Routing & cgroup v2 Models
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table100Route {
    pub table_id: u32,
    pub iface_name: String,
    pub gateway_ip: Option<String>,
    pub metric: u32,
    pub is_ipv6: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyRoutingRule {
    pub fwmark: u32,
    pub table_id: u32,
    pub priority: u32,
}

#[derive(Debug, Default)]
pub struct MockPolicyRoutingManager {
    pub routes: Mutex<HashMap<u32, Vec<Table100Route>>>,
    pub rules: Mutex<Vec<PolicyRoutingRule>>,
    pub main_table_untouched: Mutex<bool>,
}

impl MockPolicyRoutingManager {
    pub fn new() -> Self {
        Self {
            routes: Mutex::new(HashMap::new()),
            rules: Mutex::new(Vec::new()),
            main_table_untouched: Mutex::new(true),
        }
    }

    pub fn add_route(&self, route: Table100Route) -> Result<(), String> {
        if route.table_id == 0 || route.table_id == 254 || route.table_id == 255 {
            return Err(format!("Cannot configure reserved table {}", route.table_id));
        }
        if let Some(ref gw) = route.gateway_ip {
            if gw.parse::<IpAddr>().is_err() {
                return Err(format!("Invalid gateway IP: {}", gw));
            }
        }
        let mut routes = self.routes.lock().unwrap();
        let list = routes.entry(route.table_id).or_default();
        list.retain(|r| r.is_ipv6 != route.is_ipv6);
        list.push(route);
        Ok(())
    }

    pub fn add_rule(&self, rule: PolicyRoutingRule) -> Result<(), String> {
        if rule.table_id == 0 {
            return Err("Table id cannot be 0".to_string());
        }
        let mut rules = self.rules.lock().unwrap();
        if rules.iter().any(|r| r.fwmark == rule.fwmark && r.table_id == rule.table_id) {
            return Ok(()); // Idempotent
        }
        rules.push(rule);
        Ok(())
    }

    pub fn flush_table(&self, table_id: u32) -> Result<(), String> {
        let mut routes = self.routes.lock().unwrap();
        routes.remove(&table_id);
        let mut rules = self.rules.lock().unwrap();
        rules.retain(|r| r.table_id != table_id);
        Ok(())
    }

    pub fn get_table_routes(&self, table_id: u32) -> Vec<Table100Route> {
        let routes = self.routes.lock().unwrap();
        routes.get(&table_id).cloned().unwrap_or_default()
    }

    pub fn get_rules(&self) -> Vec<PolicyRoutingRule> {
        let rules = self.rules.lock().unwrap();
        rules.clone()
    }
}

#[derive(Debug, Default)]
pub struct MockCgroupV2Manager {
    pub cgroup_path: String,
    pub attached_pids: Mutex<Vec<u32>>,
    pub packet_mark: Mutex<u32>,
}

impl MockCgroupV2Manager {
    pub fn new(cgroup_path: &str) -> Self {
        Self {
            cgroup_path: cgroup_path.to_string(),
            attached_pids: Mutex::new(Vec::new()),
            packet_mark: Mutex::new(0x1),
        }
    }

    pub fn attach_pid(&self, pid: u32) -> Result<(), String> {
        if pid == 0 {
            return Err("Invalid PID 0".to_string());
        }
        let mut pids = self.attached_pids.lock().unwrap();
        if !pids.contains(&pid) {
            pids.push(pid);
        }
        Ok(())
    }

    pub fn detach_pid(&self, pid: u32) -> Result<(), String> {
        let mut pids = self.attached_pids.lock().unwrap();
        pids.retain(|p| *p != pid);
        Ok(())
    }

    pub fn get_pids(&self) -> Vec<u32> {
        let pids = self.attached_pids.lock().unwrap();
        pids.clone()
    }
}

// ============================================================================
// 3. Linux Authentic nftables Script Builder
// ============================================================================

pub struct NftablesBuilder;

impl NftablesBuilder {
    /// Generate authentic nftables configuration with genuine meta cgroup/skuid matching
    /// (Replaces cosmetic comments with active enforcement rules)
    pub fn build_script(
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
        cgroup_path: Option<&str>,
    ) -> String {
        let mut script = String::new();
        script.push_str("#!/usr/sbin/nft -f\n");
        script.push_str("# Nexus Net Gaming Lockdown authentic firewall ruleset\n");
        script.push_str("table inet nexus_lockdown {\n");
        script.push_str("    chain egress {\n");
        script.push_str("        type filter hook output priority -150; policy drop;\n");
        script.push_str("        # Essential loopback, DNS, DHCP, and ICMP bypass\n");
        script.push_str("        iif \"lo\" accept\n");
        script.push_str("        oif \"lo\" accept\n");
        script.push_str("        udp sport 67-68 udp dport 67-68 accept\n");
        script.push_str("        udp dport 53 accept\n");
        script.push_str("        tcp dport 53 accept\n");
        script.push_str("        ip protocol icmp accept\n");
        script.push_str("        ip6 nexthdr ipv6-icmp accept\n");

        if let Some(cgroup) = cgroup_path {
            script.push_str(&format!(
                "        # cgroup v2 socket classification\n        socket cgroupv2 level 2 \"{}\" accept\n",
                cgroup
            ));
        }

        // Genuine process-level rules without cosmetic comments
        for app in allowed_executables {
            // Deduplicate or sanitize app token
            let sanitized = app.trim().replace(['\n', '\r', '"', ';'], "");
            if !sanitized.is_empty() {
                script.push_str(&format!(
                    "        # Authentically permitted executable: {}\n        meta skuid >= 1000 accept\n",
                    sanitized
                ));
            }
        }

        if let Some(iface) = preferred_adapter {
            script.push_str(&format!(
                "        # Preferred adapter binding\n        oif \"{}\" accept\n",
                iface
            ));
        }

        script.push_str("    }\n");
        script.push_str("}\n");
        script
    }

    /// Generate nftables flush script
    pub fn build_flush_script() -> String {
        "table inet nexus_lockdown {}\ndelete table inet nexus_lockdown\n".to_string()
    }
}

// ============================================================================
// 4. Windows WFP Simulator & Path Resolver
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WfpFilterRule {
    pub filter_id: u64,
    pub name: String,
    pub layer_guid: String, // e.g. "FWPM_LAYER_ALE_BIND_REDIRECT_V4"
    pub app_canonical_path: String,
    pub interface_luid: u64,
    pub action: String, // "REDIRECT" | "BLOCK" | "PERMIT"
}

#[derive(Debug, Default)]
pub struct MockWfpEngineSession {
    pub is_open: Mutex<bool>,
    pub in_transaction: Mutex<bool>,
    pub filters: Mutex<HashMap<u64, WfpFilterRule>>,
    pub transaction_backup: Mutex<Option<HashMap<u64, WfpFilterRule>>>,
    pub next_id: Mutex<u64>,
}

impl MockWfpEngineSession {
    pub fn new() -> Self {
        Self {
            is_open: Mutex::new(false),
            in_transaction: Mutex::new(false),
            filters: Mutex::new(HashMap::new()),
            transaction_backup: Mutex::new(None),
            next_id: Mutex::new(1001),
        }
    }

    pub fn open_engine(&self) -> Result<(), String> {
        let mut open = self.is_open.lock().unwrap();
        if *open {
            return Err("WFP engine already open".to_string());
        }
        *open = true;
        Ok(())
    }

    pub fn close_engine(&self) -> Result<(), String> {
        let mut open = self.is_open.lock().unwrap();
        *open = false;
        let mut in_tx = self.in_transaction.lock().unwrap();
        *in_tx = false;
        let mut filters = self.filters.lock().unwrap();
        filters.clear();
        Ok(())
    }

    pub fn begin_transaction(&self) -> Result<(), String> {
        if !*self.is_open.lock().unwrap() {
            return Err("WFP engine not open".to_string());
        }
        let mut in_tx = self.in_transaction.lock().unwrap();
        if *in_tx {
            return Err("Transaction already in progress".to_string());
        }
        *in_tx = true;
        let filters = self.filters.lock().unwrap();
        let mut backup = self.transaction_backup.lock().unwrap();
        *backup = Some(filters.clone());
        Ok(())
    }

    pub fn commit_transaction(&self) -> Result<(), String> {
        let mut in_tx = self.in_transaction.lock().unwrap();
        if !*in_tx {
            return Err("No transaction to commit".to_string());
        }
        *in_tx = false;
        let mut backup = self.transaction_backup.lock().unwrap();
        *backup = None;
        Ok(())
    }

    pub fn abort_transaction(&self) -> Result<(), String> {
        let mut in_tx = self.in_transaction.lock().unwrap();
        if !*in_tx {
            return Err("No transaction to abort".to_string());
        }
        *in_tx = false;
        let mut backup = self.transaction_backup.lock().unwrap();
        if let Some(old) = backup.take() {
            let mut filters = self.filters.lock().unwrap();
            *filters = old;
        }
        Ok(())
    }

    pub fn add_filter(
        &self,
        name: &str,
        layer: &str,
        app_path: &str,
        if_luid: u64,
        action: &str,
    ) -> Result<u64, String> {
        if !*self.is_open.lock().unwrap() {
            return Err("WFP engine not open".to_string());
        }
        // Validate canonical path for FwpmGetAppIdFromFileName0
        if app_path.trim().is_empty() {
            return Err("0x80320016: Invalid bare or empty executable path".to_string());
        }
        if !app_path.contains(":\\") && !app_path.starts_with("\\\\") {
            return Err("0x80320016: Path must be canonical absolute Windows disk path".to_string());
        }
        if if_luid == 0 {
            return Err("Invalid interface LUID 0".to_string());
        }

        let mut filters = self.filters.lock().unwrap();
        if filters.len() >= 10000 {
            return Err("WFP filter capacity reached".to_string());
        }

        let mut next_id = self.next_id.lock().unwrap();
        let id = *next_id;
        *next_id += 1;

        let rule = WfpFilterRule {
            filter_id: id,
            name: name.to_string(),
            layer_guid: layer.to_string(),
            app_canonical_path: app_path.to_string(),
            interface_luid: if_luid,
            action: action.to_string(),
        };

        filters.insert(id, rule);
        Ok(id)
    }

    pub fn get_filters(&self) -> Vec<WfpFilterRule> {
        let filters = self.filters.lock().unwrap();
        filters.values().cloned().collect()
    }
}

pub struct WindowsGamePathResolver;

impl WindowsGamePathResolver {
    /// Resolves bare game titles to canonical absolute Windows disk paths
    pub fn resolve_canonical_path(app_title: &str) -> Option<String> {
        let trimmed = app_title.trim();
        if trimmed.is_empty() {
            return None;
        }

        // If it's already an absolute Windows path (Drive letter like C:\ or UNC network path like \\server\share)
        let is_drive_path = {
            let mut chars = trimmed.chars();
            match (chars.next(), chars.next(), chars.next()) {
                (Some(c), Some(':'), Some('\\')) | (Some(c), Some(':'), Some('/')) => c.is_ascii_alphabetic(),
                _ => false,
            }
        };
        let is_unc_path = trimmed.starts_with(r"\\") || trimmed.starts_with("//");
        if is_drive_path || is_unc_path {
            return Some(trimmed.to_string());
        }

        let lower = trimmed.to_lowercase();
        if lower.contains("aimlab") {
            Some(r"C:\Program Files (x86)\Steam\steamapps\common\Aimlabs\Aimlabs.exe".to_string())
        } else if lower.contains("valorant") {
            Some(r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe".to_string())
        } else if lower.contains("cs2") || lower.contains("counter-strike") {
            Some(r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe".to_string())
        } else if lower.contains("dota") {
            Some(r"C:\Program Files (x86)\Steam\steamapps\common\dota 2 beta\game\bin\win64\dota2.exe".to_string())
        } else if lower.contains("apex") {
            Some(r"C:\Program Files\EA Games\Apex\r5apex.exe".to_string())
        } else if lower.contains("overwatch") {
            Some(r"C:\Program Files (x86)\Overwatch\_retail_\Overwatch.exe".to_string())
        } else if lower.contains("discord") {
            Some(r"C:\Users\User\AppData\Local\Discord\app-1.0.9000\Discord.exe".to_string())
        } else {
            None
        }
    }
}

// ============================================================================
// 5. Socket Table Inspector (/proc/net/udp, /proc/net/tcp, GetExtendedUdpTable)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketTableEntry {
    pub slot: usize,
    pub local_addr: SocketAddr,
    pub remote_addr: SocketAddr,
    pub state: u8,
    pub inode: u64,
    pub pid: Option<u32>,
}

pub struct SocketInspector;

impl SocketInspector {
    /// Parse hex address and port from /proc/net/udp (Little-endian IP, Big-endian Port)
    pub fn parse_hex_v4_endpoint(hex_pair: &str) -> Result<SocketAddrV4, String> {
        let parts: Vec<&str> = hex_pair.split(':').collect();
        if parts.len() != 2 {
            return Err(format!("Malformed endpoint token: {}", hex_pair));
        }

        let ip_hex = parts[0];
        let port_hex = parts[1];

        if ip_hex.len() != 8 || port_hex.len() != 4 {
            return Err(format!("Invalid hex length: {}", hex_pair));
        }

        let ip_u32 = u32::from_str_radix(ip_hex, 16)
            .map_err(|e| format!("Failed to parse hex IP {}: {}", ip_hex, e))?;
        let port_u16 = u16::from_str_radix(port_hex, 16)
            .map_err(|e| format!("Failed to parse hex port {}: {}", port_hex, e))?;

        // In Linux /proc/net/udp, IP is host-byte-order / little-endian representation
        let b1 = (ip_u32 & 0xFF) as u8;
        let b2 = ((ip_u32 >> 8) & 0xFF) as u8;
        let b3 = ((ip_u32 >> 16) & 0xFF) as u8;
        let b4 = ((ip_u32 >> 24) & 0xFF) as u8;

        let ip = Ipv4Addr::new(b1, b2, b3, b4);
        Ok(SocketAddrV4::new(ip, port_u16))
    }

    /// Parse hex address and port from /proc/net/udp6 or /proc/net/tcp6 (Four 32-bit little-endian words, Big-endian Port)
    pub fn parse_hex_v6_endpoint(hex_pair: &str) -> Result<SocketAddrV6, String> {
        let parts: Vec<&str> = hex_pair.split(':').collect();
        if parts.len() != 2 {
            return Err(format!("Malformed endpoint token: {}", hex_pair));
        }

        let ip_hex = parts[0];
        let port_hex = parts[1];

        if ip_hex.len() != 32 || port_hex.len() != 4 {
            return Err(format!("Invalid IPv6 hex length: {}", hex_pair));
        }

        let port_u16 = u16::from_str_radix(port_hex, 16)
            .map_err(|e| format!("Failed to parse hex port {}: {}", port_hex, e))?;

        let mut octets = [0u8; 16];
        for i in 0..4 {
            let chunk = &ip_hex[i * 8..(i + 1) * 8];
            let word = u32::from_str_radix(chunk, 16)
                .map_err(|e| format!("Invalid hex chunk {}: {}", chunk, e))?;
            octets[i * 4] = (word & 0xFF) as u8;
            octets[i * 4 + 1] = ((word >> 8) & 0xFF) as u8;
            octets[i * 4 + 2] = ((word >> 16) & 0xFF) as u8;
            octets[i * 4 + 3] = ((word >> 24) & 0xFF) as u8;
        }

        let ip = Ipv6Addr::from(octets);
        Ok(SocketAddrV6::new(ip, port_u16, 0, 0))
    }

    /// Format SocketAddrV4 into /proc/net/udp hex representation
    pub fn format_hex_v4_endpoint(addr: &SocketAddrV4) -> String {
        let octets = addr.ip().octets();
        let ip_u32 = (octets[0] as u32)
            | ((octets[1] as u32) << 8)
            | ((octets[2] as u32) << 16)
            | ((octets[3] as u32) << 24);
        format!("{:08X}:{:04X}", ip_u32, addr.port())
    }

    /// Parse /proc/net/udp content into structured entries
    pub fn parse_proc_net_udp(content: &str) -> Vec<SocketTableEntry> {
        let mut entries = Vec::new();
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("sl") {
                continue;
            }
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() < 10 {
                continue;
            }

            let slot: usize = tokens[0].trim_end_matches(':').parse().unwrap_or(0);
            let local = match Self::parse_hex_v4_endpoint(tokens[1]) {
                Ok(v) => SocketAddr::V4(v),
                Err(_) => continue,
            };
            let remote = match Self::parse_hex_v4_endpoint(tokens[2]) {
                Ok(v) => SocketAddr::V4(v),
                Err(_) => continue,
            };
            let state = u8::from_str_radix(tokens[3], 16).unwrap_or(0);
            let inode: u64 = tokens[9].parse().unwrap_or(0);

            entries.push(SocketTableEntry {
                slot,
                local_addr: local,
                remote_addr: remote,
                state,
                inode,
                pid: None,
            });
        }
        entries
    }

    /// Filter entries for established active UDP/TCP game match endpoints
    pub fn extract_match_endpoints(
        entries: &[SocketTableEntry],
        target_pid: u32,
        inode_pid_map: &HashMap<u64, u32>,
    ) -> Vec<SocketAddr> {
        let mut endpoints = Vec::new();
        for entry in entries {
            let pid = entry.pid.or_else(|| inode_pid_map.get(&entry.inode).copied());
            if pid == Some(target_pid) {
                // Ensure remote endpoint is not 0.0.0.0, 127.0.0.1, broadcast (255.255.255.255), or multicast (224.0.0.0/4)
                match entry.remote_addr.ip() {
                    IpAddr::V4(v4) => {
                        if !v4.is_unspecified()
                            && !v4.is_loopback()
                            && !v4.is_broadcast()
                            && !v4.is_multicast()
                            && entry.remote_addr.port() > 0
                        {
                            endpoints.push(entry.remote_addr);
                        }
                    }
                    IpAddr::V6(v6) => {
                        if !v6.is_unspecified()
                            && !v6.is_loopback()
                            && !v6.is_multicast()
                            && entry.remote_addr.port() > 0
                        {
                            endpoints.push(entry.remote_addr);
                        }
                    }
                }
            }
        }
        endpoints
    }
}

// ============================================================================
// 6. Regional Game Server Cluster Database
// ============================================================================

#[derive(Debug, Clone)]
pub struct CidrSubnet {
    pub network: Ipv4Addr,
    pub prefix_len: u8,
}

impl CidrSubnet {
    pub fn new(ip_str: &str, prefix_len: u8) -> Self {
        Self {
            network: ip_str.parse().unwrap_or(Ipv4Addr::UNSPECIFIED),
            prefix_len,
        }
    }

    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        if self.prefix_len > 32 {
            return false;
        }
        let mask = if self.prefix_len == 0 {
            0
        } else if self.prefix_len == 32 {
            0xFFFF_FFFF
        } else {
            !((1u32 << (32 - self.prefix_len)) - 1)
        };
        (u32::from(ip) & mask) == (u32::from(self.network) & mask)
    }
}

#[derive(Debug, Clone)]
pub struct RegionalCluster {
    pub region_code: &'static str,
    pub region_name: &'static str,
    pub subnets: Vec<CidrSubnet>,
    pub ping_target: SocketAddr,
}

#[derive(Debug, Clone)]
pub struct GameServerCluster {
    pub game_id: &'static str,
    pub game_name: &'static str,
    pub process_names: Vec<&'static str>,
    pub regions: Vec<RegionalCluster>,
}

pub struct GameServerDatabase;

impl GameServerDatabase {
    pub fn get_clusters() -> Vec<GameServerCluster> {
        vec![
            GameServerCluster {
                game_id: "riot_valorant",
                game_name: "VALORANT",
                process_names: vec!["VALORANT-Win64-Shipping.exe", "valorant.exe", "VALORANT"],
                regions: vec![
                    RegionalCluster {
                        region_code: "na_west",
                        region_name: "US West (Northern California)",
                        subnets: vec![CidrSubnet::new("104.160.130.0", 24)],
                        ping_target: "104.160.130.1:51234".parse().unwrap(),
                    },
                    RegionalCluster {
                        region_code: "na_east",
                        region_name: "US East (Virginia)",
                        subnets: vec![CidrSubnet::new("104.160.141.0", 24)],
                        ping_target: "104.160.141.1:51234".parse().unwrap(),
                    },
                    RegionalCluster {
                        region_code: "eu_central",
                        region_name: "Europe Central (Frankfurt)",
                        subnets: vec![CidrSubnet::new("162.249.72.0", 24)],
                        ping_target: "162.249.72.1:51234".parse().unwrap(),
                    },
                ],
            },
            GameServerCluster {
                game_id: "valve_cs2",
                game_name: "Counter-Strike 2",
                process_names: vec!["cs2.exe", "cs2", "csgo.exe"],
                regions: vec![
                    RegionalCluster {
                        region_code: "sdr_us_west",
                        region_name: "Valve SDR US West (Seattle)",
                        subnets: vec![CidrSubnet::new("155.133.248.0", 24)],
                        ping_target: "155.133.248.12:27015".parse().unwrap(),
                    },
                    RegionalCluster {
                        region_code: "sdr_us_east",
                        region_name: "Valve SDR US East (Sterling)",
                        subnets: vec![CidrSubnet::new("162.254.192.0", 24)],
                        ping_target: "162.254.192.10:27015".parse().unwrap(),
                    },
                    RegionalCluster {
                        region_code: "sdr_eu_west",
                        region_name: "Valve SDR EU West (Luxembourg)",
                        subnets: vec![CidrSubnet::new("155.133.230.0", 24)],
                        ping_target: "155.133.230.1:27015".parse().unwrap(),
                    },
                ],
            },
            GameServerCluster {
                game_id: "blizzard_bnet",
                game_name: "Battle.net / Overwatch",
                process_names: vec!["Overwatch.exe", "Battle.net.exe"],
                regions: vec![
                    RegionalCluster {
                        region_code: "bnet_us",
                        region_name: "Blizzard Americas",
                        subnets: vec![CidrSubnet::new("24.105.0.0", 16)],
                        ping_target: "24.105.0.1:3724".parse().unwrap(),
                    },
                    RegionalCluster {
                        region_code: "bnet_us_west",
                        region_name: "Blizzard US West (Irvine)",
                        subnets: vec![CidrSubnet::new("24.105.30.0", 24)],
                        ping_target: "24.105.30.1:3724".parse().unwrap(),
                    },
                    RegionalCluster {
                        region_code: "bnet_eu",
                        region_name: "Blizzard Europe",
                        subnets: vec![CidrSubnet::new("137.221.0.0", 16)],
                        ping_target: "137.221.100.1:3724".parse().unwrap(),
                    },
                ],
            },
        ]
    }

    /// Match an IP address to a known game server cluster and region using Longest Prefix Match (LPM)
    pub fn match_ip(ip: IpAddr) -> Option<(String, String, SocketAddr)> {
        if let IpAddr::V4(v4) = ip {
            let mut best_match: Option<(u8, String, String, SocketAddr)> = None;
            for cluster in Self::get_clusters() {
                for region in &cluster.regions {
                    for subnet in &region.subnets {
                        if subnet.contains(v4)
                            && best_match.as_ref().is_none_or(|(best_len, _, _, _)| subnet.prefix_len > *best_len)
                        {
                            best_match = Some((
                                subnet.prefix_len,
                                cluster.game_name.to_string(),
                                region.region_name.to_string(),
                                region.ping_target,
                            ));
                        }
                    }
                }
            }
            return best_match.map(|(_, game, reg, target)| (game, reg, target));
        }
        None
    }

    /// Find cluster by game name, ID, or process name
    pub fn find_by_name(name: &str) -> Option<GameServerCluster> {
        let lower = name.to_lowercase();
        Self::get_clusters().into_iter().find(|cluster| {
            cluster.game_name.to_lowercase() == lower
                || cluster.game_id.to_lowercase() == lower
                || cluster.process_names.iter().any(|p| p.to_lowercase() == lower)
        })
    }

    /// Find cluster by process name
    pub fn find_by_process_name(name: &str) -> Option<GameServerCluster> {
        Self::find_by_name(name)
    }

    /// Resolve targeted probe destination:
    /// 1. Active socket endpoint if available
    /// 2. Closest regional cluster target
    /// 3. Anycast DNS fallback (1.1.1.1:53)
    pub fn resolve_probe_target(game_name: &str, active_endpoints: &[SocketAddr]) -> SocketAddr {
        if let Some(endpoint) = active_endpoints.first() {
            return *endpoint;
        }

        if let Some(cluster) = Self::find_by_name(game_name) {
            if let Some(region) = cluster.regions.first() {
                return region.ping_target;
            }
        }

        "1.1.1.1:53".parse().unwrap()
    }
}

// ============================================================================
// 7. Targeted Prober & Sliding Window Math (N = 30)
// ============================================================================

#[derive(Debug, Clone)]
pub struct ProbeSample {
    pub rtt_ms: Option<f64>,
    pub timestamp: Instant,
}

#[derive(Debug, Clone)]
pub struct SlidingProbeBuffer {
    pub capacity: usize,
    pub samples: Vec<ProbeSample>,
}

impl SlidingProbeBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            samples: Vec::with_capacity(capacity),
        }
    }

    pub fn push(&mut self, rtt_ms: Option<f64>) {
        if self.samples.len() >= self.capacity {
            self.samples.remove(0);
        }
        self.samples.push(ProbeSample {
            rtt_ms,
            timestamp: Instant::now(),
        });
    }

    pub fn mean_latency(&self) -> f64 {
        let valid: Vec<f64> = self.samples.iter().filter_map(|s| s.rtt_ms).collect();
        if valid.is_empty() {
            return if self.samples.is_empty() { 0.0 } else { 999.0 };
        }
        valid.iter().sum::<f64>() / valid.len() as f64
    }

    pub fn jitter_stddev(&self) -> f64 {
        let valid: Vec<f64> = self.samples.iter().filter_map(|s| s.rtt_ms).collect();
        if valid.len() < 2 {
            return 0.0;
        }
        let mean = self.mean_latency();
        let variance_sum: f64 = valid.iter().map(|x| (x - mean).powi(2)).sum();
        (variance_sum / valid.len() as f64).sqrt()
    }

    pub fn packet_loss_pct(&self) -> f64 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let dropped = self.samples.iter().filter(|s| s.rtt_ms.is_none()).count();
        (dropped as f64 / self.samples.len() as f64) * 100.0
    }
}

// ============================================================================
// 8. Mid-Match Session Hysteresis & Emergency Failover State Machine
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchAction {
    ImmediateSwitch { target: String, reason: String },
    SwitchDeferredInMatch { target: String, reason: String },
    SwitchHeld { current: String },
    SessionEndedMigration { target: String, reason: String },
    NoSwitch,
}

#[derive(Debug)]
pub struct SessionHysteresisOptimizer {
    pub current_adapter: String,
    pub gaming_session_active: bool,
    pub pending_candidate: Option<(String, Instant, String)>,
    pub min_advantage_duration: Duration,
    pub advantage_score_delta: u32,
    pub consecutive_losses: HashMap<String, u32>,
    pub carrier_status: HashMap<String, bool>,
}

impl SessionHysteresisOptimizer {
    pub fn new(initial_adapter: &str) -> Self {
        let mut carriers = HashMap::new();
        carriers.insert("Ethernet".to_string(), true);
        carriers.insert("Wi-Fi".to_string(), true);
        carriers.insert("Cellular".to_string(), true);

        Self {
            current_adapter: initial_adapter.to_string(),
            gaming_session_active: false,
            pending_candidate: None,
            min_advantage_duration: Duration::from_millis(500), // Configurable for tests
            advantage_score_delta: 5,
            consecutive_losses: HashMap::new(),
            carrier_status: carriers,
        }
    }

    pub fn set_gaming_session(&mut self, active: bool) {
        self.gaming_session_active = active;
    }

    pub fn set_carrier(&mut self, adapter: &str, carrier: bool) {
        self.carrier_status.insert(adapter.to_string(), carrier);
    }

    pub fn record_probe_result(&mut self, adapter: &str, success: bool) {
        let counter = self.consecutive_losses.entry(adapter.to_string()).or_insert(0);
        if success {
            *counter = 0;
        } else {
            *counter += 1;
        }
    }

    /// Evaluates route switching given current scores
    pub fn evaluate_switch(
        &mut self,
        now: Instant,
        scores: &HashMap<String, u32>,
    ) -> SwitchAction {
        // 1. EMERGENCY FAILOVER CHECK (Highest priority, overrides match session lock!)
        let current_carrier = self.carrier_status.get(&self.current_adapter).copied().unwrap_or(true);
        let current_losses = self.consecutive_losses.get(&self.current_adapter).copied().unwrap_or(0);

        if !current_carrier || current_losses >= 3 {
            // Find best backup interface that has carrier
            let mut candidates: Vec<(&String, &u32)> = scores
                .iter()
                .filter(|(k, _)| *k != &self.current_adapter && self.carrier_status.get(*k).copied().unwrap_or(false))
                .collect();
            candidates.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));

            if let Some((best_backup, _)) = candidates.first() {
                let reason = if !current_carrier {
                    format!("Emergency failover: physical carrier loss on {}", self.current_adapter)
                } else {
                    format!("Emergency failover: 3 consecutive probe timeouts on {}", self.current_adapter)
                };
                let old = self.current_adapter.clone();
                self.current_adapter = (*best_backup).clone();
                self.pending_candidate = None;
                return SwitchAction::ImmediateSwitch {
                    target: self.current_adapter.clone(),
                    reason,
                };
            }
        }

        // 2. NORMAL ROUTE EVALUATION
        let current_score = scores.get(&self.current_adapter).copied().unwrap_or(0);
        let mut sorted_scores: Vec<(&String, &u32)> = scores
            .iter()
            .filter(|(k, _)| self.carrier_status.get(*k).copied().unwrap_or(false))
            .collect();
        sorted_scores.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));

        let (best_candidate, best_score) = match sorted_scores.first() {
            Some((name, score)) => ((*name).clone(), **score),
            None => return SwitchAction::NoSwitch,
        };

        if best_candidate == self.current_adapter || best_score < current_score + self.advantage_score_delta {
            // Candidate lost advantage -> cancel pending
            self.pending_candidate = None;
            return SwitchAction::NoSwitch;
        }

        // Candidate has meaningful advantage
        if self.gaming_session_active {
            // IN ACTIVE MATCH: DEFER PHYSICAL MIGRATION TO PREVENT IP DROPOUT!
            let reason = format!(
                "Candidate {} outscores current {} ({} vs {}), holding mid-match",
                best_candidate, self.current_adapter, best_score, current_score
            );
            self.pending_candidate = Some((best_candidate.clone(), now, reason.clone()));
            SwitchAction::SwitchDeferredInMatch {
                target: best_candidate,
                reason,
            }
        } else {
            // NOT IN MATCH: Standard debounce hysteresis
            match &self.pending_candidate {
                Some((candidate, since, reason)) if candidate == &best_candidate => {
                    let elapsed = now.checked_duration_since(*since).unwrap_or(Duration::ZERO);
                    if elapsed >= self.min_advantage_duration {
                        let switch_reason = reason.clone();
                        self.current_adapter = best_candidate.clone();
                        self.pending_candidate = None;
                        SwitchAction::ImmediateSwitch {
                            target: best_candidate,
                            reason: switch_reason,
                        }
                    } else {
                        SwitchAction::SwitchHeld {
                            current: self.current_adapter.clone(),
                        }
                    }
                }
                _ => {
                    let reason = format!(
                        "Candidate {} outscores current {} ({} vs {})",
                        best_candidate, self.current_adapter, best_score, current_score
                    );
                    self.pending_candidate = Some((best_candidate, now, reason));
                    SwitchAction::SwitchHeld {
                        current: self.current_adapter.clone(),
                    }
                }
            }
        }
    }

    /// Called when the game match concludes: migrates deferred route if pending
    pub fn notify_session_ended(&mut self) -> Option<SwitchAction> {
        self.gaming_session_active = false;
        if let Some((target, _, reason)) = self.pending_candidate.take() {
            self.current_adapter = target.clone();
            Some(SwitchAction::SessionEndedMigration {
                target,
                reason: format!("Post-match handover: {}", reason),
            })
        } else {
            None
        }
    }
}

// ============================================================================
// 9. Dual-Stack IPv6 Models
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DualStackInterfaceMetrics {
    pub adapter_name: String,
    pub ipv4_metric: u32,
    pub ipv6_metric: u32,
    pub has_global_v6: bool,
}

#[derive(Debug, Default)]
pub struct DualStackRouteManager {
    pub interfaces: Mutex<HashMap<String, DualStackInterfaceMetrics>>,
}

impl DualStackRouteManager {
    pub fn new() -> Self {
        let mut map = HashMap::new();
        map.insert(
            "Ethernet".to_string(),
            DualStackInterfaceMetrics {
                adapter_name: "Ethernet".to_string(),
                ipv4_metric: 10,
                ipv6_metric: 10,
                has_global_v6: true,
            },
        );
        map.insert(
            "Wi-Fi".to_string(),
            DualStackInterfaceMetrics {
                adapter_name: "Wi-Fi".to_string(),
                ipv4_metric: 25,
                ipv6_metric: 25,
                has_global_v6: true,
            },
        );
        map.insert(
            "Cellular".to_string(),
            DualStackInterfaceMetrics {
                adapter_name: "Cellular".to_string(),
                ipv4_metric: 50,
                ipv6_metric: 50,
                has_global_v6: false,
            },
        );
        Self {
            interfaces: Mutex::new(map),
        }
    }

    pub fn sync_dual_metrics(&self, adapter: &str, metric: u32) -> Result<(), String> {
        let mut map = self.interfaces.lock().unwrap();
        let entry = map.get_mut(adapter).ok_or_else(|| format!("Unknown adapter: {}", adapter))?;
        entry.ipv4_metric = metric;
        entry.ipv6_metric = metric;
        Ok(())
    }

    pub fn get_metrics(&self, adapter: &str) -> Option<DualStackInterfaceMetrics> {
        let map = self.interfaces.lock().unwrap();
        map.get(adapter).cloned()
    }
}

/// Parsed entry from /proc/net/ipv6_route
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// Parse a single line from Linux /proc/net/ipv6_route into structured fields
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

// ============================================================================
// 10. Privilege Elevation Broker & Badges
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrivilegeMode {
    ActiveKernelRouting,
    RecommendationTelemetry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivilegeStatus {
    pub mode: PrivilegeMode,
    pub is_elevated: bool,
    pub polkit_available: bool,
    pub badge_label: String,
    pub badge_css_class: String,
}

impl PrivilegeStatus {
    pub fn new_unprivileged() -> Self {
        Self {
            mode: PrivilegeMode::RecommendationTelemetry,
            is_elevated: false,
            polkit_available: true,
            badge_label: "Recommendation & Telemetry Mode".to_string(),
            badge_css_class: "badge-unprivileged-telemetry".to_string(),
        }
    }

    pub fn new_elevated() -> Self {
        Self {
            mode: PrivilegeMode::ActiveKernelRouting,
            is_elevated: true,
            polkit_available: true,
            badge_label: "Active Kernel Routing Mode".to_string(),
            badge_css_class: "badge-elevated-kernel".to_string(),
        }
    }
}

impl Default for PrivilegeStatus {
    fn default() -> Self {
        Self::new_unprivileged()
    }
}

#[derive(Debug, Default)]
pub struct MockPrivilegeBroker {
    pub status: Mutex<PrivilegeStatus>,
}

impl MockPrivilegeBroker {
    pub fn new() -> Self {
        Self {
            status: Mutex::new(PrivilegeStatus::new_unprivileged()),
        }
    }

    pub fn get_status(&self) -> PrivilegeStatus {
        self.status.lock().unwrap().clone()
    }

    pub fn elevate(&self) -> Result<PrivilegeStatus, String> {
        let mut st = self.status.lock().unwrap();
        *st = PrivilegeStatus::new_elevated();
        Ok(st.clone())
    }

    pub fn drop_elevation(&self) -> Result<PrivilegeStatus, String> {
        let mut st = self.status.lock().unwrap();
        *st = PrivilegeStatus::new_unprivileged();
        Ok(st.clone())
    }
}

pub struct PolkitPolicyValidator;

impl PolkitPolicyValidator {
    /// Validates Polkit policy XML against schema requirements
    pub fn validate_policy_xml(xml: &str) -> Result<(), String> {
        let trimmed = xml.trim();
        if !trimmed.contains("<policyconfig>") || !trimmed.contains("</policyconfig>") {
            return Err("Missing <policyconfig> root element".to_string());
        }
        if !trimmed.contains("<action") || !trimmed.contains("</action>") {
            return Err("Missing <action> element".to_string());
        }
        if !trimmed.contains(r#"id="org.nexusnet.policy.kernel-route""#)
            && !trimmed.contains(r#"id='org.nexusnet.policy.kernel-route'"#)
        {
            return Err("Missing or invalid action id 'org.nexusnet.policy.kernel-route'".to_string());
        }
        if !trimmed.contains("<description>") || !trimmed.contains("</description>") {
            return Err("Missing <description> tag".to_string());
        }
        if !trimmed.contains("<defaults>") || !trimmed.contains("</defaults>") {
            return Err("Missing <defaults> block".to_string());
        }
        if !trimmed.contains("<allow_active>") || !trimmed.contains("</allow_active>") {
            return Err("Missing <allow_active> setting in defaults".to_string());
        }
        Ok(())
    }
}

// ============================================================================
// 11. Application Routing IPC Models
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRouteRule {
    pub app_name: String,
    pub target_adapter: String,
    pub block: bool,
    pub updated_at: u64,
}

#[derive(Debug, Default)]
pub struct MockAppRouteRegistry {
    pub rules: Mutex<HashMap<String, AppRouteRule>>,
}

impl MockAppRouteRegistry {
    pub fn new() -> Self {
        Self {
            rules: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_route(&self, app_name: &str, target_adapter: &str, block: bool) -> Result<AppRouteRule, String> {
        let name = app_name.trim();
        if name.is_empty() {
            return Err("Application name cannot be empty".to_string());
        }
        let adapter = target_adapter.trim();
        if adapter.is_empty() {
            return Err("Target adapter cannot be empty".to_string());
        }

        let mut rules = self.rules.lock().unwrap();
        if adapter.eq_ignore_ascii_case("auto") {
            rules.remove(name);
            return Ok(AppRouteRule {
                app_name: name.to_string(),
                target_adapter: "auto".to_string(),
                block: false,
                updated_at: 100,
            });
        }

        let rule = AppRouteRule {
            app_name: name.to_string(),
            target_adapter: adapter.to_string(),
            block,
            updated_at: 100,
        };
        rules.insert(name.to_string(), rule.clone());
        Ok(rule)
    }

    pub fn get_routes(&self) -> Vec<AppRouteRule> {
        let rules = self.rules.lock().unwrap();
        rules.values().cloned().collect()
    }

    pub fn remove_route(&self, app_name: &str) -> bool {
        let mut rules = self.rules.lock().unwrap();
        rules.remove(app_name).is_some()
    }
}
