//! Milestone 7 Integration Test Suite: Live Linux HAL Probing
//! Target Component: `src-tauri/src/hal/linux.rs` (`LinuxNetworkManager`)
//!
//! Verification Matrix:
//! 1. Live Hardware Adapter Enumeration:
//!    - Queries `/sys/class/net/` and discovers host physical Wi-Fi `wlp2s0`.
//!    - Verifies accurate properties (is_wireless=true, is_up=true, is_active=true, valid gateway and IP).
//!    - Verifies initial baseline metrics and adapter lookup maps are correctly populated.
//!    - Verifies `read_sysfs_adapter("wlp2s0")` directly probes interface.
//! 2. Strict Absence of Retired Mock Adapters and MACs:
//!    - Confirms synthetic mock IDs ("eth0", "usb0"), display names, mock IPs ("192.168.1.150",
//!      "192.168.1.151", "192.168.42.129"), and canned mock MACs ("00:11:22:33:44:55") are absent.
//!    - Confirms baseline metrics map contains zero mock adapter entries.
//! 3. Loopback & Virtual Interface Filtering:
//!    - Confirms `/sys/class/net/lo` is strictly excluded from `enumerate_adapters()`.
//!    - Confirms `read_sysfs_adapter("lo")` returns `None`.
//!    - Confirms virtual bridges, veth pairs, wireguard, and container interfaces are excluded.
//! 4. Invalid Sysfs Path Graceful Degradation:
//!    - Non-existent sysfs path cleanly returns `Ok(vec![])` without panics or mock substitution.
//! 5. Mock Netns / Empty Sysfs Simulation:
//!    - Isolated sysfs directory containing only virtual `lo` returns `Ok(vec![])`.
//! 6. Simulation Mode Metric Assignment & Baseline Restoration Roundtrip:
//!    - Assigns priority metric to active adapter, confirms simulation recording, and restores host baseline.
//! 7. High-Concurrency Live HAL Probing:
//!    - 50 concurrent async tasks querying live HAL without deadlocks or race conditions.

#![cfg(target_os = "linux")]

use nexus_net_lib::hal::is_physical_interface_name;
use nexus_net_lib::hal::linux::LinuxNetworkManager;
use nexus_net_lib::hal::NetworkManager;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use tokio::task::JoinSet;

static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Helper generating unique temporary test directories
struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let count = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("{}_{}_{}", prefix, timestamp, count));
        fs::create_dir_all(&path).expect("Failed to create temp test directory");
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

// ============================================================================
// 1. Live Hardware Adapter Enumeration
// ============================================================================

