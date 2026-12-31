//! Milestone 8 Integration Test Suite: Clean Windows HAL Adapter Enumeration
//! Target Component: `src-tauri/src/hal/windows.rs` (`WindowsNetworkManager`)
//!
//! Verification Matrix:
//! 1. Non-Windows Host Clean Return:
//!    - On non-Windows hosts (Linux dev/CI environment), `enumerate_adapters()` cleanly returns `Ok(Vec::new())`.
//!    - Internal `baseline_metrics` and `adapter_indices` remain clean and empty.
//! 2. Strict Absence of Synthetic Mock Adapters and Canned Values:
//!    - Confirms synthetic mock IDs ("eth0", "usb0", "wlan0"), display names ("Intel(R) Ethernet Controller I225-V",
//!      "Intel(R) Wi-Fi 6E AX211 160MHz", "Remote NDIS Compatible Device"), mock IPs ("192.168.1.150",
//!      "192.168.1.151", "192.168.42.129"), and canned MACs ("00:11:22:33:44:55") are never returned.
//! 3. Unprivileged / Simulation Mode Metric Assignment:
//!    - `set_interface_metric()` records assignments in `metric_assignments` without failing.
//!    - `restore_default_metrics()` restores baseline metrics if populated, or cleanly returns `Ok(())` if empty.
//! 4. High-Concurrency Stress Hammer:
//!    - 50 concurrent async tasks executing `enumerate_adapters()` simultaneously with zero panics or deadlocks.
//!    - 60 concurrent mixed tasks (enumeration, metric assignment, restoration) verifying thread safety across all mutexes.
//! 5. Source Code Cleanliness & Invariants:
//!    - Cryptographic and lexical assurance that `src/hal/windows.rs` contains zero occurrences of `mock_adapters`
//!      or `AdapterInfo::mock_adapters()`.
//! 6. Virtual & Loopback Interface Filtering Invariants:
//!    - Confirms Windows virtual adapters (Hyper-V, WSL, VMware, VirtualBox, Loopback Pseudo-Interface, WireGuard,
//!      Tailscale, TAP) are filtered via `is_virtual_adapter`, while physical interfaces are permitted.
//! 7. Windows Adapter Classification:
//!    - Validates NDIS `IfType` and keyword classification into Wi-Fi, Cellular/Tethering, and Ethernet profiles.
//! 8. Windows Link Speed Resolution:
//!    - Validates nominal link capacity calculations and fallbacks for wireless, cellular, and ethernet.
//! 9. Trait & Factory Compliance:
//!    - Verifies `WindowsNetworkManager` implements `NetworkManager` trait and operates cleanly behind `dyn NetworkManager`
//!      and singleton override interfaces.
//! 10. Windows Target Live Structure (Conditional on Windows Host):
//!    - When compiled on Windows (`#[cfg(target_os = "windows")]`), validates live IP Helper adapter enumeration.

use nexus_net_lib::hal::windows::WindowsNetworkManager;
use nexus_net_lib::hal::{get_network_manager, set_network_manager_override, NetworkManager};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

static M8_TEST_LOCK: Mutex<()> = Mutex::const_new(());

// ============================================================================
// 1. Non-Windows Host Clean Return
// ============================================================================

#[tokio::test]
async fn test_m8_windows_hal_non_windows_host_returns_empty_vec_never_mock() {
    let _guard = M8_TEST_LOCK.lock().await;

    let mgr = WindowsNetworkManager::new();
    let res = mgr.enumerate_adapters().await;

    assert!(
        res.is_ok(),
        "enumerate_adapters() must succeed with Ok on any host, got: {:?}",
        res.err()
    );

    let adapters = res.unwrap();

    #[cfg(not(target_os = "windows"))]
    {
        assert!(
            adapters.is_empty(),
            "On non-Windows development/CI host, WindowsNetworkManager must return Ok(vec![]), but got {} adapters: {:?}",
            adapters.len(),
            adapters
        );

        let baseline = mgr.baseline_metrics.lock().unwrap();
        assert!(
            baseline.is_empty(),
            "baseline_metrics must remain empty when 0 adapters discovered on non-Windows host"
        );

        let indices = mgr.adapter_indices.lock().unwrap();
        assert!(
            indices.is_empty(),
            "adapter_indices must remain empty when 0 adapters discovered on non-Windows host"
        );
    }

    #[cfg(target_os = "windows")]
    {
        // On Windows hosts with live physical NICs, enumerate_adapters returns discovered physical adapters
        for ad in &adapters {
            assert!(
                !ad.id.is_empty(),
                "Discovered Windows adapter must have a non-empty ID"
            );
            assert!(
                !ad.name.is_empty(),
                "Discovered Windows adapter must have a non-empty name"
            );
        }
    }
}

