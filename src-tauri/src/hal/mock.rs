//! Mock Network Manager for In-Memory & CI Testing

#![cfg(any(test, feature = "test-helpers"))]
#![allow(deprecated)]

use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use super::{FirewallManager, NetworkManager};
use crate::models::AdapterInfo;

#[deprecated(
    since = "0.1.0",
    note = "MockNetworkManager is an architectural HAL test double deprecated under Milestone 12 and gated exclusively for test environments."
)]
pub struct MockNetworkManager {
    pub adapters: Mutex<Vec<AdapterInfo>>,
    pub metric_assignments: Mutex<HashMap<String, u32>>,
    pub baseline_metrics: Mutex<HashMap<String, u32>>,
    pub should_fail: AtomicBool,
}

impl Default for MockNetworkManager {
    fn default() -> Self {
        Self::new()
    }
}

impl MockNetworkManager {
    pub fn new() -> Self {
        let default_adapters = vec![
            AdapterInfo {
                id: "eth0".to_string(),
                name: "Ethernet".to_string(),
                display_name: "Intel(R) Ethernet Controller I225-V".to_string(),
                ip_addresses: vec!["192.168.1.150".to_string()],
                gateway: Some("192.168.1.1".to_string()),
                is_up: true,
                is_wireless: false,
                link_speed_mbps: 1000,
                current_metric: 25,
                adapter_type: Some("Ethernet".to_string()),
                ip_address: Some("192.168.1.150".to_string()),
                is_active: Some(true),
                is_default: Some(false),
            },
            AdapterInfo {
                id: "wlan0".to_string(),
                name: "Wi-Fi".to_string(),
                display_name: "Intel(R) Wi-Fi 6E AX211 160MHz".to_string(),
                ip_addresses: vec!["192.168.1.151".to_string()],
                gateway: Some("192.168.1.1".to_string()),
                is_up: true,
                is_wireless: true,
                link_speed_mbps: 512,
                current_metric: 10,
                adapter_type: Some("Wi-Fi".to_string()),
                ip_address: Some("192.168.1.151".to_string()),
                is_active: Some(true),
                is_default: Some(true),
            },
            AdapterInfo {
                id: "usb0".to_string(),
                name: "USB tethering".to_string(),
                display_name: "Remote NDIS Compatible Device".to_string(),
                ip_addresses: vec!["192.168.42.129".to_string()],
                gateway: Some("192.168.42.1".to_string()),
                is_up: true,
                is_wireless: false,
                link_speed_mbps: 312,
                current_metric: 35,
                adapter_type: Some("Cellular".to_string()),
                ip_address: Some("192.168.42.129".to_string()),
                is_active: Some(true),
                is_default: Some(false),
            },
        ];

        let mut baseline = HashMap::new();
        for a in &default_adapters {
            baseline.insert(a.name.clone(), a.current_metric);
        }

        Self {
            adapters: Mutex::new(default_adapters),
            metric_assignments: Mutex::new(HashMap::new()),
            baseline_metrics: Mutex::new(baseline),
            should_fail: AtomicBool::new(false),
        }
    }
}

#[async_trait]
impl NetworkManager for MockNetworkManager {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Netlink enumeration failed: EPERM".to_string());
        }
        let list = self.adapters.lock().unwrap().clone();
        Ok(list)
    }

    async fn set_interface_metric(&self, adapter_name: &str, metric: u32) -> Result<(), String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Failed to set interface metric: Permission denied".to_string());
        }
        {
            let mut map = self.metric_assignments.lock().unwrap();
            map.insert(adapter_name.to_string(), metric);
        }
        {
            let mut adapters = self.adapters.lock().unwrap();
            for ad in adapters.iter_mut() {
                if ad.name == adapter_name {
                    ad.current_metric = metric;
                }
            }
        }
        Ok(())
    }

    async fn restore_default_metrics(&self) -> Result<(), String> {
        let baseline = self.baseline_metrics.lock().unwrap().clone();
        {
            let mut current = self.metric_assignments.lock().unwrap();
            for (name, metric) in &baseline {
                current.insert(name.clone(), *metric);
            }
        }
        {
            let mut adapters = self.adapters.lock().unwrap();
            for ad in adapters.iter_mut() {
                if let Some(m) = baseline.get(&ad.name) {
                    ad.current_metric = *m;
                }
            }
        }
        Ok(())
    }

    async fn tune_adapter_hardware(
        &self,
        adapter_name: &str,
        config: &crate::models::AdapterTuningConfig,
    ) -> Result<crate::models::AdapterTuningResult, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Hardware tuning failed: device not ready".to_string());
        }
        let mut applied = Vec::new();
        if let Some(ref p) = config.power_saving {
            applied.push(format!("power_saving={}", p));
        }
        if let Some(ref t) = config.transmit_power {
            applied.push(format!("transmit_power={}", t));
        }
        if let Some(ref r) = config.roaming {
            applied.push(format!("roaming={}", r));
        }
        if let Some(ref f) = config.flow_control {
            applied.push(format!("flow_control={}", f));
        }
        if let Some(ref im) = config.interrupt_moderation {
            applied.push(format!("interrupt_moderation={}", im));
        }
        Ok(crate::models::AdapterTuningResult {
            success: true,
            adapter_name: adapter_name.to_string(),
            message: format!("Successfully tuned {} hardware parameters on {}", applied.len(), adapter_name),
            applied_settings: applied,
        })
    }
}