#[tokio::test]
async fn test_m7_live_adapter_enumeration_discovers_physical_interfaces() {
    let mgr = LinuxNetworkManager::new();
    let adapters = mgr
        .enumerate_adapters()
        .await
        .expect("Live sysfs enumeration must succeed");

    println!("Discovered {} live adapters on host:", adapters.len());
    for ad in &adapters {
        println!(
            "  -> ID: {}, Name: {}, Type: {:?}, IP: {:?}, Gateway: {:?}, Metric: {}",
            ad.id, ad.name, ad.adapter_type, ad.ip_address, ad.gateway, ad.current_metric
        );
    }

    // On Linux hosts with physical interfaces, at least one must be discovered
    if Path::new("/sys/class/net/wlp2s0").exists() {
        assert!(
            !adapters.is_empty(),
            "Expected wlp2s0 to be discovered as a physical interface"
        );
        let wifi = adapters
            .iter()
            .find(|a| a.id == "wlp2s0")
            .expect("Interface wlp2s0 must be discovered");

        assert_eq!(wifi.name, "Wi-Fi");
        assert_eq!(wifi.adapter_type, Some("Wi-Fi".to_string()));
        assert!(wifi.is_wireless, "wlp2s0 must have is_wireless=true");
        assert!(wifi.is_up, "wlp2s0 must have is_up=true");
        assert_eq!(wifi.is_active, Some(true));
        assert!(
            wifi.ip_address.is_some(),
            "wlp2s0 must have a primary IP address"
        );
        let ip = wifi.ip_address.as_ref().unwrap();
        let parsed_ip: std::net::Ipv4Addr = ip.parse().expect("wlp2s0 IP must be valid IPv4");
        assert!(!parsed_ip.is_loopback(), "wlp2s0 IP must not be loopback");
        assert!(
            wifi.gateway.is_some(),
            "wlp2s0 gateway must be present"
        );
        let gw = wifi.gateway.as_ref().unwrap();
        let parsed_gw: std::net::Ipv4Addr = gw.parse().expect("wlp2s0 gateway must be valid IPv4");
        assert_eq!(
            parsed_ip.octets()[0..2],
            parsed_gw.octets()[0..2],
            "wlp2s0 IP and gateway must be on the same subnet"
        );
        assert_eq!(
            wifi.current_metric, 600,
            "wlp2s0 metric must match kernel default route metric 600"
        );
        assert_eq!(
            wifi.is_default,
            Some(true),
            "wlp2s0 primary default route must have is_default=true"
        );

        // Also verify read_sysfs_adapter directly on wlp2s0
        let direct = mgr.read_sysfs_adapter("wlp2s0");
        assert!(direct.is_some(), "read_sysfs_adapter on wlp2s0 must return Some");
        let direct_wifi = direct.unwrap();
        assert_eq!(direct_wifi.id, "wlp2s0");
        assert_eq!(direct_wifi.name, "Wi-Fi");
        assert_eq!(direct_wifi.adapter_type, Some("Wi-Fi".to_string()));
        assert!(direct_wifi.is_wireless);
        assert_eq!(direct_wifi.gateway.as_deref(), Some(gw.as_str()));

        // Verify internal baseline metric recording
        let baseline = mgr.baseline_metrics.lock().unwrap();
        assert_eq!(
            baseline.get("Wi-Fi"),
            Some(&600),
            "Baseline metrics must record Wi-Fi metric 600"
        );
        assert_eq!(
            baseline.get("wlp2s0"),
            Some(&600),
            "Baseline metrics must record wlp2s0 metric 600"
        );

        // Verify interface and gateway mappings
        let ifnames = mgr.adapter_ifnames.lock().unwrap();
        assert_eq!(ifnames.get("Wi-Fi"), Some(&"wlp2s0".to_string()));

        let gateways = mgr.adapter_gateways.lock().unwrap();
        assert_eq!(gateways.get("Wi-Fi"), Some(gw));
    }
}

// ============================================================================
// 2. Strict Absence of Retired Mock Adapters and MACs
// ============================================================================

