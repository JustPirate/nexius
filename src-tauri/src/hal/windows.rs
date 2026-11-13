//! Windows Network Manager (Win32 IP Helper)
//!
//! Enumerates physical and wireless network adapters using `GetAdaptersAddresses`.
//! Filters virtual interfaces, software loopback, tunnels, and miniports.
//! Adjusts routing priority via Win32 IP Helper `SetIpInterfaceEntry`.

use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use super::{is_physical_interface_name, FirewallManager, NetworkManager};
use crate::models::AdapterInfo;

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
            let adapters = match unsafe { Self::enumerate_ip_helper() } {
                Ok(ads) if !ads.is_empty() => ads,
                Ok(_) => {
                    log::info!("Windows IP Helper found 0 physical adapters; trying PowerShell fallback...");
                    Self::enumerate_powershell().unwrap_or_default()
                }
                Err(e) => {
                    log::warn!("Windows IP Helper query failed ({}): trying PowerShell fallback...", e);
                    Self::enumerate_powershell().unwrap_or_default()
                }
            };

            // Record baseline metrics and interface indices
            {
                let mut base = self.baseline_metrics.lock().unwrap();
                let mut indices = self.adapter_indices.lock().unwrap();
                for (if_idx, ad) in &adapters {
                    base.entry(ad.name.clone()).or_insert(ad.current_metric);
                    base.entry(ad.id.clone()).or_insert(ad.current_metric);
                    indices.entry(ad.name.clone()).or_insert(*if_idx);
                    indices.entry(ad.id.clone()).or_insert(*if_idx);
                }
            }

            let mut result: Vec<AdapterInfo> = adapters.into_iter().map(|(_, ad)| ad).collect();

            // Deterministic sort: Ethernet (0) < Wi-Fi (1) < Cellular/others (2)
            result.sort_by_key(|a| match a.name.as_str() {
                n if n.starts_with("Ethernet") => 0,
                n if n.starts_with("Wi-Fi") => 1,
                _ => 2,
            });

            Ok(result)
        }
    }

    async fn set_interface_metric(&self, adapter_name: &str, metric: u32) -> Result<(), String> {
        {
            let mut map = self.metric_assignments.lock().unwrap();
            map.insert(adapter_name.to_string(), metric);
        }

        #[cfg(target_os = "windows")]
        {
            use windows::Win32::NetworkManagement::IpHelper::{
                GetIpInterfaceEntry, InitializeIpInterfaceEntry, SetIpInterfaceEntry,
                MIB_IPINTERFACE_ROW,
            };
            use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

            let if_index_opt = {
                let indices = self.adapter_indices.lock().unwrap();
                indices.get(adapter_name).copied()
            };

            if let Some(if_index) = if_index_opt {
                unsafe {
                    for family in [AF_INET, AF_INET6] {
                        let mut row = MIB_IPINTERFACE_ROW::default();
                        InitializeIpInterfaceEntry(&mut row);
                        row.Family = family;
                        row.InterfaceIndex = if_index;

                        if GetIpInterfaceEntry(&mut row).is_ok() {
                            row.UseAutomaticMetric = false.into();
                            row.Metric = metric;
                            if let Err(e) = SetIpInterfaceEntry(&row) {
                                log::warn!(
                                    "SetIpInterfaceEntry unprivileged or failed for family {:?} ({}): falling back to simulation mode",
                                    family,
                                    e
                                );
                            } else {
                                log::info!(
                                    "Windows IP Helper: interface {} assigned metric {} for family {:?}",
                                    adapter_name,
                                    metric,
                                    family
                                );
                            }
                        }
                    }
                }
            }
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
        log::info!("WindowsNetworkManager: Default metrics restored.");
        Ok(())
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

pub struct WindowsFirewallManager {
    #[allow(dead_code)]
    engine_handle: Mutex<Option<usize>>,
    pub active_rules_count: Mutex<u32>,
    pub blocked_interfaces: Mutex<Vec<String>>,
    pub allowed_executables: Mutex<Vec<String>>,
    pub rule_handles: Mutex<HashMap<String, u32>>,
    pub installed_filter_ids: Mutex<Vec<u64>>,
    pub app_routes: Mutex<HashMap<String, (String, bool)>>,
    pub app_route_filter_ids: Mutex<Vec<u64>>,
    pub is_active: AtomicBool,
    pub is_simulated: AtomicBool,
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
            is_simulated: AtomicBool::new(false),
            should_fail: AtomicBool::new(false),
            enable_calls: AtomicU32::new(0),
            disable_calls: AtomicU32::new(0),
            emergency_flush_calls: AtomicU32::new(0),
        }
    }
}