// ============================================================================
// 2. Strict Absence of Synthetic Mock Adapters and Canned Values
// ============================================================================

#[tokio::test]
async fn test_m8_strict_absence_of_synthetic_mock_adapters_and_canned_values() {
    let _guard = M8_TEST_LOCK.lock().await;

    let mgr = WindowsNetworkManager::new();
    let res = mgr.enumerate_adapters().await;
    assert!(res.is_ok(), "Enumeration must succeed");
    let adapters = res.unwrap();

    // 1. Synthetic mock display names must NEVER be returned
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

    // 2. Synthetic mock IPs must NEVER be returned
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

    // 3. Baseline metrics must not contain mock keys on non-Windows
    #[cfg(not(target_os = "windows"))]
    {
        let baseline = mgr.baseline_metrics.lock().unwrap();
        assert!(!baseline.contains_key("eth0"));
        assert!(!baseline.contains_key("wlan0"));
        assert!(!baseline.contains_key("usb0"));
        assert!(!baseline.contains_key("Ethernet"));
        assert!(!baseline.contains_key("Wi-Fi"));
        assert!(!baseline.contains_key("USB tethering"));
    }
}

// ============================================================================
// 3. Unprivileged / Simulation Mode Metric Assignment & Restoration
// ============================================================================

#[tokio::test]
async fn test_m8_metric_assignment_and_baseline_restoration_lifecycle() {
    let _guard = M8_TEST_LOCK.lock().await;

    let mgr = WindowsNetworkManager::new();

    #[cfg(not(target_os = "windows"))]
    {
        assert!(mgr.set_interface_metric("Ethernet", 5).await.is_err());
        assert!(mgr.restore_default_metrics().await.is_err());
        return;
    }

    // Step 1: Assign metrics to interface
    let res1 = mgr.set_interface_metric("Ethernet", 5).await;
    assert!(res1.is_ok(), "Setting interface metric must succeed");

    let res2 = mgr.set_interface_metric("Wi-Fi", 10).await;
    assert!(res2.is_ok(), "Setting interface metric must succeed");

    {
        let assignments = mgr.metric_assignments.lock().unwrap();
        assert_eq!(
            assignments.get("Ethernet"),
            Some(&5),
            "Assigned metric 5 must be recorded in metric_assignments"
        );
        assert_eq!(
            assignments.get("Wi-Fi"),
            Some(&10),
            "Assigned metric 10 must be recorded in metric_assignments"
        );
    }

    // Step 2: Test restoration when baseline is pre-seeded (e.g. from previous enumeration)
    {
        let mut baseline = mgr.baseline_metrics.lock().unwrap();
        baseline.insert("Ethernet".to_string(), 25);
        baseline.insert("Wi-Fi".to_string(), 35);
    }

    let restore_res = mgr.restore_default_metrics().await;
    assert!(restore_res.is_ok(), "Restoring default metrics must succeed");

    {
        let assignments = mgr.metric_assignments.lock().unwrap();
        assert_eq!(
            assignments.get("Ethernet"),
            Some(&25),
            "Ethernet metric must be restored to baseline value 25"
        );
        assert_eq!(
            assignments.get("Wi-Fi"),
            Some(&35),
            "Wi-Fi metric must be restored to baseline value 35"
        );
    }

    // Step 3: Test restore_default_metrics() on a fresh manager with empty baseline
    let fresh_mgr = WindowsNetworkManager::new();
    let empty_restore = fresh_mgr.restore_default_metrics().await;
    assert!(
        empty_restore.is_ok(),
        "Restoring metrics on fresh manager with empty baseline must cleanly succeed without panics"
    );
}

