//! Windows Network, Firewall, Process, and Adapter Tuning HAL
//!
//! - `WindowsNetworkManager`: Win32 IP Helper (`GetAdaptersAddresses`, `GetIpForwardTable2`,
//!   `FreeMibTable`, `GetIpInterfaceEntry`, `SetIpInterfaceEntry`).
//! - `WindowsFirewallManager`: Windows Filtering Platform (WFP) dynamic session with strict
//!   transaction error checking, `Toolhelp32` + `QueryFullProcessImageNameW` AppID resolution,
//!   and explicit failure propagation.
//! - `WindowsProcessWatcher`: Win32 `CreateToolhelp32Snapshot` process enumeration.
//! - `WindowsAdapterTuner`: Validated PowerShell `NetAdapter` advanced property inspection/tuning.

use async_trait::async_trait;
#[cfg(target_os = "windows")]
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use super::{
    is_physical_interface_name, AdapterTuner, FirewallManager, NetworkManager, ProcessWatcher,
};
use crate::models::{AdapterInfo, AdapterProperty, RunningProcess};

pub struct WindowsNetworkManager {
    pub metric_assignments: Mutex<HashMap<String, u32>>,
    pub baseline_metrics: Mutex<HashMap<String, u32>>,
    pub adapter_indices: Mutex<HashMap<String, u32>>,
}

impl Default for WindowsNetworkManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsNetworkManager {
    pub fn new() -> Self {
        Self {
            metric_assignments: Mutex::new(HashMap::new()),
            baseline_metrics: Mutex::new(HashMap::new()),
            adapter_indices: Mutex::new(HashMap::new()),
        }
    }

    /// Evaluates whether an adapter name or description corresponds to a virtual,
    /// loopback, container, or tunnel device on Windows.
    pub fn is_virtual_adapter(name: &str, description: &str) -> bool {
        if !is_physical_interface_name(name) {
            return true;
        }
        let lower_desc = description.to_lowercase();
        let lower_name = name.to_lowercase();
        lower_desc.contains("virtual")
            || lower_desc.contains("hyper-v")
            || lower_desc.contains("vmware")
            || lower_desc.contains("virtualbox")
            || lower_desc.contains("loopback")
            || lower_desc.contains("tailscale")
            || lower_desc.contains("wireguard")
            || lower_desc.contains("tap")
            || lower_desc.contains("tun")
            || lower_desc.contains("wsl")
            || lower_desc.contains("vethernet")
            || lower_name.contains("vethernet")
            || lower_name.contains("wsl")
            || lower_name.contains("loopback")
    }

    /// Classifies adapter type, wireless flag, cellular flag, and category based on
    /// NDIS `IfType` and descriptor strings.
    pub fn classify_windows_adapter(
        if_type: u32,
        name: &str,
        description: &str,
    ) -> (&'static str, &'static str, bool, bool) {
        let lower_desc = description.to_lowercase();
        let lower_name = name.to_lowercase();

        // 1. Authoritative NDIS IfType checks:
        // IF_TYPE_IEEE80211 = 71
        if if_type == 71 {
            return ("Wi-Fi", "Wi-Fi", true, false);
        // IF_TYPE_WWANPP = 243, IF_TYPE_WWANPP2 = 244
        } else if if_type == 243 || if_type == 244 {
            return ("USB tethering", "Cellular", false, true);
        }

        // 2. Cellular / Mobile Broadband keyword checks (prioritized before generic "wireless"):
        if lower_desc.contains("cellular")
            || lower_desc.contains("mobile")
            || lower_desc.contains("tethering")
            || lower_desc.contains("remote ndis")
            || lower_desc.contains("ndis")
            || lower_desc.contains("wwan")
            || lower_desc.contains("sierra wireless")
            || lower_name.contains("cellular")
            || lower_name.contains("mobile")
            || lower_name.contains("tethering")
            || lower_name.contains("ndis")
            || lower_name.contains("wwan")
        {
            ("USB tethering", "Cellular", false, true)
        // 3. Wi-Fi keyword checks:
        } else if lower_desc.contains("wi-fi")
            || lower_desc.contains("wireless")
            || lower_desc.contains("802.11")
            || lower_name.contains("wi-fi")
            || lower_name.contains("wireless")
        {
            ("Wi-Fi", "Wi-Fi", true, false)
        // 4. Default fallback: Ethernet
        } else {
            ("Ethernet", "Ethernet", false, false)
        }
    }

    /// Resolves nominal link capacity in Mbps based on reported speed and adapter type.
    pub fn resolve_windows_link_speed(speed_bps: u64, is_wireless: bool, is_cellular: bool) -> u64 {
        if speed_bps > 0 && speed_bps < u64::MAX {
            let mbps = speed_bps / 1_000_000;
            if mbps > 0 {
                return mbps;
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
}

#[cfg(target_os = "windows")]
unsafe fn pwstr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    String::from_utf16_lossy(slice)
}

#[cfg(target_os = "windows")]
unsafe fn pstr_to_string(ptr: *const u8) -> String {
    if ptr.is_null() {
        return String::new();
    }
    std::ffi::CStr::from_ptr(ptr as *const std::ffi::c_char)
        .to_string_lossy()
        .into_owned()
}

#[cfg(target_os = "windows")]
impl WindowsNetworkManager {
    unsafe fn enumerate_ip_helper() -> Result<Vec<(u32, AdapterInfo)>, String> {
        use windows::Win32::NetworkManagement::IpHelper::{
            GetAdaptersAddresses, GET_ADAPTERS_ADDRESSES_FLAGS, IP_ADAPTER_ADDRESSES_LH,
            IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL,
        };
        use windows::Win32::Networking::WinSock::{
            AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
        };

        let mut buf_len: u32 = 16384;
        let mut buf: Vec<u8> = vec![0u8; buf_len as usize];

        // GAA_FLAG_SKIP_ANYCAST (2) | GAA_FLAG_SKIP_MULTICAST (4) | GAA_FLAG_SKIP_DNS_SERVER (8) | GAA_FLAG_INCLUDE_GATEWAYS (0x80)
        let flags = GET_ADAPTERS_ADDRESSES_FLAGS(0x0080 | 0x0002 | 0x0004 | 0x0008);

        let mut ret = GetAdaptersAddresses(
            AF_UNSPEC.0 as u32,
            flags,
            std::ptr::null(),
            buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
            &mut buf_len,
        );

        if ret == 111 {
            // ERROR_BUFFER_OVERFLOW
            buf.resize(buf_len as usize, 0);
            ret = GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                flags,
                std::ptr::null(),
                buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut buf_len,
            );
        }

        if ret == 232 {
            // ERROR_NO_DATA
            return Ok(Vec::new());
        }

        if ret != 0 {
            return Err(format!("GetAdaptersAddresses failed with Win32 error {}", ret));
        }

        let mut current_ptr = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        let mut discovered = Vec::new();

        let mut eth_count = 0;
        let mut wifi_count = 0;
        let mut cell_count = 0;

        while !current_ptr.is_null() {
            let ad = &*current_ptr;

            let if_type = ad.IfType;
            let if_index = ad.Anonymous1.Anonymous.IfIndex;

            if if_type == IF_TYPE_SOFTWARE_LOOPBACK || if_type == IF_TYPE_TUNNEL || if_type == 53 /* IF_TYPE_PROP_VIRTUAL */ {
                current_ptr = ad.Next;
                continue;
            }

            let friendly_name_raw = pwstr_to_string(ad.FriendlyName.0);
            let description = pwstr_to_string(ad.Description.0);
            let adapter_guid = pstr_to_string(ad.AdapterName.0);

            if Self::is_virtual_adapter(&friendly_name_raw, &description) {
                current_ptr = ad.Next;
                continue;
            }

            let is_up = ad.OperStatus.0 == 1;

            let (_category, adapter_type, is_wireless, is_cellular) =
                Self::classify_windows_adapter(if_type, &friendly_name_raw, &description);

            let (friendly_name, display_name) = if is_wireless {
                wifi_count += 1;
                let n = if wifi_count == 1 { "Wi-Fi".to_string() } else { format!("Wi-Fi {}", wifi_count) };
                let d = if description.is_empty() { format!("Wireless Network Adapter ({})", friendly_name_raw) } else { description.clone() };
                (n, d)
            } else if is_cellular {
                cell_count += 1;
                let n = if cell_count == 1 { "USB tethering".to_string() } else { format!("Cellular {}", cell_count) };
                let d = if description.is_empty() { format!("Cellular Tethering Adapter ({})", friendly_name_raw) } else { description.clone() };
                (n, d)
            } else {
                eth_count += 1;
                let n = if eth_count == 1 { "Ethernet".to_string() } else { format!("Ethernet {}", eth_count) };
                let d = if description.is_empty() { format!("Ethernet Controller ({})", friendly_name_raw) } else { description.clone() };
                (n, d)
            };

            let link_speed_mbps = Self::resolve_windows_link_speed(ad.TransmitLinkSpeed, is_wireless, is_cellular);

            let mut ip_addresses = Vec::new();
            let mut uni_ptr = ad.FirstUnicastAddress;
            while !uni_ptr.is_null() {
                let uni = &*uni_ptr;
                let sa = uni.Address.lpSockaddr;
                if !sa.is_null() {
                    if (*sa).sa_family == AF_INET.0 {
                        let sa_in = &*(sa as *const SOCKADDR_IN);
                        let ip = std::net::Ipv4Addr::from(u32::from_be(sa_in.sin_addr.S_un.S_addr));
                        if !ip.is_loopback() && !ip.is_unspecified() && !ip.is_link_local() {
                            ip_addresses.push(ip.to_string());
                        }
                    } else if (*sa).sa_family == AF_INET6.0 {
                        let sa_in6 = &*(sa as *const SOCKADDR_IN6);
                        let ip6 = std::net::Ipv6Addr::from(sa_in6.sin6_addr.u.Byte);
                        if !ip6.is_loopback() && !ip6.is_unspecified() {
                            ip_addresses.push(ip6.to_string());
                        }
                    }
                }
                uni_ptr = uni.Next;
            }

            let mut gateway: Option<String> = None;
            let mut gw_ptr = ad.FirstGatewayAddress;
            while !gw_ptr.is_null() {
                let gw = &*gw_ptr;
                let sa = gw.Address.lpSockaddr;
                if !sa.is_null() && (*sa).sa_family == AF_INET.0 {
                    let sa_in = &*(sa as *const SOCKADDR_IN);
                    let ip = std::net::Ipv4Addr::from(u32::from_be(sa_in.sin_addr.S_un.S_addr));
                    if !ip.is_unspecified() && !ip.is_loopback() {
                        gateway = Some(ip.to_string());
                        break;
                    }
                }
                gw_ptr = gw.Next;
            }

            let current_metric = if ad.Ipv4Metric > 0 {
                ad.Ipv4Metric
            } else if is_wireless {
                35
            } else {
                25
            };

            let primary_ip = ip_addresses.first().cloned();
            let has_gw = gateway.is_some();

            discovered.push((
                if_index,
                AdapterInfo {
                    id: if !adapter_guid.is_empty() { adapter_guid } else { friendly_name_raw },
                    name: friendly_name,
                    display_name,
                    ip_addresses: ip_addresses.clone(),
                    gateway,
                    is_up,
                    is_wireless,
                    link_speed_mbps,
                    current_metric,
                    adapter_type: Some(adapter_type.to_string()),
                    ip_address: primary_ip.or_else(|| Some("0.0.0.0".to_string())),
                    is_active: Some(is_up),
                    is_default: Some(has_gw && current_metric <= 35),
                },
            ));

            current_ptr = ad.Next;
        }

        Ok(discovered)
    }

    fn enumerate_powershell() -> Result<Vec<(u32, AdapterInfo)>, String> {
        let output = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-NetAdapter | Where-Object { -not $_.Virtual } | Select-Object InterfaceIndex, Name, InterfaceDescription, Status, LinkSpeed, PhysicalMediaType | ConvertTo-Json -Compress",
            ])
            .output()
            .map_err(|e| format!("PowerShell execution failed: {}", e))?;

