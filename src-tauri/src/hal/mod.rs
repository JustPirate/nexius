//! Platform Hardware Abstraction Layer (HAL)
//!
//! Exposes trait-based OS abstractions for network discovery & route management
//! (`NetworkManager`), transient firewall lockdown (`FirewallManager`), process
//! observation (`ProcessWatcher`), and adapter property tuning (`AdapterTuner`).

use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use crate::models::{AdapterInfo, AdapterProperty, DualStackInterfaceMetrics, RunningProcess};

pub mod linux;
pub mod windows;

pub use linux::{LinuxFirewallManager, LinuxNetworkManager};
#[cfg(target_os = "linux")]
pub use linux::{LinuxAdapterTuner, LinuxProcessWatcher};
pub use linux::{
    apply_netlink_metric_v6, hex_to_ipv6, parse_default_ipv6_routes, parse_ipv6_route_line,
    ParsedIpv6Route,
};

pub use windows::{WindowsFirewallManager, WindowsNetworkManager};
#[cfg(target_os = "windows")]
pub use windows::{WindowsAdapterTuner, WindowsProcessWatcher};

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
compile_error!("Unsupported target OS: Nexus Net HAL requires Linux or Windows.");

/// Thread-safe manager coordinating dual-stack (IPv4 + IPv6) interface route metrics.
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
        let entry = map
            .get_mut(adapter)
            .ok_or_else(|| format!("Unknown adapter: {}", adapter))?;
        entry.ipv4_metric = metric;
        entry.ipv6_metric = metric;
        Ok(())
    }

    pub fn get_metrics(&self, adapter: &str) -> Option<DualStackInterfaceMetrics> {
        let map = self.interfaces.lock().unwrap();
        map.get(adapter).cloned()
    }
}

/// Trait defining the platform network adapter discovery and routing metric interface.
#[async_trait]
pub trait NetworkManager: Send + Sync {
    /// Enumerates all active physical and wireless network interfaces on the host.
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String>;

    /// Updates the default route metric for a specific network adapter.
    async fn set_interface_metric(&self, adapter_name: &str, metric: u32) -> Result<(), String>;

    /// Restores host default route metrics to baseline initial values.
    async fn restore_default_metrics(&self) -> Result<(), String>;

    /// Tunes driver parameters and hardware link properties (power-save, offloading, moderation).
    async fn tune_adapter_hardware(
        &self,
        adapter_name: &str,
        config: &crate::models::AdapterTuningConfig,
    ) -> Result<crate::models::AdapterTuningResult, String> {
        let _ = (adapter_name, config);
        Ok(crate::models::AdapterTuningResult {
            success: true,
            adapter_name: adapter_name.to_string(),
            message: format!("Default hardware configuration applied for {}", adapter_name),
            applied_settings: Vec::new(),
        })
    }
}

/// Singleton container ensuring all callers share baseline metrics and route state.
static GLOBAL_NETWORK_MANAGER: OnceLock<Arc<dyn NetworkManager>> = OnceLock::new();
static NETWORK_MANAGER_OVERRIDE: RwLock<Option<Arc<dyn NetworkManager>>> = RwLock::new(None);

/// Overrides the global NetworkManager with a custom implementation.
pub fn set_network_manager_override(mgr: Option<Arc<dyn NetworkManager>>) {
    if let Ok(mut guard) = NETWORK_MANAGER_OVERRIDE.write() {
        *guard = mgr;
    }
}

/// Returns reference to the global shared NetworkManager instance (or override if set).
pub fn get_network_manager() -> Arc<dyn NetworkManager> {
    if let Ok(guard) = NETWORK_MANAGER_OVERRIDE.read() {
        if let Some(ref mgr) = *guard {
            return mgr.clone();
        }
    }
    GLOBAL_NETWORK_MANAGER
        .get_or_init(create_network_manager)
        .clone()
}

/// Evaluates interface name against virtual device naming conventions.
///
/// Rejects loopback (`lo`), container bridges (`docker*`, `br-*`, `veth*`),
/// VPNs/tunnels (`tun*`, `tap*`, `wireguard`, `tailscale`), and virtualization (`vmware`, `hyper-v`, `virtual`, `p2p-*`).
pub fn is_physical_interface_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower == "lo"
        || lower.starts_with("docker")
        || lower.starts_with("br-")
        || lower.starts_with("veth")
        || lower.starts_with("tun")
        || lower.starts_with("tap")
        || lower.starts_with("p2p-")
        || lower.starts_with("vmnet")
        || lower.starts_with("vboxnet")
        || lower.contains("wireguard")
        || lower.contains("tailscale")
        || lower.contains("vmware")
        || lower.contains("hyper-v")
        || lower.contains("virtual")
    {
        return false;
    }
    true
}

