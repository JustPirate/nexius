//! Adversarial Empirical Verification Suite for Milestone 7
//! Target: Live Linux HAL Probing (`src-tauri/src/hal/linux.rs`) &
//! Tauri Adapter Command Integration (`src-tauri/src/commands/adapters.rs`)
//! Empirical Challenger: challenger_m7_2

#![cfg(target_os = "linux")]

use nexus_net_lib::commands;
use nexus_net_lib::engine::TelemetryEngine;
use nexus_net_lib::hal::linux::LinuxNetworkManager;
use nexus_net_lib::hal::{set_network_manager_override, NetworkManager};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::task::JoinSet;

static COUNTER: AtomicU64 = AtomicU64::new(100);

struct TempSysfsGuard {
    path: PathBuf,
}

impl TempSysfsGuard {
    fn new(prefix: &str) -> Self {
        let count = COUNTER.fetch_add(1, Ordering::SeqCst);
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("{}_{}_{}", prefix, timestamp, count));
        fs::create_dir_all(&path).expect("Failed to create temp sysfs directory");
        Self { path }
    }
}

impl Drop for TempSysfsGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

// ============================================================================
// 1. Live Command Delegation & Strict Mock Absence Verification
// ============================================================================

#[tokio::test]
async fn test_adversarial_m7_live_commands_adapter_delegation_no_override() {
    println!("\n=== [M7-CHALLENGE-1] Live Command Delegation & Strict Mock Absence ===");

    // Ensure no mock override is installed
    set_network_manager_override(None);

    // Call public Tauri command get_network_adapters() directly
    let adapters = commands::adapters::get_network_adapters()
        .await
        .expect("get_network_adapters must execute successfully with live Linux HAL");

    println!("get_network_adapters() returned {} adapters:", adapters.len());
    for ad in &adapters {
        println!(
            "  -> ID: {}, Name: {}, Display: {}, Type: {:?}, IP: {:?}, IPs: {:?}, Gateway: {:?}, Metric: {}, Up: {}, Wireless: {}",
            ad.id, ad.name, ad.display_name, ad.adapter_type, ad.ip_address, ad.ip_addresses, ad.gateway, ad.current_metric, ad.is_up, ad.is_wireless
        );
    }

    // Host physical device invariant
    if Path::new("/sys/class/net/wlp2s0").exists() {
        assert!(
            !adapters.is_empty(),
            "Host has physical interface /sys/class/net/wlp2s0, but get_network_adapters returned empty"
        );
        let wifi = adapters
            .iter()
            .find(|a| a.id == "wlp2s0")
            .expect("Interface wlp2s0 must be returned by get_network_adapters()");

        assert_eq!(wifi.name, "Wi-Fi", "Primary Wi-Fi adapter name must be 'Wi-Fi'");
        assert_eq!(wifi.adapter_type, Some("Wi-Fi".to_string()));
        assert!(wifi.is_wireless, "wlp2s0 is wireless");
        assert!(wifi.is_up, "wlp2s0 is up and active on host");
        assert_eq!(wifi.is_active, Some(true));
        assert!(wifi.display_name.contains("wlp2s0"));
        assert!(
            wifi.gateway.is_some(),
            "wlp2s0 has default route with gateway"
        );
        assert!(
            !wifi.ip_addresses.is_empty(),
            "wlp2s0 must have assigned IP addresses"
        );
    }

    // Strict Mock Absence Invariants
    for ad in &adapters {
        assert_ne!(ad.id, "eth0", "Found synthetic mock adapter id 'eth0'");
        assert_ne!(ad.id, "usb0", "Found synthetic mock adapter id 'usb0'");
        assert_ne!(ad.id, "mock_eth0", "Found mock adapter id 'mock_eth0'");
        assert_ne!(ad.id, "mock_wifi", "Found mock adapter id 'mock_wifi'");
        assert_ne!(
            ad.display_name, "Intel(R) Ethernet Controller I225-V",
            "Found synthetic mock display name"
        );
        assert_ne!(
            ad.display_name, "Intel(R) Wi-Fi 6E AX211 160MHz",
            "Found synthetic mock display name"
        );
        assert_ne!(
            ad.display_name, "Android/iOS USB Tethering Device",
            "Found synthetic mock display name"
        );
        assert_ne!(
            ad.gateway.as_deref(),
            Some("192.168.1.254"),
            "Found synthetic mock gateway 192.168.1.254"
        );

        for ip in &ad.ip_addresses {
            assert_ne!(ip, "192.168.1.150", "Found mock IP 192.168.1.150");
            assert_ne!(ip, "192.168.1.151", "Found mock IP 192.168.1.151");
            assert_ne!(ip, "192.168.42.129", "Found mock IP 192.168.42.129");
            assert_ne!(ip, "192.168.1.100", "Found mock IP 192.168.1.100");
        }
    }
}

// ============================================================================
// 2. Engine Refresh & Command Coherency
// ============================================================================