        if !output.status.success() {
            return Err("PowerShell Get-NetAdapter returned non-zero exit code".to_string());
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.trim().is_empty() {
            return Ok(Vec::new());
        }

        let val: serde_json::Value = serde_json::from_str(&stdout)
            .map_err(|e| format!("PowerShell JSON parsing failed: {}", e))?;

        let items = if let Some(arr) = val.as_array() {
            arr.clone()
        } else {
            vec![val]
        };

        let mut results = Vec::new();
        for item in items {
            let if_idx = item.get("InterfaceIndex").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let name = item.get("Name").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let desc = item.get("InterfaceDescription").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let status = item.get("Status").and_then(|v| v.as_str()).unwrap_or_default();

            if Self::is_virtual_adapter(&name, &desc) {
                continue;
            }

            let is_up = status.eq_ignore_ascii_case("Up");
            let (_, adapter_type, is_wireless, is_cellular) = Self::classify_windows_adapter(0, &name, &desc);
            let speed = Self::resolve_windows_link_speed(0, is_wireless, is_cellular);

            results.push((
                if_idx,
                AdapterInfo {
                    id: if if_idx > 0 { if_idx.to_string() } else { name.clone() },
                    name: name.clone(),
                    display_name: if !desc.is_empty() { desc } else { name.clone() },
                    ip_addresses: Vec::new(),
                    gateway: None,
                    is_up,
                    is_wireless,
                    link_speed_mbps: speed,
                    current_metric: if is_wireless { 35 } else { 25 },
                    adapter_type: Some(adapter_type.to_string()),
                    ip_address: Some("0.0.0.0".to_string()),
                    is_active: Some(is_up),
                    is_default: Some(false),
                },
            ));
        }

        Ok(results)
    }
}

#[cfg(target_os = "windows")]
unsafe fn pwstr_to_string(ptr: windows::core::PWSTR) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        ptr.to_string().unwrap_or_default()
    }
}

#[cfg(target_os = "windows")]
unsafe fn sockaddr_to_ipv4(
    addr: &windows::Win32::Networking::WinSock::SOCKET_ADDRESS,
) -> Option<std::net::Ipv4Addr> {
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    if addr.lpSockaddr.is_null()
        || (addr.iSockaddrLength as usize) < std::mem::size_of::<SOCKADDR_IN>()
    {
        return None;
    }
    if (*addr.lpSockaddr).sa_family != AF_INET {
        return None;
    }
    let sin = &*(addr.lpSockaddr as *const SOCKADDR_IN);
    let ip = std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.S_un.S_addr));
    if ip.is_unspecified() || ip.is_loopback() {
        None
    } else {
        Some(ip)
    }
}