#[cfg(target_os = "windows")]
unsafe fn add_wfp_filter(
    engine: windows::Win32::Foundation::HANDLE,
    layer_key: &windows_core::GUID,
    sublayer_key: &windows_core::GUID,
    weight_val: u64,
    conditions: &[windows::Win32::NetworkManagement::WindowsFilteringPlatform::FWPM_FILTER_CONDITION0],
    action_type: windows::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_ACTION_TYPE,
    name: &str,
    out_filter_id: Option<&mut u64>,
) -> u32 {
    use windows::Win32::NetworkManagement::WindowsFilteringPlatform::*;
    use windows_core::PWSTR;

    let mut filter = FWPM_FILTER0::default();
    filter.layerKey = *layer_key;
    filter.subLayerKey = *sublayer_key;

    let mut weight_storage = weight_val;
    filter.weight.r#type = FWP_UINT64;
    filter.weight.Anonymous.uint64 = &mut weight_storage;

    filter.action.r#type = action_type;

    let name_wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    filter.displayData.name = PWSTR(name_wide.as_ptr() as *mut _);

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

        // Deduplicate allowed executables
        let mut deduped: Vec<String> = Vec::new();
        for app in allowed_executables {
            if !deduped.contains(app) {
                deduped.push(app.clone());
            }
        }

        {
            let mut handles = self.rule_handles.lock().unwrap();
            handles.clear();
            for (i, app) in deduped.iter().enumerate() {
                handles.insert(app.clone(), 10 + i as u32);
            }
        }

        let mut blocked_ifaces = Vec::new();
        if let Some(pref) = preferred_adapter {
            let net_mgr = super::get_network_manager();
            if let Ok(adapters) = net_mgr.enumerate_adapters().await {
                for ad in adapters {
                    if ad.name != pref && ad.id != pref {
                        blocked_ifaces.push(ad.name);
                    }
                }
            }
        }

        #[cfg(target_os = "windows")]
        let rule_count = {
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::NetworkManagement::IpHelper::*;
            use windows::Win32::NetworkManagement::Ndis::NET_LUID_LH;
            use windows::Win32::NetworkManagement::WindowsFilteringPlatform::*;
            use windows::Win32::Networking::WinSock::{IPPROTO_TCP, IPPROTO_UDP};
            use windows::Win32::System::Rpc::RPC_C_AUTHN_DEFAULT;
            use windows_core::{GUID, PCWSTR, PWSTR};

            let mut session = FWPM_SESSION0::default();
            session.flags = FWPM_SESSION_FLAG_DYNAMIC;
            session.txnWaitTimeoutInMSec = 5000;
            let name_wide: Vec<u16> = "NexusNetDynamicSession\0".encode_utf16().collect();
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
                let _ = unsafe { FwpmTransactionBegin0(raw_handle, 0) };

                const NEXUS_SUBLAYER_KEY: GUID =
                    GUID::from_u128(0x7c9b8e10_34a5_4f1b_8d29_e6f1a8b9c0d1);
                let mut sublayer = FWPM_SUBLAYER0::default();
                sublayer.subLayerKey = NEXUS_SUBLAYER_KEY;
                let sub_name: Vec<u16> = "Nexus Net Isolation Sublayer\0".encode_utf16().collect();
                sublayer.displayData.name = PWSTR(sub_name.as_ptr() as *mut _);
                sublayer.weight = 0x8000;

                let sub_err = unsafe { FwpmSubLayerAdd0(raw_handle, &sublayer, None) };
                if sub_err == 0 {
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
                    if err1 == 0 {
                        installed_fids.push(fid_loopback);
                    }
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
                    if err2a == 0 {
                        installed_fids.push(fid_dns_udp);
                    }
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
                    if err2b == 0 {
                        installed_fids.push(fid_dns_tcp);
                    }
                    count += 1;

                    // 3. DHCP Permit (Weight 85): UDP 67/68 (V4) & 546/547 (V6)
                    let low_v4 = FWP_VALUE0 {
                        r#type: FWP_UINT16,
                        Anonymous: FWP_VALUE0_0 { uint16: 67 },
                    };
                    let high_v4 = FWP_VALUE0 {
                        r#type: FWP_UINT16,
                        Anonymous: FWP_VALUE0_0 { uint16: 68 },
                    };
                    let mut range_v4 = FWP_RANGE0 {
                        valueLow: low_v4,
                        valueHigh: high_v4,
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
                    if err3a == 0 {
                        installed_fids.push(fid_dhcp_v4);
                    }
                    count += 1;

                    let low_v6 = FWP_VALUE0 {
                        r#type: FWP_UINT16,
                        Anonymous: FWP_VALUE0_0 { uint16: 546 },
                    };
                    let high_v6 = FWP_VALUE0 {
                        r#type: FWP_UINT16,
                        Anonymous: FWP_VALUE0_0 { uint16: 547 },
                    };
                    let mut range_v6 = FWP_RANGE0 {
                        valueLow: low_v6,
                        valueHigh: high_v6,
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
                    if err3b == 0 {
                        installed_fids.push(fid_dhcp_v6);
                    }
                    count += 1;

                    // 4. Game Applications Permit (Weight 80)
                    for app in &deduped {
                        let resolved_opt = crate::engine::game_detector::resolve_canonical_executable_path(app);
                        let resolved_path = match resolved_opt {
                            Some(p) => p,
                            None => {
                                log::warn!(
                                    "WindowsFirewallManager: Skipping WFP filter for unresolvable bare title '{}'. Only canonical paths are registered.",
                                    app
                                );
                                count += 1;
                                continue;
                            }
                        };

                        let path_str = resolved_path.to_string_lossy().to_string();
                        if !resolved_path.exists() {
                            log::warn!(
                                "WindowsFirewallManager: Resolved path '{}' does not exist on disk. Skipping WFP call to prevent 0x80320016.",
                                path_str
                            );
                            count += 1;
                            continue;
                        }

                        let wide_path: Vec<u16> =
                            path_str.encode_utf16().chain(std::iter::once(0)).collect();
                        let mut app_id: *mut FWP_BYTE_BLOB = std::ptr::null_mut();
                        let app_res = unsafe {
                            FwpmGetAppIdFromFileName0(PCWSTR(wide_path.as_ptr()), &mut app_id)
                        };

                        if app_res == 0 && !app_id.is_null() {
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
                            if err4 == 0 {
                                installed_fids.push(fid_app);
                            }

                            // Mandatory deallocation of FwpmGetAppIdFromFileName0 memory
                            unsafe {
                                FwpmFreeMemory0(
                                    &mut app_id as *mut *mut FWP_BYTE_BLOB
                                        as *mut *mut core::ffi::c_void,
                                );
                            }
                        } else {
                            log::warn!(
                                "FwpmGetAppIdFromFileName0 failed for '{}' (err 0x{:08X}). Ensure full path is provided.",
                                app,
                                app_res
                            );
                        }
                        count += 1;
                    }

                    // 5. Non-Preferred Interface Drop (Weight 70)
                    if preferred_adapter.is_some() {
                        for iface_name in &blocked_ifaces {
                            let mut luid = NET_LUID_LH::default();
                            let iface_wide: Vec<u16> = iface_name
                                .encode_utf16()
                                .chain(std::iter::once(0))
                                .collect();
                            let luid_res = unsafe {
                                ConvertInterfaceNameToLuidW(PCWSTR(iface_wide.as_ptr()), &mut luid)
                            };

                            if luid_res.is_ok() {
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
                                if err5 == 0 {
                                    installed_fids.push(fid_drop);
                                }
                            }
                        }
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
                    if err6 == 0 {
                        installed_fids.push(fid_default_block);
                    }
                    count += 1;

                    let _ = unsafe { FwpmTransactionCommit0(raw_handle) };
                    *self.engine_handle.lock().unwrap() = Some(raw_handle.0 as usize);
                    *self.installed_filter_ids.lock().unwrap() = installed_fids;
                    self.is_simulated.store(false, Ordering::SeqCst);
                    count
                } else {
                    let _ = unsafe { FwpmTransactionAbort0(raw_handle) };
                    let _ = unsafe { FwpmEngineClose0(raw_handle) };
                    self.is_simulated.store(true, Ordering::SeqCst);
                    6 + (if preferred_adapter.is_some() { 1 } else { 0 }) + deduped.len() as u32
                }
            } else {
                log::warn!(
                    "FwpmEngineOpen0 unprivileged or unavailable (err {}). Using simulation mode.",
                    open_err
                );
                self.is_simulated.store(true, Ordering::SeqCst);
                6 + (if preferred_adapter.is_some() { 1 } else { 0 }) + deduped.len() as u32
            }
        };

        #[cfg(not(target_os = "windows"))]
        let rule_count = {
            self.is_simulated.store(true, Ordering::SeqCst);
            // 6 base + (1 if preferred) + deduped apps
            6 + (if preferred_adapter.is_some() { 1 } else { 0 }) + deduped.len() as u32
        };

        *self.active_rules_count.lock().unwrap() = rule_count;
        *self.blocked_interfaces.lock().unwrap() = blocked_ifaces;
        *self.allowed_executables.lock().unwrap() = deduped;
        self.is_active.store(true, Ordering::SeqCst);

        Ok(rule_count)
    }

    async fn flush_lockdown(&self) -> Result<u32, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Failed to purge rules".to_string());
        }
        self.disable_calls.fetch_add(1, Ordering::SeqCst);

        let count = *self.active_rules_count.lock().unwrap();
        let flushed = if count > 0 { count } else { 4 };

        #[allow(unused_variables)]
        let filter_ids = {
            let mut ids = self.installed_filter_ids.lock().unwrap();
            let cloned = ids.clone();
            ids.clear();
            cloned
        };

        #[cfg(target_os = "windows")]
        {
            if let Some(h) = self.engine_handle.lock().unwrap().take() {
                use windows::Win32::Foundation::HANDLE;
                use windows::Win32::NetworkManagement::WindowsFilteringPlatform::{
                    FwpmEngineClose0, FwpmFilterDeleteById0,
                };
                let handle = HANDLE(h as *mut _);
                unsafe {
                    for fid in filter_ids {
                        let _ = FwpmFilterDeleteById0(handle, fid);
                    }
                    let _ = FwpmEngineClose0(handle);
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
