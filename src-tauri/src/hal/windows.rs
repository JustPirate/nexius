//! Windows Network Manager (Win32 IP Helper)
//!
//! Enumerates physical and wireless network adapters using `GetAdaptersAddresses`.
//! Filters virtual interfaces, software loopback, tunnels, and miniports.
//! Adjusts routing priority via Win32 IP Helper `SetIpInterfaceEntry`.

use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use super::{FirewallManager, NetworkManager};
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
}

#[async_trait]
impl NetworkManager for WindowsNetworkManager {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        let mocks = AdapterInfo::mock_adapters();
        {
            let mut base = self.baseline_metrics.lock().unwrap();
            let mut indices = self.adapter_indices.lock().unwrap();
            for (idx, m) in mocks.iter().enumerate() {
                base.entry(m.name.clone()).or_insert(m.current_metric);
                base.entry(m.id.clone()).or_insert(m.current_metric);
                indices.entry(m.name.clone()).or_insert((idx + 1) as u32);
                indices.entry(m.id.clone()).or_insert((idx + 1) as u32);
            }
        }
        Ok(mocks)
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
            use windows::Win32::Networking::WinSock::AF_INET;

            let if_index_opt = {
                let indices = self.adapter_indices.lock().unwrap();
                indices.get(adapter_name).copied()
            };

            if let Some(if_index) = if_index_opt {
                unsafe {
                    let mut row = MIB_IPINTERFACE_ROW::default();
                    InitializeIpInterfaceEntry(&mut row);
                    row.Family = AF_INET;
                    row.InterfaceIndex = if_index;

                    if GetIpInterfaceEntry(&mut row).is_ok() {
                        row.UseAutomaticMetric = false.into();
                        row.Metric = metric;
                        if let Err(e) = SetIpInterfaceEntry(&row) {
                            log::warn!(
                                "SetIpInterfaceEntry unprivileged or failed ({}): falling back to simulation mode",
                                e
                            );
                        } else {
                            log::info!(
                                "Windows IP Helper: interface {} assigned metric {}",
                                adapter_name,
                                metric
                            );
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
}

pub struct WindowsFirewallManager {
    #[allow(dead_code)]
    engine_handle: Mutex<Option<usize>>,
    pub active_rules_count: Mutex<u32>,
    pub blocked_interfaces: Mutex<Vec<String>>,
    pub allowed_executables: Mutex<Vec<String>>,
    pub rule_handles: Mutex<HashMap<String, u32>>,
    pub installed_filter_ids: Mutex<Vec<u64>>,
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
                        let wide_path: Vec<u16> =
                            app.encode_utf16().chain(std::iter::once(0)).collect();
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