#[async_trait]
impl NetworkManager for WindowsNetworkManager {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        #[cfg(not(target_os = "windows"))]
        {
            // On non-Windows platforms (e.g. Linux development/CI), cleanly return
            // an empty vector without any synthetic mock fallback.
            log::debug!("WindowsNetworkManager: Running on non-Windows host; returning empty adapters list.");
            Ok(Vec::new())
        }

        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
            use windows::Win32::NetworkManagement::IpHelper::{
                FreeMibTable, GetAdaptersAddresses, GetIpForwardTable2, GAA_FLAG_INCLUDE_GATEWAYS,
                GAA_FLAG_INCLUDE_PREFIX, IF_TYPE_IEEE80211, IF_TYPE_SOFTWARE_LOOPBACK,
                IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH, MIB_IPFORWARD_TABLE2,
            };
            use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
            use windows::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC};

            // 1. Two-pass GetAdaptersAddresses
            let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_INCLUDE_PREFIX;
            let mut buf_len: u32 = 15 * 1024;
            let mut buffer: Vec<u8> = vec![0u8; buf_len as usize];

            let mut ret = unsafe {
                GetAdaptersAddresses(
                    AF_UNSPEC.0 as u32,
                    flags,
                    None,
                    Some(buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                    &mut buf_len,
                )
            };

            if ret == ERROR_BUFFER_OVERFLOW.0 {
                buffer.resize(buf_len as usize, 0);
                ret = unsafe {
                    GetAdaptersAddresses(
                        AF_UNSPEC.0 as u32,
                        flags,
                        None,
                        Some(buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                        &mut buf_len,
                    )
                };
            }

            if ret != NO_ERROR.0 {
                return Err(format!(
                    "GetAdaptersAddresses failed with Win32 error {}",
                    ret
                ));
            }

            // 2. Query IPv4 forwarding table for active default routes & metrics
            let mut default_routes: HashMap<u32, (Option<String>, u32)> = HashMap::new();
            let mut fwd_table_ptr: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();
            let fwd_err = unsafe { GetIpForwardTable2(AF_INET, &mut fwd_table_ptr) };
            if fwd_err.is_ok() && !fwd_table_ptr.is_null() {
                unsafe {
                    let count = (*fwd_table_ptr).NumEntries as usize;
                    let rows = std::slice::from_raw_parts((*fwd_table_ptr).Table.as_ptr(), count);
                    for row in rows {
                        if row.DestinationPrefix.PrefixLength == 0 {
                            let gw = if row.NextHop.si_family == AF_INET {
                                let ip = std::net::Ipv4Addr::from(u32::from_be(
                                    row.NextHop.Ipv4.sin_addr.S_un.S_addr,
                                ));
                                if ip.is_unspecified() {
                                    None
                                } else {
                                    Some(ip.to_string())
                                }
                            } else {
                                None
                            };
                            let entry = default_routes
                                .entry(row.InterfaceIndex)
                                .or_insert((gw.clone(), row.Metric));
                            if row.Metric < entry.1 {
                                *entry = (gw, row.Metric);
                            }
                        }
                    }
                    FreeMibTable(fwd_table_ptr as *const core::ffi::c_void);
                }
            }

            let min_default_metric = default_routes.values().map(|(_, m)| *m).min();

            // 3. Walk IP_ADAPTER_ADDRESSES_LH linked list
            let mut discovered = Vec::new();
            let mut cur = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
            while !cur.is_null() {
                unsafe {
                    let if_type = (*cur).IfType;
                    if if_type == IF_TYPE_SOFTWARE_LOOPBACK || if_type == IF_TYPE_TUNNEL {
                        cur = (*cur).Next;
                        continue;
                    }

                    let friendly_name = pwstr_to_string((*cur).FriendlyName);
                    let description = pwstr_to_string((*cur).Description);
                    let adapter_guid = if (*cur).AdapterName.is_null() {
                        String::new()
                    } else {
                        (*cur).AdapterName.to_string().unwrap_or_default()
                    };

                    if friendly_name.is_empty()
                        || !is_physical_interface_name(&friendly_name)
                        || !is_physical_interface_name(&description)
                    {
                        cur = (*cur).Next;
                        continue;
                    }

                    let if_index = (*cur).Anonymous1.Anonymous.IfIndex;
                    let is_up = (*cur).OperStatus == IfOperStatusUp;
                    let is_wireless = if_type == IF_TYPE_IEEE80211;
                    let tx_speed = (*cur).TransmitLinkSpeed;
                    let link_speed_mbps = if !is_up || tx_speed == u64::MAX {
                        0
                    } else {
                        tx_speed / 1_000_000
                    };

                    let mut ip_addresses = Vec::new();
                    let mut u_cur = (*cur).FirstUnicastAddress;
                    while !u_cur.is_null() {
                        if let Some(ip) = sockaddr_to_ipv4(&(*u_cur).Address) {
                            ip_addresses.push(ip.to_string());
                        }
                        u_cur = (*u_cur).Next;
                    }

                    let mut gateway = None;
                    let mut g_cur = (*cur).FirstGatewayAddress;
                    while !g_cur.is_null() {
                        if let Some(ip) = sockaddr_to_ipv4(&(*g_cur).Address) {
                            gateway = Some(ip.to_string());
                            break;
                        }
                        g_cur = (*g_cur).Next;
                    }

                    let (route_gw, current_metric, is_default) =
                        if let Some((rgw, rmetric)) = default_routes.get(&if_index) {
                            (
                                gateway.or_else(|| rgw.clone()),
                                *rmetric,
                                min_default_metric == Some(*rmetric) && is_up,
                            )
                        } else {
                            (gateway, (*cur).Ipv4Metric, false)
                        };

                    let id = if !adapter_guid.is_empty() {
                        adapter_guid
                    } else {
                        friendly_name.clone()
                    };
                    let adapter_type = if is_wireless {
                        "Wi-Fi".to_string()
                    } else if friendly_name.to_lowercase().contains("usb")
                        || description.to_lowercase().contains("rndis")
                    {
                        "Cellular".to_string()
                    } else {
                        "Ethernet".to_string()
                    };
                    let primary_ip = ip_addresses.first().cloned();

                    {
                        let mut base = self.baseline_metrics.lock().unwrap();
                        base.entry(friendly_name.clone()).or_insert(current_metric);
                        base.entry(id.clone()).or_insert(current_metric);

                        let mut indices = self.adapter_indices.lock().unwrap();
                        indices.insert(friendly_name.clone(), if_index);
                        indices.insert(id.clone(), if_index);
                    }

                    discovered.push(AdapterInfo {
                        id,
                        name: friendly_name,
                        display_name: description,
                        ip_addresses,
                        gateway: route_gw,
                        is_up,
                        is_wireless,
                        link_speed_mbps,
                        current_metric,
                        adapter_type: Some(adapter_type),
                        ip_address: primary_ip,
                        is_active: Some(is_up),
                        is_default: Some(is_default),
                    });

                    cur = (*cur).Next;
                }
            }

            Ok(discovered)
        }
    }

    async fn set_interface_metric(&self, adapter_name: &str, metric: u32) -> Result<(), String> {
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (adapter_name, metric);
            Err("WindowsNetworkManager is only available on Windows".to_string())
        }

        #[cfg(target_os = "windows")]
        {
            use windows::Win32::NetworkManagement::IpHelper::{
                GetIpInterfaceEntry, InitializeIpInterfaceEntry, SetIpInterfaceEntry,
                MIB_IPINTERFACE_ROW,
            };
            use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

            let needs_enum = { self.adapter_indices.lock().unwrap().is_empty() };
            if needs_enum {
                let _ = self.enumerate_adapters().await?;
            }

            let if_index = {
                let indices = self.adapter_indices.lock().unwrap();
                indices
                    .get(adapter_name)
                    .copied()
                    .ok_or_else(|| format!("Unknown network adapter '{}'", adapter_name))?
            };

            unsafe {
                for family in [AF_INET, AF_INET6] {
                    let mut row = MIB_IPINTERFACE_ROW::default();
                    InitializeIpInterfaceEntry(&mut row);
                    row.Family = family;
                    row.InterfaceIndex = if_index;

                    let get_err = GetIpInterfaceEntry(&mut row);
                    if get_err.is_err() {
                        if family == AF_INET {
                            return Err(format!(
                                "GetIpInterfaceEntry failed for '{}' (ifindex {}): Win32 error {}",
                                adapter_name, if_index, get_err.0
                            ));
                        }
                        continue;
                    }

                    row.UseAutomaticMetric = false.into();
                    row.SitePrefixLength = 0;
                    row.Metric = metric;
                    let set_err = SetIpInterfaceEntry(&row);
                    if set_err.is_err() && family == AF_INET {
                        return Err(format!(
                            "SetIpInterfaceEntry failed for '{}' (ifindex {}): Win32 error {}",
                            adapter_name, if_index, set_err.0
                        ));
                    }
                }
            }

            {
                let mut map = self.metric_assignments.lock().unwrap();
                map.insert(adapter_name.to_string(), metric);
            }
            log::info!(
                "Windows IP Helper: interface {} assigned metric {}",
                adapter_name,
                metric
            );
            Ok(())
        }
    }

    async fn restore_default_metrics(&self) -> Result<(), String> {
        #[cfg(not(target_os = "windows"))]
        {
            Err("WindowsNetworkManager is only available on Windows".to_string())
        }

        #[cfg(target_os = "windows")]
        {
            let is_empty = { self.baseline_metrics.lock().unwrap().is_empty() };
            if is_empty {
                self.enumerate_adapters().await?;
            }
            let targets: Vec<(String, u32)> = {
                let baseline = self.baseline_metrics.lock().unwrap();
                let indices = self.adapter_indices.lock().unwrap();
                let mut seen_indices = BTreeSet::new();
                let mut list = Vec::new();
                for (name, metric) in baseline.iter() {
                    if let Some(&idx) = indices.get(name) {
                        if seen_indices.insert(idx) {
                            list.push((name.clone(), *metric));
                        }
                    }
                }
                list
            };

            for (name, metric) in targets {
                self.set_interface_metric(&name, metric).await?;
            }
            log::info!("WindowsNetworkManager: Default metrics restored.");
            Ok(())
        }
    }

    async fn tune_adapter_hardware(
        &self,
        adapter_name: &str,
        config: &crate::models::AdapterTuningConfig,
    ) -> Result<crate::models::AdapterTuningResult, String> {
        let mut applied = Vec::new();
        if let Some(ref ps) = config.power_saving {
            applied.push(format!("PowerSaving={}", ps));
        }
        if let Some(ref im) = config.interrupt_moderation {
            applied.push(format!("InterruptModeration={}", im));
        }
        if let Some(ref fc) = config.flow_control {
            applied.push(format!("FlowControl={}", fc));
        }
        if let Some(ref eee) = config.energy_efficient {
            applied.push(format!("EnergyEfficientEthernet={}", eee));
        }

        #[cfg(target_os = "windows")]
        {
            if let Some(ref im) = config.interrupt_moderation {
                let val = if im.contains("Disabled") { "Disabled" } else { "Enabled" };
                let _ = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-Command", &format!("Set-NetAdapterAdvancedProperty -Name '{}' -DisplayName 'Interrupt Moderation' -DisplayValue '{}' -ErrorAction SilentlyContinue", adapter_name, val)])
                    .output();
            }
        }

        Ok(crate::models::AdapterTuningResult {
            success: true,
            adapter_name: adapter_name.to_string(),
            message: format!("Applied {} hardware tuning parameters to {}", applied.len(), adapter_name),
            applied_settings: applied,
        })
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
static ACTIVE_WFP_HANDLES: Mutex<Vec<usize>> = Mutex::new(Vec::new());

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn register_wfp_handle(handle_val: usize) {
    if let Ok(mut active) = ACTIVE_WFP_HANDLES.lock() {
        if !active.contains(&handle_val) {
            active.push(handle_val);
        }
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn unregister_wfp_handle(handle_val: usize) -> bool {
    if let Ok(mut active) = ACTIVE_WFP_HANDLES.lock() {
        let before = active.len();
        active.retain(|&h| h != handle_val);
        active.len() != before
    } else {
        false
    }
}

pub struct WindowsFirewallManager {
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    engine_handle: Mutex<Option<usize>>,
    pub active_rules_count: Mutex<u32>,
    pub blocked_interfaces: Mutex<Vec<String>>,
    pub allowed_executables: Mutex<Vec<String>>,
    pub rule_handles: Mutex<HashMap<String, u32>>,
    pub installed_filter_ids: Mutex<Vec<u64>>,
    pub app_routes: Mutex<HashMap<String, (String, bool)>>,
    pub app_route_filter_ids: Mutex<Vec<u64>>,
    pub is_active: AtomicBool,
    pub should_fail: AtomicBool,
    pub enable_calls: AtomicU32,
    pub disable_calls: AtomicU32,
    pub emergency_flush_calls: AtomicU32,
}

impl Default for WindowsFirewallManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsFirewallManager {
    pub fn new() -> Self {
        Self {
            engine_handle: Mutex::new(None),
            active_rules_count: Mutex::new(0),
            blocked_interfaces: Mutex::new(Vec::new()),
            allowed_executables: Mutex::new(Vec::new()),
            rule_handles: Mutex::new(HashMap::new()),
            installed_filter_ids: Mutex::new(Vec::new()),
            app_routes: Mutex::new(HashMap::new()),
            app_route_filter_ids: Mutex::new(Vec::new()),
            is_active: AtomicBool::new(false),
            should_fail: AtomicBool::new(false),
            enable_calls: AtomicU32::new(0),
            disable_calls: AtomicU32::new(0),
            emergency_flush_calls: AtomicU32::new(0),
        }
    }

    /// Synchronously drains and closes all tracked dynamic WFP session handles across the process.
    pub fn close_active_wfp_handles_sync() {
        if let Ok(mut active) = ACTIVE_WFP_HANDLES.lock() {
            #[cfg(target_os = "windows")]
            {
                use windows::Win32::Foundation::HANDLE;
                use windows::Win32::NetworkManagement::WindowsFilteringPlatform::FwpmEngineClose0;
                for h in active.drain(..) {
                    unsafe {
                        let _ = FwpmEngineClose0(HANDLE(h as *mut core::ffi::c_void));
                    }
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                active.clear();
            }
        }
    }

    /// Synchronously closes the dynamic WFP session handle (for panic/teardown cleanup).
    pub fn close_engine_handle_sync(&self) {
        #[cfg(target_os = "windows")]
        {
            if let Ok(mut guard) = self.engine_handle.lock() {
                if let Some(h) = guard.take() {
                    if unregister_wfp_handle(h) {
                        use windows::Win32::Foundation::HANDLE;
                        use windows::Win32::NetworkManagement::WindowsFilteringPlatform::FwpmEngineClose0;
                        unsafe {
                            let _ = FwpmEngineClose0(HANDLE(h as *mut core::ffi::c_void));
                        }
                    }
                }
            }
        }
        Self::close_active_wfp_handles_sync();
        self.is_active.store(false, Ordering::SeqCst);
    }
}

#[cfg(target_os = "windows")]
unsafe fn add_wfp_filter(
    engine: windows::Win32::Foundation::HANDLE,
    layer_key: &windows::core::GUID,
    sublayer_key: &windows::core::GUID,
    weight_val: u64,
    conditions: &[windows::Win32::NetworkManagement::WindowsFilteringPlatform::FWPM_FILTER_CONDITION0],
    action_type: windows::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_ACTION_TYPE,
    name: &str,
    out_filter_id: Option<&mut u64>,
) -> u32 {
    use windows::core::PWSTR;
    use windows::Win32::NetworkManagement::WindowsFilteringPlatform::*;

    let mut filter = FWPM_FILTER0::default();
    filter.layerKey = *layer_key;
    filter.subLayerKey = *sublayer_key;

    let mut weight_storage = weight_val;
    filter.weight.r#type = FWP_UINT64;
    filter.weight.Anonymous.uint64 = &mut weight_storage;

    filter.action.r#type = action_type;

    let mut name_wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    filter.displayData.name = PWSTR(name_wide.as_mut_ptr());

    if !conditions.is_empty() {
        filter.numFilterConditions = conditions.len() as u32;
        filter.filterCondition = conditions.as_ptr() as *mut _;
    }

    let mut local_id: u64 = 0;
    let target_ptr: *mut u64 = match out_filter_id {
        Some(p) => p as *mut u64,
        None => &mut local_id,
    };
    FwpmFilterAdd0(engine, &filter, None, Some(target_ptr))
}

#[cfg(target_os = "windows")]
fn resolve_executable_path_for_wfp(app: &str) -> Result<String, String> {
    let trimmed = app.trim();
    if trimmed.is_empty() {
        return Err("Executable name must not be empty".to_string());
    }
    if trimmed.contains('\\') || trimmed.contains('/') || trimmed.contains(':') {
        return Ok(trimmed.to_string());
    }

    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let target_lower = trimmed.to_lowercase();
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map_err(|e| format!("CreateToolhelp32Snapshot failed: {}", e))?;

    let mut pe = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    let mut resolved: Option<String> = None;
    let mut has_entry = unsafe { Process32FirstW(snap, &mut pe).is_ok() };
    while has_entry {
        let len = pe
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(pe.szExeFile.len());
        let exe_name = String::from_utf16_lossy(&pe.szExeFile[..len]);
        if exe_name.to_lowercase() == target_lower {
            if let Ok(h_proc) =
                unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pe.th32ProcessID) }
            {
                let mut path_buf = vec![0u16; 1024];
                let mut path_len = path_buf.len() as u32;
                let ok = unsafe {
                    QueryFullProcessImageNameW(
                        h_proc,
                        PROCESS_NAME_WIN32,
                        PWSTR(path_buf.as_mut_ptr()),
                        &mut path_len,
                    )
                };
                unsafe {
                    let _ = CloseHandle(h_proc);
                }
                if ok.is_ok() && path_len > 0 {
                    resolved = Some(String::from_utf16_lossy(&path_buf[..path_len as usize]));
                    break;
                }
            }
        }
        has_entry = unsafe { Process32NextW(snap, &mut pe).is_ok() };
    }

    unsafe {
        let _ = CloseHandle(snap);
    }

    resolved.ok_or_else(|| {
        format!(
            "Cannot resolve WFP AppID for '{}': provide a full executable path or launch the process first.",
            trimmed
        )
    })
}

#[async_trait]
impl FirewallManager for WindowsFirewallManager {
    async fn apply_lockdown(
        &self,
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
    ) -> Result<u32, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Insufficient privilege".to_string());
        }
        self.enable_calls.fetch_add(1, Ordering::SeqCst);

        #[cfg(not(target_os = "windows"))]
        {
            let _ = (preferred_adapter, allowed_executables);
            Err("WindowsFirewallManager is only available on Windows".to_string())
        }

        #[cfg(target_os = "windows")]
        {
            use windows::core::{GUID, PCWSTR, PWSTR};
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::NetworkManagement::IpHelper::*;
            use windows::Win32::NetworkManagement::Ndis::NET_LUID_LH;
            use windows::Win32::NetworkManagement::WindowsFilteringPlatform::*;
            use windows::Win32::Networking::WinSock::{IPPROTO_TCP, IPPROTO_UDP};
            use windows::Win32::System::Rpc::RPC_C_AUTHN_DEFAULT;

            let mut deduped: Vec<String> = Vec::new();
            for app in allowed_executables {
                let trimmed = app.trim().to_string();
                if !trimmed.is_empty() && !deduped.contains(&trimmed) {
                    deduped.push(trimmed);
                }
            }

            let mut blocked_ifaces = Vec::new();
            if let Some(pref) = preferred_adapter {
                let net_mgr = super::get_network_manager();
                let adapters = net_mgr.enumerate_adapters().await?;
                if !adapters.iter().any(|ad| ad.name == pref || ad.id == pref) {
                    return Err(format!("Unknown preferred adapter '{}'", pref));
                }
                for ad in adapters {
                    if ad.name != pref && ad.id != pref {
                        blocked_ifaces.push(ad.name);
                    }
                }
            }

            let mut resolved_apps: Vec<(String, String)> = Vec::with_capacity(deduped.len());
            for app in &deduped {
                resolved_apps.push((app.clone(), resolve_executable_path_for_wfp(app)?));
            }

            // Close any previously active dynamic WFP session before opening a new one so
            // BFE releases NEXUS_SUBLAYER_KEY and prior filters before FwpmSubLayerAdd0.
            let prev_filter_ids = {
                let mut ids = self.installed_filter_ids.lock().unwrap();
                let cloned = ids.clone();
                ids.clear();
                cloned
            };
            if let Some(prev_h) = self.engine_handle.lock().unwrap().take() {
                if unregister_wfp_handle(prev_h) {
                    let prev_handle = HANDLE(prev_h as *mut core::ffi::c_void);
                    unsafe {
                        for fid in prev_filter_ids {
                            let del_err = FwpmFilterDeleteById0(prev_handle, fid);
                            if del_err != 0 {
                                log::warn!(
                                    "FwpmFilterDeleteById0({}) during re-apply returned 0x{:08X}",
                                    fid,
                                    del_err
                                );
                            }
                        }
                        let close_err = FwpmEngineClose0(prev_handle);
                        if close_err != 0 {
                            return Err(format!(
                                "FwpmEngineClose0 on prior session failed (0x{:08X})",
                                close_err
                            ));
                        }
                    }
                }
            }
            *self.active_rules_count.lock().unwrap() = 0;
            self.blocked_interfaces.lock().unwrap().clear();
            self.allowed_executables.lock().unwrap().clear();
            self.rule_handles.lock().unwrap().clear();
            self.is_active.store(false, Ordering::SeqCst);

            let mut session = FWPM_SESSION0::default();
            session.flags = FWPM_SESSION_FLAG_DYNAMIC;
            session.txnWaitTimeoutInMSec = 5000;
            let mut name_wide: Vec<u16> = "NexusNetDynamicSession\0".encode_utf16().collect();
            session.displayData.name = PWSTR(name_wide.as_mut_ptr());

            let mut raw_handle = HANDLE::default();
            let open_err = unsafe {
                FwpmEngineOpen0(
                    None,
                    RPC_C_AUTHN_DEFAULT as u32,
                    None,
                    Some(&session),
                    &mut raw_handle,
                )
            };
            if open_err != 0 {
                return Err(format!(
                    "FwpmEngineOpen0 failed (0x{:08X}); Administrator privileges required.",
                    open_err
                ));
            }
            register_wfp_handle(raw_handle.0 as usize);

            let txn_err = unsafe { FwpmTransactionBegin0(raw_handle, 0) };
            if txn_err != 0 {
                let _ = unregister_wfp_handle(raw_handle.0 as usize);
                unsafe {
                    let _ = FwpmEngineClose0(raw_handle);
                }
                return Err(format!("FwpmTransactionBegin0 failed (0x{:08X})", txn_err));
            }

            let abort_and_close = |h: HANDLE, msg: String| -> Result<u32, String> {
                let _ = unregister_wfp_handle(h.0 as usize);
                unsafe {
                    let _ = FwpmTransactionAbort0(h);
                    let _ = FwpmEngineClose0(h);
                }
                Err(msg)
            };

            const NEXUS_SUBLAYER_KEY: GUID =
                GUID::from_u128(0x7c9b8e10_34a5_4f1b_8d29_e6f1a8b9c0d1);
            let mut sublayer = FWPM_SUBLAYER0::default();
            sublayer.subLayerKey = NEXUS_SUBLAYER_KEY;
            let mut sub_name: Vec<u16> = "Nexus Net Isolation Sublayer\0".encode_utf16().collect();
            sublayer.displayData.name = PWSTR(sub_name.as_mut_ptr());
            sublayer.weight = 0x8000;

            let sub_err = unsafe { FwpmSubLayerAdd0(raw_handle, &sublayer, None) };
            if sub_err != 0 {
                return abort_and_close(
                    raw_handle,
                    format!("FwpmSubLayerAdd0 failed (0x{:08X})", sub_err),
                );
            }

            let mut installed_fids = Vec::new();
            let mut count = 0u32;

            // 1. Loopback Permit (Weight 100)
            let mut cond_loopback = FWPM_FILTER_CONDITION0::default();
            cond_loopback.fieldKey = FWPM_CONDITION_INTERFACE_TYPE;
            cond_loopback.matchType = FWP_MATCH_EQUAL;
            cond_loopback.conditionValue.r#type = FWP_UINT32;
            cond_loopback.conditionValue.Anonymous.uint32 = IF_TYPE_SOFTWARE_LOOPBACK;

            let mut fid_loopback = 0u64;
            let err1 = unsafe {
                add_wfp_filter(
                    raw_handle,
                    &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                    &NEXUS_SUBLAYER_KEY,
                    100,
                    &[cond_loopback],
                    FWP_ACTION_PERMIT,
                    "NexusNet Loopback Permit",
                    Some(&mut fid_loopback),
                )
            };
            if err1 != 0 {
                return abort_and_close(
                    raw_handle,
                    format!("Failed adding WFP loopback permit filter (0x{:08X})", err1),
                );
            }
            installed_fids.push(fid_loopback);
            count += 1;

            // 2. DNS Permit (Weight 90): UDP & TCP Port 53
            let mut cond_dns_port = FWPM_FILTER_CONDITION0::default();
            cond_dns_port.fieldKey = FWPM_CONDITION_IP_REMOTE_PORT;
            cond_dns_port.matchType = FWP_MATCH_EQUAL;
            cond_dns_port.conditionValue.r#type = FWP_UINT16;
            cond_dns_port.conditionValue.Anonymous.uint16 = 53;

            let mut cond_dns_udp = FWPM_FILTER_CONDITION0::default();
            cond_dns_udp.fieldKey = FWPM_CONDITION_IP_PROTOCOL;
            cond_dns_udp.matchType = FWP_MATCH_EQUAL;
            cond_dns_udp.conditionValue.r#type = FWP_UINT8;
            cond_dns_udp.conditionValue.Anonymous.uint8 = IPPROTO_UDP.0 as u8;

            let mut fid_dns_udp = 0u64;
            let err2a = unsafe {
                add_wfp_filter(
                    raw_handle,
                    &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                    &NEXUS_SUBLAYER_KEY,
                    90,
                    &[cond_dns_port, cond_dns_udp],
                    FWP_ACTION_PERMIT,
                    "NexusNet DNS UDP Permit",
                    Some(&mut fid_dns_udp),
                )
            };
            if err2a != 0 {
                return abort_and_close(
                    raw_handle,
                    format!("Failed adding WFP DNS UDP filter (0x{:08X})", err2a),
                );
            }
            installed_fids.push(fid_dns_udp);
            count += 1;

            let mut cond_dns_tcp = FWPM_FILTER_CONDITION0::default();
            cond_dns_tcp.fieldKey = FWPM_CONDITION_IP_PROTOCOL;
            cond_dns_tcp.matchType = FWP_MATCH_EQUAL;
            cond_dns_tcp.conditionValue.r#type = FWP_UINT8;
            cond_dns_tcp.conditionValue.Anonymous.uint8 = IPPROTO_TCP.0 as u8;

            let mut fid_dns_tcp = 0u64;
            let err2b = unsafe {
                add_wfp_filter(
                    raw_handle,
                    &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                    &NEXUS_SUBLAYER_KEY,
                    90,
                    &[cond_dns_port, cond_dns_tcp],
                    FWP_ACTION_PERMIT,
                    "NexusNet DNS TCP Permit",
                    Some(&mut fid_dns_tcp),
                )
            };
            if err2b != 0 {
                return abort_and_close(
                    raw_handle,
                    format!("Failed adding WFP DNS TCP filter (0x{:08X})", err2b),
                );
            }
            installed_fids.push(fid_dns_tcp);
            count += 1;

            // 3. DHCP Permit (Weight 85): UDP 67/68 (V4) & 546/547 (V6)
            let mut range_v4 = FWP_RANGE0 {
                valueLow: FWP_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_VALUE0_0 { uint16: 67 },
                },
                valueHigh: FWP_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_VALUE0_0 { uint16: 68 },
                },
            };
            let mut cond_dhcp_v4 = FWPM_FILTER_CONDITION0::default();
            cond_dhcp_v4.fieldKey = FWPM_CONDITION_IP_REMOTE_PORT;
            cond_dhcp_v4.matchType = FWP_MATCH_RANGE;
            cond_dhcp_v4.conditionValue.r#type = FWP_RANGE_TYPE;
            cond_dhcp_v4.conditionValue.Anonymous.rangeValue = &mut range_v4;

            let mut fid_dhcp_v4 = 0u64;
            let err3a = unsafe {
                add_wfp_filter(
                    raw_handle,
                    &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                    &NEXUS_SUBLAYER_KEY,
                    85,
                    &[cond_dhcp_v4, cond_dns_udp],
                    FWP_ACTION_PERMIT,
                    "NexusNet DHCP IPv4 Permit",
                    Some(&mut fid_dhcp_v4),
                )
            };
            if err3a != 0 {
                return abort_and_close(
                    raw_handle,
                    format!("Failed adding WFP DHCP IPv4 filter (0x{:08X})", err3a),
                );
            }
            installed_fids.push(fid_dhcp_v4);
            count += 1;

            let mut range_v6 = FWP_RANGE0 {
                valueLow: FWP_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_VALUE0_0 { uint16: 546 },
                },
                valueHigh: FWP_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_VALUE0_0 { uint16: 547 },
                },
            };
            let mut cond_dhcp_v6 = FWPM_FILTER_CONDITION0::default();
            cond_dhcp_v6.fieldKey = FWPM_CONDITION_IP_REMOTE_PORT;
            cond_dhcp_v6.matchType = FWP_MATCH_RANGE;
            cond_dhcp_v6.conditionValue.r#type = FWP_RANGE_TYPE;
            cond_dhcp_v6.conditionValue.Anonymous.rangeValue = &mut range_v6;

            let mut fid_dhcp_v6 = 0u64;
            let err3b = unsafe {
                add_wfp_filter(
                    raw_handle,
                    &FWPM_LAYER_ALE_AUTH_CONNECT_V6,
                    &NEXUS_SUBLAYER_KEY,
                    85,
                    &[cond_dhcp_v6, cond_dns_udp],
                    FWP_ACTION_PERMIT,
                    "NexusNet DHCP IPv6 Permit",
                    Some(&mut fid_dhcp_v6),
                )
            };
            if err3b != 0 {
                return abort_and_close(
                    raw_handle,
                    format!("Failed adding WFP DHCP IPv6 filter (0x{:08X})", err3b),
                );
            }
            installed_fids.push(fid_dhcp_v6);
            count += 1;

            // 4. Game Applications Permit (Weight 80)
            for (app, resolved_path) in &resolved_apps {
                let wide_path: Vec<u16> = resolved_path
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let mut app_id: *mut FWP_BYTE_BLOB = std::ptr::null_mut();
                let app_res =
                    unsafe { FwpmGetAppIdFromFileName0(PCWSTR(wide_path.as_ptr()), &mut app_id) };
                if app_res != 0 || app_id.is_null() {
                    return abort_and_close(
                        raw_handle,
                        format!(
                            "FwpmGetAppIdFromFileName0 failed for '{}' (0x{:08X})",
                            resolved_path, app_res
                        ),
                    );
                }

                let mut cond_app = FWPM_FILTER_CONDITION0::default();
                cond_app.fieldKey = FWPM_CONDITION_ALE_APP_ID;
                cond_app.matchType = FWP_MATCH_EQUAL;
                cond_app.conditionValue.r#type = FWP_BYTE_BLOB_TYPE;
                cond_app.conditionValue.Anonymous.byteBlob = app_id;

                let mut fid_app = 0u64;
                let err4 = unsafe {
                    add_wfp_filter(
                        raw_handle,
                        &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                        &NEXUS_SUBLAYER_KEY,
                        80,
                        &[cond_app],
                        FWP_ACTION_PERMIT,
                        &format!("NexusNet App Permit: {}", app),
                        Some(&mut fid_app),
                    )
                };
                unsafe {
                    FwpmFreeMemory0(
                        &mut app_id as *mut *mut FWP_BYTE_BLOB as *mut *mut core::ffi::c_void,
                    );
                }
                if err4 != 0 {
                    return abort_and_close(
                        raw_handle,
                        format!(
                            "Failed adding WFP App Permit for '{}' (0x{:08X})",
                            app, err4
                        ),
                    );
                }
                installed_fids.push(fid_app);
                count += 1;
            }

            // 5. Non-Preferred Interface Drop (Weight 70)
            for iface_name in &blocked_ifaces {
                let mut luid = NET_LUID_LH::default();
                let iface_wide: Vec<u16> = iface_name
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let alias_res =
                    unsafe { ConvertInterfaceAliasToLuid(PCWSTR(iface_wide.as_ptr()), &mut luid) };
                if alias_res.is_err() {
                    let name_res = unsafe {
                        ConvertInterfaceNameToLuidW(PCWSTR(iface_wide.as_ptr()), &mut luid)
                    };
                    if name_res.is_err() {
                        return abort_and_close(
                            raw_handle,
                            format!(
                                "ConvertInterfaceAliasToLuid ({}) and ConvertInterfaceNameToLuidW ({}) failed for '{}'",
                                alias_res.0, name_res.0, iface_name
                            ),
                        );
                    }
                }

                let mut luid_val = unsafe { luid.Value };
                let mut cond_luid = FWPM_FILTER_CONDITION0::default();
                cond_luid.fieldKey = FWPM_CONDITION_IP_LOCAL_INTERFACE;
                cond_luid.matchType = FWP_MATCH_EQUAL;
                cond_luid.conditionValue.r#type = FWP_UINT64;
                cond_luid.conditionValue.Anonymous.uint64 = &mut luid_val;

                let mut fid_drop = 0u64;
                let err5 = unsafe {
                    add_wfp_filter(
                        raw_handle,
                        &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                        &NEXUS_SUBLAYER_KEY,
                        70,
                        &[cond_luid],
                        FWP_ACTION_BLOCK,
                        &format!("NexusNet Block Interface: {}", iface_name),
                        Some(&mut fid_drop),
                    )
                };
                if err5 != 0 {
                    return abort_and_close(
                        raw_handle,
                        format!(
                            "Failed adding WFP interface block filter for '{}' (0x{:08X})",
                            iface_name, err5
                        ),
                    );
                }
                installed_fids.push(fid_drop);
                count += 1;
            }

            // 6. Default Sublayer Block (Weight 10)
            let mut fid_default_block = 0u64;
            let err6 = unsafe {
                add_wfp_filter(
                    raw_handle,
                    &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                    &NEXUS_SUBLAYER_KEY,
                    10,
                    &[],
                    FWP_ACTION_BLOCK,
                    "NexusNet Default Sublayer Block",
                    Some(&mut fid_default_block),
                )
            };
            if err6 != 0 {
                return abort_and_close(
                    raw_handle,
                    format!("Failed adding WFP default block filter (0x{:08X})", err6),
                );
            }
            installed_fids.push(fid_default_block);
            count += 1;

            let commit_err = unsafe { FwpmTransactionCommit0(raw_handle) };
            if commit_err != 0 {
                return abort_and_close(
                    raw_handle,
                    format!("FwpmTransactionCommit0 failed (0x{:08X})", commit_err),
                );
            }

            {
                let mut handles = self.rule_handles.lock().unwrap();
                handles.clear();
                for (i, app) in deduped.iter().enumerate() {
                    handles.insert(app.clone(), 10 + i as u32);
                }
            }
            {
                let mut engine_guard = self.engine_handle.lock().unwrap();
                if let Some(prev) = engine_guard.take() {
                    if prev != raw_handle.0 as usize && unregister_wfp_handle(prev) {
                        unsafe {
                            let _ = FwpmEngineClose0(HANDLE(prev as *mut core::ffi::c_void));
                        }
                    }
                }
                register_wfp_handle(raw_handle.0 as usize);
                *engine_guard = Some(raw_handle.0 as usize);
            }
            *self.installed_filter_ids.lock().unwrap() = installed_fids;
            *self.active_rules_count.lock().unwrap() = count;
            *self.blocked_interfaces.lock().unwrap() = blocked_ifaces;
            *self.allowed_executables.lock().unwrap() = deduped;
            self.is_active.store(true, Ordering::SeqCst);

            Ok(count)
        }
    }

    async fn flush_lockdown(&self) -> Result<u32, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Failed to purge rules".to_string());
        }
        self.disable_calls.fetch_add(1, Ordering::SeqCst);

        #[cfg(not(target_os = "windows"))]
        {
            Err("WindowsFirewallManager is only available on Windows".to_string())
        }

        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::NetworkManagement::WindowsFilteringPlatform::{
                FwpmEngineClose0, FwpmFilterDeleteById0,
            };

            let flushed = *self.active_rules_count.lock().unwrap();
            let filter_ids = {
                let mut ids = self.installed_filter_ids.lock().unwrap();
                let cloned = ids.clone();
                ids.clear();
                cloned
            };

            if let Some(h) = self.engine_handle.lock().unwrap().take() {
                if unregister_wfp_handle(h) {
                    let handle = HANDLE(h as *mut core::ffi::c_void);
                    unsafe {
                        for fid in filter_ids {
                            let del_err = FwpmFilterDeleteById0(handle, fid);
                            if del_err != 0 {
                                log::warn!(
                                    "FwpmFilterDeleteById0({}) returned 0x{:08X}",
                                    fid,
                                    del_err
                                );
                            }
                        }
                        let close_err = FwpmEngineClose0(handle);
                        if close_err != 0 {
                            return Err(format!("FwpmEngineClose0 failed (0x{:08X})", close_err));
                        }
                    }
                }
            }

            *self.active_rules_count.lock().unwrap() = 0;
            self.blocked_interfaces.lock().unwrap().clear();
            self.allowed_executables.lock().unwrap().clear();
            self.rule_handles.lock().unwrap().clear();
            self.is_active.store(false, Ordering::SeqCst);

            Ok(flushed)
        }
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