#[tokio::test]
async fn test_m7_strict_absence_of_synthetic_mock_adapters_and_macs() {
    let mgr = LinuxNetworkManager::new();
    let adapters = mgr
        .enumerate_adapters()
        .await
        .expect("Enumeration must succeed");

    // 1. Mock IDs must be absent unless physically present on host
    if !Path::new("/sys/class/net/eth0").exists() {
        assert!(
            !adapters.iter().any(|a| a.id == "eth0"),
            "Synthetic mock adapter 'eth0' must NOT be returned when absent from sysfs"
        );
    }
    if !Path::new("/sys/class/net/usb0").exists() {
        assert!(
            !adapters.iter().any(|a| a.id == "usb0" || a.name == "USB tethering"),
            "Synthetic mock adapter 'usb0' / 'USB tethering' must NOT be returned"
        );
    }

    // 2. Mock display names must be absent
    let mock_display_names = [
        "Intel(R) Ethernet Controller I225-V",
        "Intel(R) Wi-Fi 6E AX211 160MHz",
        "Remote NDIS Compatible Device",
    ];
    for ad in &adapters {
        for mock_dn in &mock_display_names {
            assert_ne!(
                ad.display_name.as_str(),
                *mock_dn,
                "Adapter '{}' contains forbidden synthetic mock display name '{}'",
                ad.id,
                mock_dn
            );
        }
    }

    // 3. Mock IPs must be absent
    let mock_ips = ["192.168.1.150", "192.168.1.151", "192.168.42.129"];
    for ad in &adapters {
        for mock_ip in &mock_ips {
            assert!(
                !ad.ip_addresses.contains(&mock_ip.to_string()),
                "Adapter '{}' contains synthetic mock IP '{}'",
                ad.id,
                mock_ip
            );
            assert_ne!(
                ad.ip_address.as_deref(),
                Some(*mock_ip),
                "Adapter '{}' primary IP matches synthetic mock IP '{}'",
                ad.id,
                mock_ip
            );
        }
    }

    // 4. Mock MAC addresses must be absent
    if let Ok(content) = fs::read_to_string("/sys/class/net/wlp2s0/address") {
        let live_mac = content.trim();
        assert_ne!(
            live_mac, "00:11:22:33:44:55",
            "Hardware MAC matches canned synthetic test MAC"
        );
        assert_ne!(
            live_mac, "00:00:00:00:00:00",
            "Physical Wi-Fi MAC must not be all-zeros"
        );
    }

    // 5. Baseline map must NOT contain mock entries
    let baseline = mgr.baseline_metrics.lock().unwrap();
    if !Path::new("/sys/class/net/eth0").exists() {
        assert!(!baseline.contains_key("eth0"));
    }
    if !Path::new("/sys/class/net/usb0").exists() {
        assert!(!baseline.contains_key("usb0"));
        assert!(!baseline.contains_key("USB tethering"));
    }
}

// ============================================================================
// 3. Loopback & Virtual Device Filtering
// ============================================================================

#[tokio::test]
async fn test_m7_loopback_and_virtual_device_filtering() {
    assert!(
        Path::new("/sys/class/net/lo").exists(),
        "Host Linux must have /sys/class/net/lo"
    );

    let mgr = LinuxNetworkManager::new();
    let adapters = mgr
        .enumerate_adapters()
        .await
        .expect("Enumeration must succeed");

    // Loopback must NEVER appear in discovered adapters
    assert!(
        !adapters.iter().any(|a| a.id == "lo" || a.name == "lo"),
        "Loopback 'lo' must be strictly filtered from discovered physical adapters"
    );

    // Direct read_sysfs_adapter on loopback must return None
    assert_eq!(
        mgr.read_sysfs_adapter("lo"),
        None,
        "read_sysfs_adapter('lo') must return None"
    );

    // Verify filter function on comprehensive virtual device matrix
    let virtual_names = [
        "lo", "docker0", "docker1", "br-1234abcd", "veth0123", "veth789",
        "tun0", "tun1", "tap0", "tailscale0", "wg0_wireguard", "wireguard",
        "vmnet1", "vmnet8", "vboxnet0", "p2p-wlan0-0",
    ];
    for vn in virtual_names {
        assert!(
            !is_physical_interface_name(vn),
            "Interface '{}' must be classified as virtual/rejected",
            vn
        );
    }

    let physical_names = ["eth0", "enp63s0", "wlp2s0", "wlan0", "usb0"];
    for pn in physical_names {
        assert!(
            is_physical_interface_name(pn),
            "Interface '{}' must be classified as physical/permitted",
            pn
        );
    }
}

// ============================================================================
// 4. Invalid Sysfs Path Graceful Degradation
// ============================================================================

#[tokio::test]
async fn test_m7_invalid_sysfs_path_returns_empty_vec_never_mock() {
    let nonexistent_sysfs = PathBuf::from("/tmp/nonexistent_sysfs_path_987654321");
    let mgr = LinuxNetworkManager::new_with_sysfs(nonexistent_sysfs);

    let res = mgr.enumerate_adapters().await;
    assert!(
        res.is_ok(),
        "Missing sysfs directory must return Ok(vec![]) without error"
    );
    let adapters = res.unwrap();
    assert!(
        adapters.is_empty(),
        "Missing sysfs directory must return zero adapters, got: {:?}",
        adapters
    );

    let baseline = mgr.baseline_metrics.lock().unwrap();
    assert!(
        baseline.is_empty(),
        "Baseline metrics must remain empty when sysfs is invalid"
    );
}

