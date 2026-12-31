//! Shared Test Fixtures and Real Engine / HAL Re-exports
//! Integration testing framework for Nexus Net

#![allow(dead_code, unused_imports)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// Re-export real nexus_net_lib models, engines, HAL traits, and commands
pub use nexus_net_lib::commands;
pub use nexus_net_lib::engine::diagnostics;
pub use nexus_net_lib::engine::prober::{
    synthesize_dns_query_48_bytes, ProbeError, UdpProber, DEFAULT_DNS_TARGET, PROBE_TIMEOUT,
    SECONDARY_DNS_TARGET, SO_BINDTOIFINDEX,
};
pub use nexus_net_lib::engine::process_watcher::{
    count_non_allowlisted_processes, resolve_allowlist_entries, ProcessWatcherEngine,
};
pub use nexus_net_lib::engine::route_optimizer::{
    evaluate_candidate_routes, generate_candidate_rationale, generate_explanation, score_composite,
    score_latency, score_stability, score_throughput, AutoRoutingDaemon, RouteOptimizerEngine,
};
pub use nexus_net_lib::engine::stats::{calculate_bandwidth_rates, BandwidthSample, RollingBuffer};
pub use nexus_net_lib::engine::telemetry::{TelemetryEngine, TelemetryTickPayload};
pub use nexus_net_lib::engine::watchdog::{WatchdogEngine, WatchdogStateMachine};
pub use nexus_net_lib::hal::{
    create_adapter_tuner, create_firewall_manager, create_network_manager, create_process_watcher,
    get_adapter_tuner, get_firewall_manager, get_network_manager, get_process_watcher,
    is_physical_interface_name, AdapterTuner, FirewallManager, NetworkManager, ProcessWatcher,
};
pub use nexus_net_lib::models::{
    AdapterInfo, AdapterProperty, AppConfig, DiagnosticReport, DiagnosticStage,
    EmergencyUnlockResult, GameDetectedEvent, LockdownRequest, LockdownResult, OptimizationResult,
    RouteApplyResult, RouteAutoSwitchedEvent, RouteGoal, RouteRanking, RouteScore, RunningProcess,
    SavedProfile, TelemetryMetric, TelemetryTickEvent,
};

#[cfg(target_os = "linux")]
pub use nexus_net_lib::hal::linux::{
    LinuxAdapterTuner, LinuxFirewallManager, LinuxNetworkManager, LinuxProcessWatcher,
};

pub use nexus_net_lib::hal::windows::{
    WindowsAdapterTuner, WindowsFirewallManager, WindowsNetworkManager, WindowsProcessWatcher,
};

/// Constructs an explicit local `AdapterInfo` fixture for deterministic scoring/serde unit tests.
pub fn make_adapter_fixture(
    id: &str,
    name: &str,
    is_wireless: bool,
    is_up: bool,
    link_speed_mbps: u64,
    current_metric: u32,
) -> AdapterInfo {
    AdapterInfo {
        id: id.to_string(),
        name: name.to_string(),
        display_name: format!("{} ({})", name, id),
        ip_addresses: vec!["192.0.2.10".to_string()],
        gateway: Some("192.0.2.1".to_string()),
        is_up,
        is_wireless,
        link_speed_mbps,
        current_metric,
        adapter_type: Some(if is_wireless {
            "Wi-Fi".to_string()
        } else {
            "Ethernet".to_string()
        }),
        ip_address: Some("192.0.2.10".to_string()),
        is_active: Some(is_up),
        is_default: Some(current_metric <= 10),
    }
}

/// Constructs an explicit local `TelemetryMetric` fixture for deterministic scoring/serde unit tests.
pub fn make_metric_fixture(
    latency_ms: f64,
    jitter_ms: f64,
    packet_loss_pct: f64,
    throughput_mbps: Option<f64>,
) -> TelemetryMetric {
    TelemetryMetric {
        latency_ms,
        jitter_ms,
        packet_loss_pct,
        bytes_rx_sec: 1_000_000,
        bytes_tx_sec: 250_000,
        throughput_mbps,
        last_updated: Some(1_735_689_600),
    }
}

static CONFIG_ENV_MUTEX: Mutex<()> = Mutex::new(());

/// Isolated temporary config directory guard for `AppConfig` / `SavedProfile` tests.
pub struct TempConfigDirGuard {
    pub path: PathBuf,
    prev: Option<std::ffi::OsString>,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl TempConfigDirGuard {
    pub fn new(label: &str) -> Self {
        let lock = CONFIG_ENV_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let unique = format!(
            "nexus_net_test_{}_{}_{}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let path = std::env::temp_dir().join(unique);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp config dir");
        let prev = std::env::var_os("NEXUS_NET_CONFIG_DIR");
        std::env::set_var("NEXUS_NET_CONFIG_DIR", &path);
        Self {
            path,
            prev,
            _lock: lock,
        }
    }
}

impl Drop for TempConfigDirGuard {
    fn drop(&mut self) {
        match &self.prev {
            Some(v) => std::env::set_var("NEXUS_NET_CONFIG_DIR", v),
            None => std::env::remove_var("NEXUS_NET_CONFIG_DIR"),
        }
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Checks if `unshare -r -n` and `nft` are supported in this Linux environment.
#[cfg(target_os = "linux")]
pub fn is_unshare_nft_supported() -> bool {
    let unshare_ok = std::process::Command::new("unshare")
        .args(["-r", "-n", "true"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let nft_ok = std::process::Command::new("nft")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    unshare_ok && nft_ok
}

/// Real HAL & Engine Test Harness backed by actual platform HAL instances.
pub struct TestHarness {
    pub net_mgr: Arc<dyn NetworkManager>,
    pub fw_mgr: Arc<dyn FirewallManager>,
    pub proc_watcher: Arc<dyn ProcessWatcher>,
    pub adapter_tuner: Arc<dyn AdapterTuner>,
    pub watchdog: Arc<Mutex<WatchdogStateMachine>>,
    pub buffers: Arc<Mutex<HashMap<String, RollingBuffer>>>,
}

impl Default for TestHarness {
    fn default() -> Self {
        Self::new()
    }
}

impl TestHarness {
    pub fn new() -> Self {
        let mut buffers = HashMap::new();
        buffers.insert("Ethernet".to_string(), RollingBuffer::new(30));
        buffers.insert("Wi-Fi".to_string(), RollingBuffer::new(30));

        Self {
            net_mgr: create_network_manager(),
            fw_mgr: create_firewall_manager(),
            proc_watcher: create_process_watcher(),
            adapter_tuner: create_adapter_tuner(),
            watchdog: Arc::new(Mutex::new(WatchdogStateMachine::new())),
            buffers: Arc::new(Mutex::new(buffers)),
        }
    }

    pub fn feed_probe_sample(&self, adapter: &str, rtt: Option<f64>) {
        let mut map = self.buffers.lock().unwrap();
        let buf = map
            .entry(adapter.to_string())
            .or_insert_with(|| RollingBuffer::new(30));
        buf.push(rtt);
    }

    pub fn get_metrics(&self, adapter: &str) -> Option<TelemetryMetric> {
        let map = self.buffers.lock().unwrap();
        map.get(adapter).map(|buf| TelemetryMetric {
            latency_ms: buf.mean_latency(),
            jitter_ms: buf.jitter_stddev(),
            packet_loss_pct: buf.packet_loss_pct(),
            bytes_rx_sec: 1024,
            bytes_tx_sec: 512,
            throughput_mbps: None,
            last_updated: None,
        })
    }
}