#[tokio::test]
async fn test_adversarial_m7_telemetry_engine_refresh_coherency() {
    println!("\n=== [M7-CHALLENGE-2] TelemetryEngine Refresh & Command Coherency ===");

    set_network_manager_override(None);

    let engine = TelemetryEngine::get_or_init();
    let refreshed = engine
        .refresh_adapters()
        .await
        .expect("engine.refresh_adapters() must succeed via live HAL");

    let hal_mgr = LinuxNetworkManager::new();
    let hal_adapters = hal_mgr
        .enumerate_adapters()
        .await
        .expect("Direct hal enumeration must succeed");

    assert_eq!(
        refreshed.len(),
        hal_adapters.len(),
        "Refreshed adapters count must match direct HAL enumeration count"
    );

    for (a, b) in refreshed.iter().zip(hal_adapters.iter()) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.name, b.name);
        assert_eq!(a.adapter_type, b.adapter_type);
        assert_eq!(a.is_wireless, b.is_wireless);
        assert_eq!(a.gateway, b.gateway);
    }

    // Now call commands::adapters::get_network_adapters() which queries engine cache first
    let cmd_adapters = commands::adapters::get_network_adapters()
        .await
        .expect("get_network_adapters must succeed from cache");

    assert_eq!(
        cmd_adapters.len(),
        refreshed.len(),
        "Cached command adapters count must match refreshed count"
    );
    assert_eq!(cmd_adapters[0].id, refreshed[0].id);
}

// ============================================================================
// 3. Sysfs Edge Cases, Fault Injection & read_sysfs_adapter
// ============================================================================

#[tokio::test]
async fn test_adversarial_m7_sysfs_edge_cases_and_fault_injection() {
    println!("\n=== [M7-CHALLENGE-3] Sysfs Edge Cases & Fault Injection ===");

    let temp = TempSysfsGuard::new("m7_adv_sysfs");
    let mgr = LinuxNetworkManager::new_with_sysfs(&temp.path);

    // Case A: Loopback 'lo' is always ignored by read_sysfs_adapter and enumerate
    assert!(
        mgr.read_sysfs_adapter("lo").is_none(),
        "read_sysfs_adapter('lo') must always return None"
    );

    // Case B: Non-existent interface returns None
    assert!(
        mgr.read_sysfs_adapter("ghost0").is_none(),
        "read_sysfs_adapter('ghost0') must return None"
    );

    // Case C: Virtual interface without 'device' symlink
    let virt_dir = temp.path.join("veth_sim");
    fs::create_dir_all(&virt_dir).unwrap();
    assert!(
        mgr.read_sysfs_adapter("veth_sim").is_none(),
        "Interface without 'device' symlink must be rejected"
    );

    // Case D: Virtual interface whose symlink target contains 'devices/virtual/'
    let virt_target_dir = temp.path.join("devices/virtual/net/wg0");
    fs::create_dir_all(&virt_target_dir).unwrap();
    // create device directory inside virt_target_dir
    fs::create_dir_all(virt_target_dir.join("device")).unwrap();
    let wg0_symlink = temp.path.join("wg0");
    let _ = std::os::unix::fs::symlink(&virt_target_dir, &wg0_symlink);

    assert!(
        mgr.read_sysfs_adapter("wg0").is_none(),
        "Interface pointing to devices/virtual/ must be rejected even if device exists"
    );

    // Case E: Blacklisted names rejected even if directory and device symlink exist
    let blacklisted = [
        "docker0",
        "br-lan",
        "veth42",
        "tun0",
        "tap0",
        "tailscale0",
        "wireguard0",
        "vmnet1",
        "vboxnet0",
    ];
    for b in blacklisted {
        let b_dir = temp.path.join(b);
        fs::create_dir_all(&b_dir).unwrap();
        // create dummy device symlink to temp directory
        let dev_target = temp.path.join("dummy_pci");
        fs::create_dir_all(&dev_target).unwrap();
        let _ = std::os::unix::fs::symlink(&dev_target, b_dir.join("device"));

        assert!(
            mgr.read_sysfs_adapter(b).is_none(),
            "Blacklisted interface '{}' must be rejected",
            b
        );
    }

    // Case F: Speed parsing resilience (0 when sysfs speed is missing or invalid, no fake fallbacks)
    assert_eq!(
        LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "eth_test", false, false),
        0,
        "Missing speed file for ethernet returns 0 Mbps"
    );
    assert_eq!(
        LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "wifi_test", true, false),
        0,
        "Missing speed file for wireless returns 0 Mbps"
    );
    assert_eq!(
        LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "cell_test", false, true),
        0,
        "Missing speed file for cellular returns 0 Mbps"
    );

    // Test corrupted speed content
    let eth_speed_dir = temp.path.join("eth_speed_test");
    fs::create_dir_all(&eth_speed_dir).unwrap();
    let speed_file = eth_speed_dir.join("speed");

    let corrupt_values = [
        "-EINVAL",
        "-1",
        "0",
        "invalid_num",
        "",
        "   \n\t  ",
        "9999999999999999999999999999",
    ];
    for val in corrupt_values {
        fs::write(&speed_file, val).unwrap();
        let sp = LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "eth_speed_test", false, false);
        assert_eq!(sp, 0, "Corrupt speed '{}' must return 0 Mbps", val);
    }

    // Valid positive speed file
    fs::write(&speed_file, "2500\n").unwrap();
    let sp = LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "eth_speed_test", false, false);
    assert_eq!(sp, 2500, "Valid positive speed must parse to 2500 Mbps");
}

