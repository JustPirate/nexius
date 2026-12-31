//! Active Socket Table Inspector
//!
//! Inspects active OS socket tables to discover live game match endpoints:
//! - On Linux: reads `/proc/<pid>/fd/` for socket inodes and parses `/proc/net/udp`,
//!   `/proc/net/tcp`, `/proc/net/udp6`, and `/proc/net/tcp6`.
//! - On Windows: queries `GetExtendedTcpTable` and `GetExtendedUdpTable` with owning PID filtering.
//! - Filters out loopback (`127.0.0.0/8`, `::1`), unspecified (`0.0.0.0:0`, `::`), broadcast,
//!   multicast, and invalid ports.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
#[cfg(target_os = "windows")]
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCPTABLE_OWNER_PID, MIB_UDPTABLE_OWNER_PID,
    TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
#[cfg(target_os = "windows")]
use windows::Win32::Networking::WinSock::AF_INET;

/// Represents a parsed row from an active socket table (`/proc/net/*` or Windows IP Helper).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketTableEntry {
    pub slot: usize,
    pub local_addr: SocketAddr,
    pub remote_addr: SocketAddr,
    pub state: u8,
    pub inode: u64,
    pub pid: Option<u32>,
}

/// Socket table inspector and parser utility.
pub struct SocketInspector;

impl SocketInspector {
    /// Parse hex address and port from `/proc/net/udp` or `/proc/net/tcp`.
    ///
    /// Linux prints the IPv4 address as a host-byte-order hex integer (`%08X`).
    /// On little-endian architectures (x86/x64/ARM), the least-significant byte
    /// corresponds to the first octet of the IP address (e.g. `0189A8C0` -> `192.168.137.1`).
    /// The port is formatted as a big-endian hex string (e.g. `0043` -> 67).
    pub fn parse_hex_v4_endpoint(hex_pair: &str) -> Result<SocketAddrV4, String> {
        let parts: Vec<&str> = hex_pair.split(':').collect();
        if parts.len() != 2 {
            return Err(format!("Malformed endpoint token: {hex_pair}"));
        }

        let ip_hex = parts[0];
        let port_hex = parts[1];

        if ip_hex.len() != 8 || port_hex.len() != 4 {
            return Err(format!("Invalid hex length: {hex_pair}"));
        }

        let ip_u32 = u32::from_str_radix(ip_hex, 16)
            .map_err(|e| format!("Failed to parse hex IP {ip_hex}: {e}"))?;
        let port_u16 = u16::from_str_radix(port_hex, 16)
            .map_err(|e| format!("Failed to parse hex port {port_hex}: {e}"))?;

        // Extract bytes in host-endian / little-endian byte representation:
        // Byte 0: least significant (first octet)
        let b1 = (ip_u32 & 0xFF) as u8;
        let b2 = ((ip_u32 >> 8) & 0xFF) as u8;
        let b3 = ((ip_u32 >> 16) & 0xFF) as u8;
        let b4 = ((ip_u32 >> 24) & 0xFF) as u8;

        let ip = Ipv4Addr::new(b1, b2, b3, b4);
        Ok(SocketAddrV4::new(ip, port_u16))
    }

    /// Parse hex address and port from `/proc/net/udp6` or `/proc/net/tcp6`.
    ///
    /// In Linux `/proc/net/*6`, the 128-bit IPv6 address is formatted as four 32-bit
    /// host-endian words (32 hex characters total).
    pub fn parse_hex_v6_endpoint(hex_pair: &str) -> Result<SocketAddrV6, String> {
        let parts: Vec<&str> = hex_pair.split(':').collect();
        if parts.len() != 2 {
            return Err(format!("Malformed endpoint token: {hex_pair}"));
        }

        let ip_hex = parts[0];
        let port_hex = parts[1];

        if ip_hex.len() != 32 || port_hex.len() != 4 {
            return Err(format!("Invalid IPv6 hex length: {hex_pair}"));
        }

        let port_u16 = u16::from_str_radix(port_hex, 16)
            .map_err(|e| format!("Failed to parse hex port {port_hex}: {e}"))?;

        let mut octets = [0u8; 16];
        for i in 0..4 {
            let chunk = &ip_hex[i * 8..(i + 1) * 8];
            let word = u32::from_str_radix(chunk, 16)
                .map_err(|e| format!("Invalid hex chunk {chunk}: {e}"))?;
            octets[i * 4] = (word & 0xFF) as u8;
            octets[i * 4 + 1] = ((word >> 8) & 0xFF) as u8;
            octets[i * 4 + 2] = ((word >> 16) & 0xFF) as u8;
            octets[i * 4 + 3] = ((word >> 24) & 0xFF) as u8;
        }

        let ip = Ipv6Addr::from(octets);
        Ok(SocketAddrV6::new(ip, port_u16, 0, 0))
    }

