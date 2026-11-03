//! Platform Hardware Abstraction Layer (HAL) for Network Discovery & Route Management
//!
//! Exposes the trait-based `NetworkManager` interface, platform implementations for
//! Linux and Windows, and in-memory `MockNetworkManager` for headless/test environments.

use async_trait::async_trait;
use std::sync::{Arc, OnceLock};

use crate::models::AdapterInfo;

pub mod linux;
pub mod mock;
pub mod windows;

pub use mock::{MockFirewallManager, MockNetworkManager};

#[cfg(target_os = "linux")]
pub use linux::{LinuxFirewallManager, LinuxNetworkManager};

#[cfg(target_os = "windows")]
pub use windows::{WindowsFirewallManager, WindowsNetworkManager};

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub use mock::{
    MockFirewallManager as LinuxFirewallManager, MockFirewallManager as WindowsFirewallManager,
};

/// Trait defining the platform network adapter discovery and routing metric interface.
#[async_trait]
pub trait NetworkManager: Send + Sync {
    /// Enumerates all active physical and wireless network interfaces on the host.
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String>;

    /// Updates the default route metric for a specific network adapter.
    async fn set_interface_metric(&self, adapter_name: &str, metric: u32) -> Result<(), String>;

    /// Restores host default route metrics to baseline initial values.
    async fn restore_default_metrics(&self) -> Result<(), String>;
}

use std::sync::RwLock;

/// Singleton container ensuring all callers share baseline metrics and route state.
static GLOBAL_NETWORK_MANAGER: OnceLock<Arc<dyn NetworkManager>> = OnceLock::new();
static NETWORK_MANAGER_OVERRIDE: RwLock<Option<Arc<dyn NetworkManager>>> = RwLock::new(None);

/// Overrides the global NetworkManager with a mock or custom implementation (useful for tests).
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
        Arc::new(linux::LinuxNetworkManager::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(windows::WindowsNetworkManager::new())
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Arc::new(mock::MockNetworkManager::new())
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

/// Overrides the global FirewallManager with a mock or custom implementation (useful for tests).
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
        Arc::new(linux::LinuxFirewallManager::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(windows::WindowsFirewallManager::new())
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Arc::new(mock::MockFirewallManager::new())
    }
}