// ============================================================================
// 5. Mock Netns / Empty Sysfs Simulation
// ============================================================================

#[tokio::test]
async fn test_m7_empty_sysfs_netns_simulation_returns_empty_vec() {
    let temp = TempDirGuard::new("m7_mock_sysfs");

    // Simulate an isolated network namespace with only virtual loopback 'lo'
    let lo_dir = temp.path.join("lo");
    fs::create_dir_all(&lo_dir).unwrap();
    fs::write(lo_dir.join("operstate"), "unknown\n").unwrap();

    let mgr = LinuxNetworkManager::new_with_sysfs(&temp.path);
    let res = mgr.enumerate_adapters().await;
    assert!(res.is_ok());
    let adapters = res.unwrap();

    // Loopback must be rejected and zero physical adapters returned
    assert!(
        adapters.is_empty(),
        "Isolated netns with only loopback must return empty vector, got: {:?}",
        adapters
    );
}

// ============================================================================
// 6. Metric Assignment & Baseline Restoration Lifecycle
// ============================================================================

#[tokio::test]
async fn test_m7_metric_assignment_and_baseline_restoration_lifecycle() {
    let mgr = LinuxNetworkManager::new();
    let adapters = mgr
        .enumerate_adapters()
        .await
        .expect("Enumeration must succeed");

    if let Some(target) = adapters.first() {
        let target_name = &target.name;
        let original_metric = target.current_metric;

        let res = mgr.set_interface_metric(target_name, 5).await;
        if !LinuxNetworkManager::has_net_admin_capability() {
            assert!(res.is_err(), "Unprivileged set_interface_metric must fail closed");
            return;
        }
        assert!(res.is_ok(), "Setting interface metric must succeed");

        {
            let assignments = mgr.metric_assignments.lock().unwrap();
            assert_eq!(
                assignments.get(target_name),
                Some(&5),
                "Assigned metric 5 must be recorded"
            );
        }

        // Step 2: Restore baseline default metrics
        let restore_res = mgr.restore_default_metrics().await;
        assert!(restore_res.is_ok(), "Restoring default metrics must succeed");

        {
            let assignments = mgr.metric_assignments.lock().unwrap();
            assert_eq!(
                assignments.get(target_name),
                Some(&original_metric),
                "Assigned metric must be restored to original baseline metric"
            );
        }
    }
}

// ============================================================================
// 7. High-Concurrency Live HAL Probing
// ============================================================================

#[tokio::test]
async fn test_m7_concurrent_live_hal_enumeration_50_tasks() {
    let mgr = std::sync::Arc::new(LinuxNetworkManager::new());
    let mut set = JoinSet::new();

    let start = Instant::now();
    for task_idx in 0..50 {
        let mgr_clone = mgr.clone();
        set.spawn(async move {
            let res = mgr_clone.enumerate_adapters().await;
            (task_idx, res)
        });
    }

    let mut baseline_count: Option<usize> = None;
    let mut completed = 0;

    while let Some(res) = set.join_next().await {
        let (_idx, call_result) = res.unwrap();
        assert!(call_result.is_ok(), "Concurrent enumeration must succeed");
        let list = call_result.unwrap();

        if let Some(expected) = baseline_count {
            assert_eq!(
                list.len(),
                expected,
                "Concurrent enumeration must yield consistent adapter count"
            );
        } else {
            baseline_count = Some(list.len());
        }
        completed += 1;
    }

    assert_eq!(completed, 50);
    println!(
        "50 concurrent live HAL enumerations completed in {:?}",
        start.elapsed()
    );
}