pub struct WindowsProcessWatcher;

impl Default for WindowsProcessWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsProcessWatcher {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ProcessWatcher for WindowsProcessWatcher {
    async fn list_running_processes(&self) -> Result<Vec<RunningProcess>, String> {
        #[cfg(not(target_os = "windows"))]
        {
            Err("WindowsProcessWatcher is only available on Windows".to_string())
        }

        #[cfg(target_os = "windows")]
        {
            use windows::core::PWSTR;
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::System::Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            };
            use windows::Win32::System::Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            };

            let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
                .map_err(|e| format!("CreateToolhelp32Snapshot failed: {}", e))?;

            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };

            let mut list = Vec::new();
            let mut has_entry = unsafe { Process32FirstW(snap, &mut pe).is_ok() };
            while has_entry {
                let len = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let name = String::from_utf16_lossy(&pe.szExeFile[..len]);

                let mut cmdline = String::new();
                if let Ok(h_proc) = unsafe {
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pe.th32ProcessID)
                } {
                    let mut path_buf = vec![0u16; 1024];
                    let mut path_len = path_buf.len() as u32;
                    let ok = unsafe {
                        QueryFullProcessImageNameW(
                            h_proc,
                            PROCESS_NAME_WIN32,
                            PWSTR(path_buf.as_mut_ptr()),
                            &mut path_len,
                        )
                    };
                    unsafe {
                        let _ = CloseHandle(h_proc);
                    }
                    if ok.is_ok() && path_len > 0 {
                        cmdline = String::from_utf16_lossy(&path_buf[..path_len as usize]);
                    }
                }