    /// Formats a `SocketAddrV4` into the `/proc/net/udp` hex representation.
    pub fn format_hex_v4_endpoint(addr: &SocketAddrV4) -> String {
        let octets = addr.ip().octets();
        let ip_u32 = (octets[0] as u32)
            | ((octets[1] as u32) << 8)
            | ((octets[2] as u32) << 16)
            | ((octets[3] as u32) << 24);
        format!("{:08X}:{:04X}", ip_u32, addr.port())
    }

    /// Parse contents of `/proc/net/udp`, `/proc/net/tcp`, `/proc/net/udp6`, or `/proc/net/tcp6`.
    pub fn parse_proc_net_content(content: &str) -> Vec<SocketTableEntry> {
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

            // Attempt IPv4 parse first, then IPv6 parse
            let local = match Self::parse_hex_v4_endpoint(tokens[1]) {
                Ok(v) => SocketAddr::V4(v),
                Err(_) => match Self::parse_hex_v6_endpoint(tokens[1]) {
                    Ok(v6) => SocketAddr::V6(v6),
                    Err(_) => continue,
                },
            };

            let remote = match Self::parse_hex_v4_endpoint(tokens[2]) {
                Ok(v) => SocketAddr::V4(v),
                Err(_) => match Self::parse_hex_v6_endpoint(tokens[2]) {
                    Ok(v6) => SocketAddr::V6(v6),
                    Err(_) => continue,
                },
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

    /// Filters entries for established active UDP/TCP game match endpoints belonging to `target_pid`.
    ///
    /// Excludes `0.0.0.0:0`, loopback addresses (`127.0.0.0/8`, `::1`), broadcast,
    /// multicast, and port 0.
    pub fn extract_match_endpoints(
        entries: &[SocketTableEntry],
        target_pid: u32,
        inode_pid_map: &HashMap<u64, u32>,
    ) -> Vec<SocketAddr> {
        let mut endpoints = Vec::new();
        let mut seen = HashSet::new();

        for entry in entries {
            let pid = entry.pid.or_else(|| inode_pid_map.get(&entry.inode).copied());
            if pid == Some(target_pid) && Self::is_valid_remote_endpoint(&entry.remote_addr) {
                if seen.insert(entry.remote_addr) {
                    endpoints.push(entry.remote_addr);
                }
            }
        }
        endpoints
    }

    /// Validates whether a socket address represents a legitimate external remote endpoint.
    pub fn is_valid_remote_endpoint(addr: &SocketAddr) -> bool {
        if addr.port() == 0 {
            return false;
        }

        match addr.ip() {
            IpAddr::V4(v4) => {
                !v4.is_unspecified()
                    && !v4.is_loopback()
                    && !v4.is_broadcast()
                    && !v4.is_multicast()
                    && !v4.is_link_local()
            }
            IpAddr::V6(v6) => {
                !v6.is_unspecified()
                    && !v6.is_loopback()
                    && !v6.is_multicast()
            }
        }
    }

    /// Collects socket inodes owned by a given process ID on Linux by reading `/proc/<pid>/fd/`.
    #[cfg(target_os = "linux")]
    pub fn get_socket_inodes_for_pid(pid: u32) -> Result<HashSet<u64>, std::io::Error> {
        let fd_dir = format!("/proc/{pid}/fd");
        let mut inodes = HashSet::new();

        let entries = match std::fs::read_dir(&fd_dir) {
            Ok(e) => e,
            Err(err) => return Err(err),
        };

        for entry in entries.flatten() {
            if let Ok(link_target) = std::fs::read_link(entry.path()) {
                let target_str = link_target.to_string_lossy();
                if target_str.starts_with("socket:[") && target_str.ends_with(']') {
                    let inode_str = &target_str[8..target_str.len() - 1];
                    if let Ok(inode) = inode_str.parse::<u64>() {
                        inodes.insert(inode);
                    }
                }
            }
        }

        Ok(inodes)
    }

    #[cfg(not(target_os = "linux"))]
    pub fn get_socket_inodes_for_pid(_pid: u32) -> Result<HashSet<u64>, std::io::Error> {
        Ok(HashSet::new())
    }

    /// Queries Linux `/proc/net/udp`, `/proc/net/tcp`, `/proc/net/udp6`, and `/proc/net/tcp6`
    /// for active remote endpoints owned by `pid`.
    #[cfg(target_os = "linux")]
    pub fn get_linux_process_endpoints(pid: u32) -> Vec<SocketAddr> {
        let inodes = match Self::get_socket_inodes_for_pid(pid) {
            Ok(i) => i,
            Err(e) => {
                log::debug!("Failed to read socket inodes for pid {pid}: {e}");
                return Vec::new();
            }
        };

        if inodes.is_empty() {
            return Vec::new();
        }

        let mut inode_pid_map = HashMap::new();
        for &inode in &inodes {
            inode_pid_map.insert(inode, pid);
        }

        let mut all_endpoints = Vec::new();
        let mut seen = HashSet::new();

        let net_files = [
            format!("/proc/{pid}/net/udp"),
            format!("/proc/{pid}/net/tcp"),
            format!("/proc/{pid}/net/udp6"),
            format!("/proc/{pid}/net/tcp6"),
            "/proc/net/udp".to_string(),
            "/proc/net/tcp".to_string(),
            "/proc/net/udp6".to_string(),
            "/proc/net/tcp6".to_string(),
        ];

        for path in &net_files {
            if let Ok(content) = std::fs::read_to_string(path) {
                let entries = Self::parse_proc_net_content(&content);
                let matched = Self::extract_match_endpoints(&entries, pid, &inode_pid_map);
                for ep in matched {
                    if seen.insert(ep) {
                        all_endpoints.push(ep);
                    }
                }
            }
        }

        all_endpoints
    }

    /// Windows implementation querying `GetExtendedTcpTable` and `GetExtendedUdpTable`.
    #[cfg(target_os = "windows")]
    pub fn get_windows_process_endpoints(pid: u32) -> Vec<SocketAddr> {
        let mut endpoints = Vec::new();
        let mut seen = HashSet::new();

        // 1. Query Extended TCP Table with owning PID
        unsafe {
            let mut dw_size: u32 = 0;
            let ret = GetExtendedTcpTable(
                None,
                &mut dw_size,
                true,
                AF_INET.0 as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );

            if ret == ERROR_INSUFFICIENT_BUFFER.0 && dw_size > 0 {
                let mut buffer = vec![0u8; dw_size as usize];
                let ret_success = GetExtendedTcpTable(
                    Some(buffer.as_mut_ptr() as *mut _),
                    &mut dw_size,
                    true,
                    AF_INET.0 as u32,
                    TCP_TABLE_OWNER_PID_ALL,
                    0,
                );

                if ret_success == 0 {
                    let table = &*(buffer.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                    let num_entries = table.dwNumEntries as usize;
                    let entries_ptr = table.table.as_ptr();

                    for i in 0..num_entries {
                        let row = &*entries_ptr.add(i);
                        if row.dwOwningPid == pid {
                            let remote_ip = Ipv4Addr::from(row.dwRemoteAddr.to_ne_bytes());
                            let remote_port = u16::from_be((row.dwRemotePort & 0xFFFF) as u16);
                            let addr = SocketAddr::V4(SocketAddrV4::new(remote_ip, remote_port));
                            if Self::is_valid_remote_endpoint(&addr) && seen.insert(addr) {
                                endpoints.push(addr);
                            }
                        }
                    }
                }
            }
        }

        // 2. Query Extended UDP Table with owning PID
        unsafe {
            let mut dw_size: u32 = 0;
            let ret = GetExtendedUdpTable(
                None,
                &mut dw_size,
                true,
                AF_INET.0 as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );

            if ret == ERROR_INSUFFICIENT_BUFFER.0 && dw_size > 0 {
                let mut buffer = vec![0u8; dw_size as usize];
                let ret_success = GetExtendedUdpTable(
                    Some(buffer.as_mut_ptr() as *mut _),
                    &mut dw_size,
                    true,
                    AF_INET.0 as u32,
                    UDP_TABLE_OWNER_PID,
                    0,
                );

                if ret_success == 0 {
                    let table = &*(buffer.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
                    let num_entries = table.dwNumEntries as usize;
                    let entries_ptr = table.table.as_ptr();

                    for i in 0..num_entries {
                        let row = &*entries_ptr.add(i);
                        if row.dwOwningPid == pid {
                            let local_ip = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes());
                            let local_port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                            let addr = SocketAddr::V4(SocketAddrV4::new(local_ip, local_port));
                            // Local UDP listeners that are not 0.0.0.0 or loopback can be tracked
                            if Self::is_valid_remote_endpoint(&addr) && seen.insert(addr) {
                                endpoints.push(addr);
                            }
                        }
                    }
                }
            }
        }

        endpoints
    }

    #[cfg(not(target_os = "windows"))]
    pub fn get_windows_process_endpoints(_pid: u32) -> Vec<SocketAddr> {
        Vec::new()
    }
}

/// Retrieves active remote socket endpoints for a specified process ID.
///
/// Dispatches to the platform-specific socket table implementation.
pub fn get_process_active_endpoints(pid: u32) -> Vec<SocketAddr> {
    #[cfg(target_os = "linux")]
    {
        SocketInspector::get_linux_process_endpoints(pid)
    }
    #[cfg(target_os = "windows")]
    {
        SocketInspector::get_windows_process_endpoints(pid)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = pid;
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hex_v4_endpoint_endianness() {
        // In Linux /proc/net/udp:
        // 0189A8C0:0043 -> 192.168.137.1:67
        let addr = SocketInspector::parse_hex_v4_endpoint("0189A8C0:0043").unwrap();
        assert_eq!(addr.ip(), &Ipv4Addr::new(192, 168, 137, 1));
        assert_eq!(addr.port(), 67);

        // 3500007F:0035 -> 127.0.0.53:53
        let addr_dns = SocketInspector::parse_hex_v4_endpoint("3500007F:0035").unwrap();
        assert_eq!(addr_dns.ip(), &Ipv4Addr::new(127, 0, 0, 53));
        assert_eq!(addr_dns.port(), 53);

        // Roundtrip format and parse
        let formatted = SocketInspector::format_hex_v4_endpoint(&addr);
        assert_eq!(formatted, "0189A8C0:0043");
    }

    #[test]
    fn test_parse_proc_net_content_filtering() {
        let fake_proc_udp = "\
   sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops            
  992: 3500007F:0035 00000000:0000 07 00000000:00000000 00:00000000 00000000   101        0 10606 2 0000000000000000 0         
 1007: E889A8C0:C001 2D82A068:C822 01 00000000:00000000 00:00000000 00000000  1000        0 72451 2 0000000000000000 0         
 2196: 00000000:14E9 00000000:0000 07 00000000:00000000 00:00000000 00000000   114        0  9784 2 0000000000000000 0          
";

        let entries = SocketInspector::parse_proc_net_content(fake_proc_udp);
        assert_eq!(entries.len(), 3);

        // Inode 72451 has rem_address: 2D82A068:C822
        // 2D = 45, 82 = 130, A0 = 160, 68 = 104 -> 104.160.130.45
        // C822 = 51234
        let match_entry = entries.iter().find(|e| e.inode == 72451).unwrap();
        assert_eq!(
            match_entry.remote_addr,
            "104.160.130.45:51234".parse().unwrap()
        );

        let mut inode_pid_map = HashMap::new();
        inode_pid_map.insert(72451, 12345);
        inode_pid_map.insert(10606, 9999);

        // Filtering for pid 12345 should yield the remote endpoint
        let endpoints = SocketInspector::extract_match_endpoints(&entries, 12345, &inode_pid_map);
        assert_eq!(endpoints.len(), 1);
        assert_eq!(endpoints[0], "104.160.130.45:51234".parse().unwrap());

        // Listening socket (00000000:0000) for pid 9999 should be excluded
        let ep_listening = SocketInspector::extract_match_endpoints(&entries, 9999, &inode_pid_map);
        assert!(ep_listening.is_empty());
    }

    #[test]
    fn test_is_valid_remote_endpoint() {
        assert!(!SocketInspector::is_valid_remote_endpoint(&"0.0.0.0:0".parse().unwrap()));
        assert!(!SocketInspector::is_valid_remote_endpoint(&"0.0.0.0:53".parse().unwrap()));
        assert!(!SocketInspector::is_valid_remote_endpoint(&"127.0.0.1:27015".parse().unwrap()));
        assert!(!SocketInspector::is_valid_remote_endpoint(&"255.255.255.255:80".parse().unwrap()));
        assert!(!SocketInspector::is_valid_remote_endpoint(&"224.0.0.1:1234".parse().unwrap()));
        assert!(!SocketInspector::is_valid_remote_endpoint(&"[::1]:80".parse().unwrap()));
        assert!(!SocketInspector::is_valid_remote_endpoint(&"104.160.130.45:0".parse().unwrap()));

        assert!(SocketInspector::is_valid_remote_endpoint(&"104.160.130.45:51234".parse().unwrap()));
        assert!(SocketInspector::is_valid_remote_endpoint(&"162.254.193.1:27015".parse().unwrap()));
        assert!(SocketInspector::is_valid_remote_endpoint(&"1.1.1.1:53".parse().unwrap()));
    }
}