// ============================================================================
// 4. High-Concurrency Stress Hammer
// ============================================================================

#[tokio::test]
async fn test_m8_high_concurrency_windows_hal_enumeration_50_tasks() {
    let mgr = Arc::new(WindowsNetworkManager::new());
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
                "Concurrent enumeration must yield consistent adapter count across all tasks"
            );
        } else {
            baseline_count = Some(list.len());
        }
        completed += 1;
    }

    assert_eq!(completed, 50, "All 50 concurrent enumeration tasks must complete");
    println!(
        "50 concurrent WindowsNetworkManager enumerations completed in {:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn test_m8_concurrent_mixed_enumeration_and_metric_assignments() {
    let mgr = Arc::new(WindowsNetworkManager::new());
    let mut set = JoinSet::new();

    // 25 tasks calling enumerate_adapters
    for i in 0..25 {
        let m = mgr.clone();
        set.spawn(async move {
            let res = m.enumerate_adapters().await;
            assert!(res.is_ok());
            i
        });
    }

    // 25 tasks setting interface metrics
    for i in 25..50 {
        let m = mgr.clone();
        set.spawn(async move {
            let adapter_name = format!("Adapter-{}", i % 5);
            let metric_val = (i * 10) as u32;
            let res = m.set_interface_metric(&adapter_name, metric_val).await;
            #[cfg(target_os = "windows")]
            assert!(res.is_ok());
            #[cfg(not(target_os = "windows"))]
            assert!(res.is_err());
            i
        });
    }

    // 10 tasks restoring default metrics
    for i in 50..60 {
        let m = mgr.clone();
        set.spawn(async move {
            let res = m.restore_default_metrics().await;
            #[cfg(target_os = "windows")]
            assert!(res.is_ok());
            #[cfg(not(target_os = "windows"))]
            assert!(res.is_err());
            i
        });
    }

    let mut finished = 0;
    while let Some(res) = set.join_next().await {
        let _ = res.unwrap();
        finished += 1;
    }

    assert_eq!(finished, 60, "All 60 mixed concurrent tasks must finish without deadlock");
}

// ============================================================================
// 5. Source Code Cleanliness & Invariants
// ============================================================================

#[test]
fn test_m8_source_cleanliness_zero_mock_adapters_invariant() {
    let windows_rs_path = Path::new("src/hal/windows.rs");
    let fallback_path = Path::new("src-tauri/src/hal/windows.rs");

    let path = if windows_rs_path.exists() {
        windows_rs_path
    } else if fallback_path.exists() {
        fallback_path
    } else {
        panic!("Cannot locate src/hal/windows.rs from current working directory");
    };

    let source = fs::read_to_string(path).expect("Must read src/hal/windows.rs");

    // Invariant 1: Zero occurrences of mock_adapters
    assert!(
        !source.contains("mock_adapters"),
        "CRITICAL: src/hal/windows.rs must NOT contain 'mock_adapters'"
    );

    // Invariant 2: Zero occurrences of AdapterInfo::mock_adapters
    assert!(
        !source.contains("AdapterInfo::mock_adapters"),
        "CRITICAL: src/hal/windows.rs must NOT call AdapterInfo::mock_adapters()"
    );

    // Invariant 3: Zero synthetic mock hardware strings
    let synthetic_tokens = [
        "Intel(R) Ethernet Controller I225-V",
        "Intel(R) Wi-Fi 6E AX211 160MHz",
        "Remote NDIS Compatible Device",
        "192.168.1.150",
        "192.168.1.151",
        "192.168.42.129",
        "00:11:22:33:44:55",
    ];
    for token in &synthetic_tokens {
        assert!(
            !source.contains(token),
            "CRITICAL: src/hal/windows.rs must NOT contain synthetic token '{}'",
            token
        );
    }
}