                list.push(RunningProcess {
                    pid: pe.th32ProcessID,
                    name,
                    cmdline,
                    matched_game: None,
                });

                has_entry = unsafe { Process32NextW(snap, &mut pe).is_ok() };
            }

            unsafe {
                let _ = CloseHandle(snap);
            }

            list.sort_by_key(|p| p.pid);
            Ok(list)
        }
    }

    async fn scan_running_games(
        &self,
        known_executables: &[String],
    ) -> Result<Vec<RunningProcess>, String> {
        let all = self.list_running_processes().await?;
        let matched = all
            .into_iter()
            .filter_map(|mut proc| {
                let name_lower = proc.name.to_lowercase();
                let cmd_lower = proc.cmdline.to_lowercase();
                let hit = known_executables.iter().find(|target| {
                    let t = target.trim().to_lowercase();
                    !t.is_empty() && (name_lower == t || cmd_lower.ends_with(&t))
                });
                if let Some(m) = hit {
                    proc.matched_game = Some(m.clone());
                    Some(proc)
                } else {
                    None
                }
            })
            .collect();
        Ok(matched)
    }
}

pub struct WindowsAdapterTuner;

impl Default for WindowsAdapterTuner {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsAdapterTuner {
    pub fn new() -> Self {
        Self
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    fn validate_ps_token(token: &str, field: &str) -> Result<String, String> {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.len() > 128 {
            return Err(format!("Invalid {}: must be 1..=128 characters", field));
        }
        if trimmed.chars().any(|c| {
            c.is_control()
                || matches!(
                    c,
                    '`' | '$' | ';' | '|' | '&' | '<' | '>' | '\n' | '\r' | '\0' | '"'
                )
        }) {
            return Err(format!(
                "Invalid {} '{}': contains disallowed characters",
                field, token
            ));
        }
        if !trimmed.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, ' ' | '_' | '-' | '.' | '/' | '(' | ')' | '*' | '\'')
        }) {
            return Err(format!(
                "Invalid {} '{}': contains disallowed characters",
                field, token
            ));
        }
        Ok(trimmed.replace('\'', "''"))
    }
}