/// Factory function instantiating the appropriate platform `NetworkManager`.
pub fn create_network_manager() -> Arc<dyn NetworkManager> {
    #[cfg(target_os = "linux")]
    {
        Arc::new(LinuxNetworkManager::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(WindowsNetworkManager::new())
    }
}

/// Trait defining the platform firewall management interface for Gaming Lockdown.
#[async_trait]
pub trait FirewallManager: Send + Sync {
    /// Applies transient firewall lockdown rules restricting traffic to preferred adapter and allowed executables.
    /// Returns the number of firewall rules installed.
    async fn apply_lockdown(
        &self,
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
    ) -> Result<u32, String>;

    /// Flushes and removes all transient firewall lockdown rules atomically.
    /// Returns the number of firewall rules removed.
    async fn flush_lockdown(&self) -> Result<u32, String>;

    /// Checks if the firewall lockdown is currently active.
    async fn is_lockdown_active(&self) -> bool;

    /// Returns list of currently blocked interface names.
    async fn get_blocked_interfaces(&self) -> Vec<String>;

    /// Enables lockdown for specified executables (defaults preferred adapter to None).
    async fn enable_lockdown(&self, allowed_executables: &[String]) -> Result<(), String> {
        self.apply_lockdown(None, allowed_executables)
            .await
            .map(|_| ())
    }

    /// Disables lockdown and clears rules. Returns the count of rules flushed.
    async fn disable_lockdown(&self) -> Result<u32, String> {
        self.flush_lockdown().await
    }

    /// Emergency flush tripping safety release. Returns the count of rules flushed.
    async fn emergency_flush(&self) -> Result<u32, String> {
        self.flush_lockdown().await
    }
}

/// Singleton container ensuring all callers share firewall manager state.
static GLOBAL_FIREWALL_MANAGER: OnceLock<Arc<dyn FirewallManager>> = OnceLock::new();
static FIREWALL_MANAGER_OVERRIDE: RwLock<Option<Arc<dyn FirewallManager>>> = RwLock::new(None);

/// Overrides the global FirewallManager with a custom implementation.
pub fn set_firewall_manager_override(mgr: Option<Arc<dyn FirewallManager>>) {
    if let Ok(mut guard) = FIREWALL_MANAGER_OVERRIDE.write() {
        *guard = mgr;
    }
}

/// Returns reference to the global shared FirewallManager instance (or override if set).
pub fn get_firewall_manager() -> Arc<dyn FirewallManager> {
    if let Ok(guard) = FIREWALL_MANAGER_OVERRIDE.read() {
        if let Some(ref mgr) = *guard {
            return mgr.clone();
        }
    }
    GLOBAL_FIREWALL_MANAGER
        .get_or_init(create_firewall_manager)
        .clone()
}

/// Factory function instantiating the appropriate platform `FirewallManager`.
pub fn create_firewall_manager() -> Arc<dyn FirewallManager> {
    #[cfg(target_os = "linux")]
    {
        Arc::new(LinuxFirewallManager::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(WindowsFirewallManager::new())
    }
}

/// Trait defining running process enumeration and game executable matching.
#[async_trait]
pub trait ProcessWatcher: Send + Sync {
    /// Enumerates running OS processes.
    async fn list_running_processes(&self) -> Result<Vec<RunningProcess>, String>;

    /// Scans running processes matching any of the specified known executable names.
    async fn scan_running_games(
        &self,
        known_executables: &[String],
    ) -> Result<Vec<RunningProcess>, String>;
}

static GLOBAL_PROCESS_WATCHER: OnceLock<Arc<dyn ProcessWatcher>> = OnceLock::new();

pub fn create_process_watcher() -> Arc<dyn ProcessWatcher> {
    #[cfg(target_os = "linux")]
    {
        Arc::new(linux::LinuxProcessWatcher::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(windows::WindowsProcessWatcher::new())
    }
}

pub fn get_process_watcher() -> Arc<dyn ProcessWatcher> {
    GLOBAL_PROCESS_WATCHER
        .get_or_init(create_process_watcher)
        .clone()
}

/// Trait defining OS adapter advanced property querying and tuning.
#[async_trait]
pub trait AdapterTuner: Send + Sync {
    /// Lists supported OS properties and current values for the given adapter ID or friendly name.
    async fn get_advanced_properties(
        &self,
        adapter_id: &str,
    ) -> Result<Vec<AdapterProperty>, String>;

    /// Updates a writable property on the given adapter.
    async fn set_property(&self, adapter_id: &str, key: &str, value: &str) -> Result<(), String>;

    /// Resets writable properties on the given adapter to OS defaults.
    async fn reset_properties(&self, adapter_id: &str) -> Result<(), String>;
}

static GLOBAL_ADAPTER_TUNER: OnceLock<Arc<dyn AdapterTuner>> = OnceLock::new();

pub fn create_adapter_tuner() -> Arc<dyn AdapterTuner> {
    #[cfg(target_os = "linux")]
    {
        Arc::new(linux::LinuxAdapterTuner::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(windows::WindowsAdapterTuner::new())
    }
}

pub fn get_adapter_tuner() -> Arc<dyn AdapterTuner> {
    GLOBAL_ADAPTER_TUNER
        .get_or_init(create_adapter_tuner)
        .clone()
}