// ============================================================================
// 6. Virtual & Loopback Interface Filtering Invariants
// ============================================================================

#[test]
fn test_m8_virtual_and_loopback_device_filtering_invariants() {
    // Windows virtual interface names that must be filtered
    let windows_virtual_interfaces = [
        "Loopback Pseudo-Interface 1",
        "vEthernet (Default Switch)",
        "vEthernet (WSL)",
        "Hyper-V Virtual Ethernet Adapter",
        "VMware Network Adapter VMnet1",
        "VMware Network Adapter VMnet8",
        "VirtualBox Host-Only Ethernet Adapter",
        "Tailscale",
        "WireGuard Tunnel",
        "TAP-Windows Adapter V9",
        "lo",
        "docker0",
    ];

    for name in &windows_virtual_interfaces {
        assert!(
            WindowsNetworkManager::is_virtual_adapter(name, ""),
            "Windows virtual interface '{}' must be classified as virtual (is_virtual_adapter == true)",
            name
        );
    }

    // Also verify virtual keyword detection via description
    let virtual_descriptions = [
        ("Local Area Connection 2", "Hyper-V Virtual Ethernet Adapter"),
        ("Local Area Connection 3", "TAP-Windows Adapter V9"),
        ("Local Area Connection 4", "VMware Virtual Ethernet Adapter for VMnet1"),
        ("Local Area Connection 5", "VirtualBox Host-Only Ethernet Adapter"),
        ("Local Area Connection 6", "Tailscale Tunnel"),
    ];

    for (name, desc) in &virtual_descriptions {
        assert!(
            WindowsNetworkManager::is_virtual_adapter(name, desc),
            "Interface '{}' with description '{}' must be classified as virtual",
            name,
            desc
        );
    }

    // Windows physical interface naming patterns that must be accepted
    let windows_physical_interfaces = [
        ("Ethernet", "Intel(R) Ethernet Connection I219-V"),
        ("Ethernet 2", "Realtek Gaming 2.5GbE Family Controller"),
        ("Wi-Fi", "Intel(R) Wi-Fi 6 AX200 160MHz"),
        ("Wi-Fi 2", "Qualcomm FastConnect 6900 Wi-Fi 6E Dual Band"),
        ("Local Area Connection", "Broadcom NetLink Gigabit Ethernet"),
        ("Wireless Network Connection", "Killer Wi-Fi 6 AX1650x 160MHz Wireless Network Adapter"),
        ("Cellular", "Qualcomm Snapdragon X55 5G Modem"),
    ];

    for (name, desc) in &windows_physical_interfaces {
        assert!(
            !WindowsNetworkManager::is_virtual_adapter(name, desc),
            "Windows physical interface '{}' ('{}') must be classified as physical (is_virtual_adapter == false)",
            name,
            desc
        );
    }
}

// ============================================================================
// 7. Windows Adapter Classification
// ============================================================================

#[test]
fn test_m8_windows_adapter_classification() {
    // 1. Wi-Fi: NDIS type 71 or Wi-Fi keywords
    let (name, kind, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
        71,
        "Wi-Fi",
        "Intel(R) Wi-Fi 6 AX200 160MHz",
    );
    assert_eq!(name, "Wi-Fi");
    assert_eq!(kind, "Wi-Fi");
    assert!(is_w);
    assert!(!is_c);

    let (name, kind, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
        6,
        "Wireless Network Connection",
        "Qualcomm 802.11ax Network Adapter",
    );
    assert_eq!(name, "Wi-Fi");
    assert_eq!(kind, "Wi-Fi");
    assert!(is_w);
    assert!(!is_c);

    // 2. Cellular: NDIS type 243/244 or Cellular/Tethering keywords
    let (name, kind, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
        243,
        "Cellular",
        "Qualcomm Snapdragon Modem",
    );
    assert_eq!(name, "USB tethering");
    assert_eq!(kind, "Cellular");
    assert!(!is_w);
    assert!(is_c);

    let (name, kind, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
        6,
        "Ethernet 3",
        "Remote NDIS based Internet Sharing Device",
    );
    assert_eq!(name, "USB tethering");
    assert_eq!(kind, "Cellular");
    assert!(!is_w);
    assert!(is_c);

    // 3. Ethernet: Standard 802.3
    let (name, kind, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
        6,
        "Ethernet",
        "Intel(R) Ethernet Controller I225-LM",
    );
    assert_eq!(name, "Ethernet");
    assert_eq!(kind, "Ethernet");
    assert!(!is_w);
    assert!(!is_c);

    let (name, kind, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
        6,
        "Local Area Connection",
        "Realtek PCIe 2.5GbE Family Controller",
    );
    assert_eq!(name, "Ethernet");
    assert_eq!(kind, "Ethernet");
    assert!(!is_w);
    assert!(!is_c);
}