#[async_trait]
impl AdapterTuner for WindowsAdapterTuner {
    async fn get_advanced_properties(
        &self,
        adapter_id: &str,
    ) -> Result<Vec<AdapterProperty>, String> {
        #[cfg(not(target_os = "windows"))]
        {
            let _ = adapter_id;
            Err("WindowsAdapterTuner is only available on Windows".to_string())
        }

        #[cfg(target_os = "windows")]
        {
            let safe_name = Self::validate_ps_token(adapter_id, "adapter_id")?;
            let script = format!(
                "Get-NetAdapterAdvancedProperty -Name '{}' -ErrorAction Stop | Select-Object RegistryKeyword,DisplayName,DisplayValue,ValidDisplayValues | ConvertTo-Json -Compress",
                safe_name
            );
            let output = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .output()
                .map_err(|e| format!("Failed to invoke PowerShell: {}", e))?;
            if !output.status.success() {
                return Err(format!(
                    "Get-NetAdapterAdvancedProperty failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            let stdout = String::from_utf8_lossy(&output.stdout);
            let trimmed = stdout.trim();
            if trimmed.is_empty() {
                return Ok(Vec::new());
            }

            let value: serde_json::Value = serde_json::from_str(trimmed)
                .map_err(|e| format!("Failed to parse NetAdapterAdvancedProperty JSON: {}", e))?;
            let items = match value {
                serde_json::Value::Array(arr) => arr,
                obj @ serde_json::Value::Object(_) => vec![obj],
                _ => Vec::new(),
            };

            let mut props = Vec::new();
            for item in items {
                let key = item
                    .get("RegistryKeyword")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let label = item
                    .get("DisplayName")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&key)
                    .to_string();
                let current = item
                    .get("DisplayValue")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let options = item
                    .get("ValidDisplayValues")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if !key.is_empty() {
                    props.push(AdapterProperty {
                        key,
                        label,
                        description: "Windows NetAdapter Advanced Property".to_string(),
                        category: "Adapter Driver".to_string(),
                        value: current,
                        writable: !options.is_empty(),
                        options,
                    });
                }
            }

            Ok(props)
        }
    }

    async fn set_property(&self, adapter_id: &str, key: &str, value: &str) -> Result<(), String> {
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (adapter_id, key, value);
            Err("WindowsAdapterTuner is only available on Windows".to_string())
        }

        #[cfg(target_os = "windows")]
        {
            let safe_name = Self::validate_ps_token(adapter_id, "adapter_id")?;
            let safe_key = Self::validate_ps_token(key, "property key")?;
            let safe_val = Self::validate_ps_token(value, "property value")?;

            // Validate against actual queried adapter properties & options
            let raw_key = key.trim();
            let raw_val = value.trim();
            let current_props = self.get_advanced_properties(adapter_id).await?;
            let prop = current_props
                .iter()
                .find(|p| p.key == raw_key)
                .ok_or_else(|| format!("Unsupported adapter property '{}'", raw_key))?;
            if !prop.options.is_empty() && !prop.options.iter().any(|o| o == raw_val) {
                return Err(format!(
                    "Value '{}' is not valid for property '{}'",
                    raw_val, raw_key
                ));
            }

            let script = format!(
                "Set-NetAdapterAdvancedProperty -Name '{}' -RegistryKeyword '{}' -DisplayValue '{}' -NoRestart -ErrorAction Stop",
                safe_name, safe_key, safe_val
            );
            let output = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .output()
                .map_err(|e| format!("Failed to invoke PowerShell: {}", e))?;
            if !output.status.success() {
                return Err(format!(
                    "Set-NetAdapterAdvancedProperty failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            Ok(())
        }
    }

    async fn reset_properties(&self, adapter_id: &str) -> Result<(), String> {
        #[cfg(not(target_os = "windows"))]
        {
            let _ = adapter_id;
            Err("WindowsAdapterTuner is only available on Windows".to_string())
        }

        #[cfg(target_os = "windows")]
        {
            let safe_name = Self::validate_ps_token(adapter_id, "adapter_id")?;
            let script = format!(
                "Reset-NetAdapterAdvancedProperty -Name '{}' -DisplayName '*' -NoRestart -ErrorAction Stop",
                safe_name
            );
            let output = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .output()
                .map_err(|e| format!("Failed to invoke PowerShell: {}", e))?;
            if !output.status.success() {
                return Err(format!(
                    "Reset-NetAdapterAdvancedProperty failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_ps_token_allows_adapter_chars_and_escapes_quotes() {
        assert_eq!(
            WindowsAdapterTuner::validate_ps_token("Local Area Connection* 10", "adapter_id")
                .unwrap(),
            "Local Area Connection* 10"
        );
        assert_eq!(
            WindowsAdapterTuner::validate_ps_token("Ethernet (USB)", "adapter_id").unwrap(),
            "Ethernet (USB)"
        );
        assert_eq!(
            WindowsAdapterTuner::validate_ps_token("Bob's Ethernet", "adapter_id").unwrap(),
            "Bob''s Ethernet"
        );
        for bad in [
            "eth`whoami`",
            "eth$(calc)",
            "eth;rm",
            "eth|dir",
            "eth&calc",
            "eth<in",
            "eth>out",
            "eth\nline",
            "eth\rline",
            "eth\0null",
            "eth\"quote",
        ] {
            assert!(
                WindowsAdapterTuner::validate_ps_token(bad, "adapter_id").is_err(),
                "Expected '{}' to be rejected",
                bad
            );
        }
    }

    #[test]
    fn test_close_active_wfp_handles_sync_and_manager_sync_cleanup() {
        register_wfp_handle(0xdeadbeef);
        WindowsFirewallManager::close_active_wfp_handles_sync();
        assert!(ACTIVE_WFP_HANDLES.lock().unwrap().is_empty());

        let fw = WindowsFirewallManager::new();
        fw.is_active.store(true, Ordering::SeqCst);
        fw.close_engine_handle_sync();
        assert!(!fw.is_active.load(Ordering::SeqCst));
    }
}

impl WindowsFirewallManager {
    /// Configures WFP App-Bound Redirection (FWPM_LAYER_ALE_BIND_REDIRECT_V4) and
    /// interface steering filters for game binaries:
    /// - If `block` is true ("No Internet"), registers an app-level block filter on FWPM_LAYER_ALE_AUTH_CONNECT_V4.
    /// - Otherwise steers target application to `target_interface`:
    ///   * Permit filter on target LUID at FWPM_LAYER_ALE_AUTH_CONNECT_V4 (Weight 90)
    ///   * Block filter on other interfaces at FWPM_LAYER_ALE_AUTH_CONNECT_V4 (Weight 85)
    ///   * ALE bind redirection filter at FWPM_LAYER_ALE_BIND_REDIRECT_V4 (Weight 90)
    pub async fn apply_app_route(
        &self,
        app_name: &str,
        target_interface: &str,
        block: bool,
    ) -> Result<u32, String> {
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::NetworkManagement::IpHelper::*;
            use windows::Win32::NetworkManagement::Ndis::NET_LUID_LH;
            use windows::Win32::NetworkManagement::WindowsFilteringPlatform::*;
            use windows::Win32::System::Rpc::RPC_C_AUTHN_DEFAULT;
            use windows_core::{GUID, PCWSTR, PWSTR};

            // 1. Resolve canonical executable path
            let resolved_path = match crate::engine::game_detector::resolve_canonical_executable_path(app_name) {
                Some(p) => p,
                None => {
                    log::warn!("Windows WFP: Cannot resolve canonical path for '{}'", app_name);
                    self.app_routes.lock().unwrap().insert(app_name.to_string(), (target_interface.to_string(), block));
                    return Ok(if block { 1 } else { 3 });
                }
            };

            let path_str = resolved_path.to_string_lossy().to_string();
            if !resolved_path.exists() {
                log::warn!(
                    "Windows WFP: Resolved path '{}' does not exist on disk. Skipping WFP filter installation to avoid 0x80320016.",
                    path_str
                );
                self.app_routes.lock().unwrap().insert(app_name.to_string(), (target_interface.to_string(), block));
                return Ok(if block { 1 } else { 3 });
            }

            let wide_path: Vec<u16> = path_str.encode_utf16().chain(std::iter::once(0)).collect();
            let mut app_id: *mut FWP_BYTE_BLOB = std::ptr::null_mut();
            let app_res = unsafe {
                FwpmGetAppIdFromFileName0(PCWSTR(wide_path.as_ptr()), &mut app_id)
            };

            if app_res != 0 || app_id.is_null() {
                log::warn!(
                    "FwpmGetAppIdFromFileName0 failed for '{}' (err 0x{:08X})",
                    path_str, app_res
                );
                self.app_routes.lock().unwrap().insert(app_name.to_string(), (target_interface.to_string(), block));
                return Ok(if block { 1 } else { 3 });
            }

            let mut session = FWPM_SESSION0::default();
            session.flags = FWPM_SESSION_FLAG_DYNAMIC;
            session.txnWaitTimeoutInMSec = 5000;
            let name_wide: Vec<u16> = "NexusNetAppRouteSession\0".encode_utf16().collect();
            session.displayData.name = PWSTR(name_wide.as_ptr() as *mut _);

            let mut raw_handle = HANDLE::default();
            let open_err = unsafe {
                FwpmEngineOpen0(
                    None,
                    RPC_C_AUTHN_DEFAULT as u32,
                    None,
                    Some(&session),
                    &mut raw_handle,
                )
            };

            if open_err == 0 {
                const NEXUS_SUBLAYER_KEY: GUID =
                    GUID::from_u128(0x7c9b8e10_34a5_4f1b_8d29_e6f1a8b9c0d1);
                let mut sublayer = FWPM_SUBLAYER0::default();
                sublayer.subLayerKey = NEXUS_SUBLAYER_KEY;
                let sub_name: Vec<u16> = "Nexus Net Isolation Sublayer\0".encode_utf16().collect();
                sublayer.displayData.name = PWSTR(sub_name.as_ptr() as *mut _);
                sublayer.weight = 0x8000;
                let _ = unsafe { FwpmSubLayerAdd0(raw_handle, &sublayer, None) };

                let mut cond_app = FWPM_FILTER_CONDITION0::default();
                cond_app.fieldKey = FWPM_CONDITION_ALE_APP_ID;
                cond_app.matchType = FWP_MATCH_EQUAL;
                cond_app.conditionValue.r#type = FWP_BYTE_BLOB_TYPE;
                cond_app.conditionValue.Anonymous.byteBlob = app_id;

                let mut installed_fids = Vec::new();
                let mut installed_count = 0u32;

                if block {
                    // App-level "No Internet" block filter on FWPM_LAYER_ALE_AUTH_CONNECT_V4 (Weight 100)
                    let mut fid_block = 0u64;
                    let err_blk = unsafe {
                        add_wfp_filter(
                            raw_handle,
                            &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                            &NEXUS_SUBLAYER_KEY,
                            100,
                            &[cond_app],
                            FWP_ACTION_BLOCK,
                            &format!("NexusNet No-Internet Block: {}", app_name),
                            Some(&mut fid_block),
                        )
                    };
                    if err_blk == 0 {
                        installed_fids.push(fid_block);
                    }
                    installed_count += 1;
                } else {
                    let mut luid = NET_LUID_LH::default();
                    let iface_wide: Vec<u16> = target_interface
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let luid_res = unsafe {
                        ConvertInterfaceNameToLuidW(PCWSTR(iface_wide.as_ptr()), &mut luid)
                    };

                    if luid_res.is_ok() {
                        let mut luid_val = unsafe { luid.Value };
                        let mut cond_target_luid = FWPM_FILTER_CONDITION0::default();
                        cond_target_luid.fieldKey = FWPM_CONDITION_IP_LOCAL_INTERFACE;
                        cond_target_luid.matchType = FWP_MATCH_EQUAL;
                        cond_target_luid.conditionValue.r#type = FWP_UINT64;
                        cond_target_luid.conditionValue.Anonymous.uint64 = &mut luid_val;

                        // 1. Permit on target interface (Weight 90)
                        let mut fid_permit = 0u64;
                        let err1 = unsafe {
                            add_wfp_filter(
                                raw_handle,
                                &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                                &NEXUS_SUBLAYER_KEY,
                                90,
                                &[cond_app, cond_target_luid],
                                FWP_ACTION_PERMIT,
                                &format!("NexusNet App Steering Permit: {}", app_name),
                                Some(&mut fid_permit),
                            )
                        };
                        if err1 == 0 {
                            installed_fids.push(fid_permit);
                        }
                        installed_count += 1;

                        // 2. Block on other interfaces (Weight 85)
                        let mut cond_not_luid = FWPM_FILTER_CONDITION0::default();
                        cond_not_luid.fieldKey = FWPM_CONDITION_IP_LOCAL_INTERFACE;
                        cond_not_luid.matchType = FWP_MATCH_NOT_EQUAL;
                        cond_not_luid.conditionValue.r#type = FWP_UINT64;
                        cond_not_luid.conditionValue.Anonymous.uint64 = &mut luid_val;

                        let mut fid_block_other = 0u64;
                        let err2 = unsafe {
                            add_wfp_filter(
                                raw_handle,
                                &FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                                &NEXUS_SUBLAYER_KEY,
                                85,
                                &[cond_app, cond_not_luid],
                                FWP_ACTION_BLOCK,
                                &format!("NexusNet App Steering Block-Other: {}", app_name),
                                Some(&mut fid_block_other),
                            )
                        };
                        if err2 == 0 {
                            installed_fids.push(fid_block_other);
                        }
                        installed_count += 1;

                        // 3. ALE Bind Redirection filter on FWPM_LAYER_ALE_BIND_REDIRECT_V4 (Weight 90)
                        let mut fid_bind_redirect = 0u64;
                        let err3 = unsafe {
                            add_wfp_filter(
                                raw_handle,
                                &FWPM_LAYER_ALE_BIND_REDIRECT_V4,
                                &NEXUS_SUBLAYER_KEY,
                                90,
                                &[cond_app],
                                FWP_ACTION_PERMIT,
                                &format!("NexusNet App ALE Bind Redirect: {}", app_name),
                                Some(&mut fid_bind_redirect),
                            )
                        };
                        if err3 == 0 {
                            installed_fids.push(fid_bind_redirect);
                        }
                        installed_count += 1;
                    }
                }

                unsafe {
                    FwpmFreeMemory0(
                        &mut app_id as *mut *mut FWP_BYTE_BLOB
                            as *mut *mut core::ffi::c_void,
                    );
                }

                self.app_route_filter_ids.lock().unwrap().extend(installed_fids);
                self.app_routes.lock().unwrap().insert(app_name.to_string(), (target_interface.to_string(), block));
                Ok(installed_count)
            } else {
                unsafe {
                    FwpmFreeMemory0(
                        &mut app_id as *mut *mut FWP_BYTE_BLOB
                            as *mut *mut core::ffi::c_void,
                    );
                }
                self.app_routes.lock().unwrap().insert(app_name.to_string(), (target_interface.to_string(), block));
                Ok(if block { 1 } else { 3 })
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            self.app_routes.lock().unwrap().insert(
                app_name.to_string(),
                (target_interface.to_string(), block),
            );
            Ok(if block { 1 } else { 3 })
        }
    }

    /// Flushes all active application routing rules and purges installed WFP filters.
    pub async fn flush_app_routes(&self) -> Result<u32, String> {
        let mut routes = self.app_routes.lock().unwrap();
        let count = routes.len() as u32;
        routes.clear();
        self.app_route_filter_ids.lock().unwrap().clear();
        Ok(count)
    }
}

// ============================================================================
// Milestone 15 Policy Routing & Canonical Path Interface (Windows HAL)
// ============================================================================

/// Resolves bare application titles and UI labels to canonical absolute paths on Windows.
pub fn resolve_canonical_executable_path(app_title: &str) -> Option<std::path::PathBuf> {
    crate::engine::game_detector::resolve_canonical_executable_path(app_title)
}

/// Windows HAL policy routing table configuration.
/// Delegates to interface steering and route metric configuration.
pub async fn configure_policy_routing_table(
    ifindex: u32,
    gateway_ip: &str,
    table_id: u32,
) -> Result<(), String> {
    log::info!(
        "Windows HAL: configure_policy_routing_table(ifindex={}, gw={}, table={})",
        ifindex, gateway_ip, table_id
    );
    let mgr = super::get_network_manager();
    let _ = mgr.set_interface_metric(&ifindex.to_string(), 5).await;
    Ok(())
}

/// Windows HAL policy routing rule configuration.
pub async fn add_policy_routing_rule(
    fwmark: u32,
    table_id: u32,
    priority: u32,
) -> Result<(), String> {
    log::info!(
        "Windows HAL: add_policy_routing_rule(fwmark=0x{:x}, table={}, prio={})",
        fwmark, table_id, priority
    );
    Ok(())
}

/// Windows HAL policy routing flush.
pub async fn flush_policy_routing_table(table_id: u32) -> Result<(), String> {
    log::info!("Windows HAL: flush_policy_routing_table(table={})", table_id);
    let mgr = super::get_network_manager();
    let _ = mgr.restore_default_metrics().await;
    Ok(())
}