#[deprecated(
    since = "0.1.0",
    note = "MockFirewallManager is an architectural HAL test double deprecated under Milestone 12 and gated exclusively for test environments."
)]
pub struct MockFirewallManager {
    pub is_active: AtomicBool,
    pub rules_count: Mutex<u32>,
    pub blocked_interfaces: Mutex<Vec<String>>,
    pub allowed_executables: Mutex<Vec<String>>,
    pub rule_handles: Mutex<HashMap<String, u32>>,
    pub should_fail: AtomicBool,
    pub enable_calls: AtomicU32,
    pub disable_calls: AtomicU32,
    pub emergency_flush_calls: AtomicU32,
}

impl Default for MockFirewallManager {
    fn default() -> Self {
        Self::new()
    }
}

impl MockFirewallManager {
    pub fn new() -> Self {
        Self {
            is_active: AtomicBool::new(false),
            rules_count: Mutex::new(0),
            blocked_interfaces: Mutex::new(Vec::new()),
            allowed_executables: Mutex::new(Vec::new()),
            rule_handles: Mutex::new(HashMap::new()),
            should_fail: AtomicBool::new(false),
            enable_calls: AtomicU32::new(0),
            disable_calls: AtomicU32::new(0),
            emergency_flush_calls: AtomicU32::new(0),
        }
    }
}

#[async_trait]
impl FirewallManager for MockFirewallManager {
    async fn apply_lockdown(
        &self,
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
    ) -> Result<u32, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Insufficient privilege".to_string());
        }
        self.enable_calls.fetch_add(1, Ordering::SeqCst);

        let mut deduped = Vec::new();
        for app in allowed_executables {
            if !deduped.contains(app) {
                deduped.push(app.clone());
            }
        }

        let mut handles = self.rule_handles.lock().unwrap();
        handles.clear();
        for (i, app) in deduped.iter().enumerate() {
            handles.insert(app.clone(), 10 + i as u32);
        }

        let mut blocked = Vec::new();
        if let Some(pref) = preferred_adapter {
            if pref == "Wi-Fi" {
                blocked.push("Ethernet".to_string());
                blocked.push("USB tethering".to_string());
            } else if pref == "Ethernet" {
                blocked.push("Wi-Fi".to_string());
                blocked.push("USB tethering".to_string());
            } else {
                blocked.push("Wi-Fi".to_string());
                blocked.push("Ethernet".to_string());
            }
        }

        let count = 6 + (if preferred_adapter.is_some() { 1 } else { 0 }) + deduped.len() as u32;
        *self.rules_count.lock().unwrap() = count;
        *self.blocked_interfaces.lock().unwrap() = blocked;
        *self.allowed_executables.lock().unwrap() = deduped;
        self.is_active.store(true, Ordering::SeqCst);

        Ok(count)
    }

    async fn flush_lockdown(&self) -> Result<u32, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Failed to purge rules".to_string());
        }
        self.disable_calls.fetch_add(1, Ordering::SeqCst);
        let count = *self.rules_count.lock().unwrap();
        let flushed = if count > 0 { count } else { 4 };

        *self.rules_count.lock().unwrap() = 0;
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