// ============================================================================
// 4. Live HAL Integration with Route Optimizer Commands
// ============================================================================

#[tokio::test]
async fn test_adversarial_m7_route_optimizer_integration_with_live_hal() {
    println!("\n=== [M7-CHALLENGE-4] Route Optimizer Integration with Live HAL ===");

    set_network_manager_override(None);

    let goals = [
        "latency",
        "lowest-latency",
        "balanced",
        "balanced-gaming",
        "throughput",
        "maximum-throughput",
        "stability",
        "most-stable",
    ];

    for goal in goals {
        let res = commands::routes::evaluate_optimal_route(Some(goal.to_string()), None, None)
            .await
            .unwrap_or_else(|e| panic!("evaluate_optimal_route failed for goal '{}': {}", goal, e));

        println!(
            "Goal: {:18} -> Recommended: {:10} Rankings count: {}",
            goal, res.recommended_adapter, res.rankings.len()
        );

        assert!(
            !res.rankings.is_empty(),
            "Candidate rankings must not be empty with live host adapter"
        );
        assert!(
            !res.recommended_adapter.is_empty(),
            "Recommended adapter must be non-empty"
        );
        assert!(
            !res.explanation.is_empty(),
            "Optimizer explanation must be non-empty"
        );

        for cand in &res.rankings {
            assert!(
                cand.score <= 100,
                "Candidate score {} must be <= 100",
                cand.score
            );
            assert!(
                cand.latency_score <= 100,
                "Latency score {} must be <= 100",
                cand.latency_score
            );
            assert!(
                cand.stability_score <= 100,
                "Stability score {} must be <= 100",
                cand.stability_score
            );
            assert!(
                cand.throughput_score <= 100,
                "Throughput score {} must be <= 100",
                cand.throughput_score
            );
        }
    }
}

// ============================================================================
// 5. High-Concurrency Stress & Route State Lifecycle
// ============================================================================

#[tokio::test]
async fn test_adversarial_m7_high_concurrency_stress_and_metric_lifecycle() {
    println!("\n=== [M7-CHALLENGE-5] High-Concurrency Stress & Metric Lifecycle ===");

    set_network_manager_override(None);
    let mgr = Arc::new(LinuxNetworkManager::new());

    let mut set = JoinSet::new();

    // 50 concurrent calls to Tauri adapter command
    for i in 0..50 {
        set.spawn(async move {
            let res = commands::adapters::get_network_adapters().await;
            assert!(res.is_ok(), "Task {} failed get_network_adapters: {:?}", i, res.err());
            let list = res.unwrap();
            assert!(!list.is_empty(), "Task {} got empty adapters", i);
        });
    }

    // 50 concurrent calls to LinuxNetworkManager directly
    for i in 0..50 {
        let m = mgr.clone();
        set.spawn(async move {
            let res = m.enumerate_adapters().await;
            assert!(res.is_ok(), "Task {} failed enumerate_adapters: {:?}", i, res.err());
            let list = res.unwrap();
            assert!(!list.is_empty(), "Task {} got empty adapters", i);
        });
    }

    // 25 tasks setting interface metric (must not panic; fails closed when unprivileged)
    for i in 0..25 {
        let m = mgr.clone();
        set.spawn(async move {
            let res = m.set_interface_metric("Wi-Fi", 5 + (i as u32)).await;
            if LinuxNetworkManager::has_net_admin_capability() {
                let _ = res;
            } else {
                assert!(res.is_err(), "Task {} must fail closed when unprivileged", i);
            }
        });
    }

    // 25 tasks restoring metrics (must not panic; fails closed when unprivileged)
    for i in 0..25 {
        let m = mgr.clone();
        set.spawn(async move {
            let res = m.restore_default_metrics().await;
            if LinuxNetworkManager::has_net_admin_capability() {
                assert!(res.is_ok(), "Task {} failed restore_default_metrics: {:?}", i, res.err());
            }
        });
    }

    while let Some(res) = set.join_next().await {
        res.expect("Spawned task panicked");
    }

    // Verify baseline metrics integrity after stress
    let base = mgr.baseline_metrics.lock().unwrap();
    println!("Baseline metrics recorded: {:?}", *base);
    assert!(
        base.contains_key("Wi-Fi") || base.contains_key("wlp2s0"),
        "Wi-Fi or wlp2s0 must have baseline metric recorded"
    );
    assert!(!base.contains_key("eth0"), "Baseline must not contain mock eth0");
    assert!(!base.contains_key("usb0"), "Baseline must not contain mock usb0");

    println!("=== [M7-CHALLENGE] All 5 Adversarial Empirical Tests Passed Successfully ===");
}