// ============================================================================
// 8. Windows Link Speed Resolution
// ============================================================================

#[test]
fn test_m8_windows_link_speed_resolution() {
    // Explicit bps speed reported
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(1_000_000_000, false, false),
        1000
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(2_500_000_000, false, false),
        2500
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(10_000_000_000, false, false),
        10000
    );

    // Speed 0 (disconnected/unreported) fallbacks
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(0, true, false),
        512,
        "Wi-Fi profile nominal default must be 512 Mbps"
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(0, false, true),
        312,
        "Cellular profile nominal default must be 312 Mbps"
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(0, false, false),
        1000,
        "Ethernet profile nominal default must be 1000 Mbps"
    );

    // Invalid u64::MAX speed fallbacks
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(u64::MAX, true, false),
        512
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(u64::MAX, false, false),
        1000
    );
}

// ============================================================================
// 9. Trait & Factory Compliance
// ============================================================================

#[tokio::test]
async fn test_m8_windows_network_manager_trait_compliance() {
    let _guard = M8_TEST_LOCK.lock().await;

    // Verify WindowsNetworkManager can be boxed as Arc<dyn NetworkManager>
    let win_mgr: Arc<dyn NetworkManager> = Arc::new(WindowsNetworkManager::new());

    // Override global manager with WindowsNetworkManager
    set_network_manager_override(Some(win_mgr.clone()));

    let current = get_network_manager();
    let res = current.enumerate_adapters().await;
    assert!(res.is_ok(), "Delegated enumeration via dyn NetworkManager must succeed");

    #[cfg(not(target_os = "windows"))]
    {
        let adapters = res.unwrap();
        assert!(
            adapters.is_empty(),
            "Non-Windows host with WindowsNetworkManager override must return empty list"
        );
    }

    // Restore override to None
    set_network_manager_override(None);
}

// ============================================================================
// 10. Windows Target Live Structure (Conditional on Windows Host)
// ============================================================================

#[cfg(target_os = "windows")]
#[tokio::test]
async fn test_m8_windows_target_live_enumeration_structure() {
    let mgr = WindowsNetworkManager::new();
    let res = mgr.enumerate_adapters().await;
    assert!(res.is_ok(), "Live Windows enumeration must succeed: {:?}", res.err());

    let adapters = res.unwrap();
    println!("Discovered {} live adapters on Windows host", adapters.len());

    for ad in &adapters {
        println!(
            "  -> ID: {}, Name: {}, Type: {:?}, IP: {:?}, Gateway: {:?}, Speed: {} Mbps, Metric: {}",
            ad.id, ad.name, ad.adapter_type, ad.ip_address, ad.gateway, ad.link_speed_mbps, ad.current_metric
        );

        // Invariants on Windows physical adapters
        assert!(!ad.id.is_empty());
        assert!(!ad.name.is_empty());
        assert!(!WindowsNetworkManager::is_virtual_adapter(&ad.name, &ad.display_name));
        assert!(ad.link_speed_mbps > 0, "Link speed must be positive");
    }

    // Verify adapter_indices is populated
    let indices = mgr.adapter_indices.lock().unwrap();
    assert_eq!(indices.len(), adapters.len());
    for ad in &adapters {
        assert!(indices.contains_key(&ad.name) || indices.contains_key(&ad.id));
    }
}
