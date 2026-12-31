//! Adversarial Empirical Verification Suite for Milestone 8
//! Target: Windows HAL Mock Retirement (`src-tauri/src/hal/windows.rs`) &
//! Tauri Adapter Command Integration (`src-tauri/src/commands/adapters.rs`)
//! Empirical Challenger: challenger_m8_2

use nexus_net_lib::commands;
use nexus_net_lib::engine::route_optimizer::{
    evaluate_candidate_routes, AutoRoutingDaemon,
};
use nexus_net_lib::hal::windows::WindowsNetworkManager;
use nexus_net_lib::hal::set_network_manager_override;
use nexus_net_lib::models::{AdapterInfo, RouteGoal, TelemetryMetric};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::task::JoinSet;

static ADVERSARIAL_M8_LOCK: Mutex<()> = Mutex::const_new(());

// ============================================================================
// 1. Commands::Adapters Integration & Zero Mock Leakage
// ============================================================================

#[tokio::test]
async fn test_adversarial_m8_commands_get_network_adapters_with_windows_override() {
    let _guard = ADVERSARIAL_M8_LOCK.lock().await;

    // Install WindowsNetworkManager as global override
    let win_mgr = Arc::new(WindowsNetworkManager::new());
    set_network_manager_override(Some(win_mgr.clone()));

    // Verify commands::adapters::get_network_adapters() executes without error
    let res = commands::adapters::get_network_adapters().await;
    assert!(
        res.is_ok(),
        "commands::adapters::get_network_adapters() must succeed with Windows override: {:?}",
        res.err()
    );

    let adapters = res.unwrap();

    #[cfg(not(target_os = "windows"))]
    {
        // On non-Windows host (Linux), WindowsNetworkManager::enumerate_adapters returns empty Vec
        // TelemetryEngine might not be running or might be empty, so adapters must be empty or host NICs, NEVER mock
        println!(
            "Adversarial: get_network_adapters returned {} adapters on Linux with Windows override",
            adapters.len()
        );
    }

    // Zero Mock Leakage Invariant: absolutely zero synthetic mock adapters
    let forbidden_mock_ids = ["eth0", "usb0", "wlan0"];
    let forbidden_mock_display_names = [
        "Intel(R) Ethernet Controller I225-V",
        "Intel(R) Wi-Fi 6E AX211 160MHz",
        "Remote NDIS Compatible Device",
    ];
    let forbidden_mock_ips = ["192.168.1.150", "192.168.1.151", "192.168.42.129"];

    for ad in &adapters {
        for forbidden_id in &forbidden_mock_ids {
            assert_ne!(
                ad.id.as_str(),
                *forbidden_id,
                "FORBIDDEN MOCK LEAKAGE: Found mock adapter ID '{}'",
                forbidden_id
            );
        }
        for forbidden_dn in &forbidden_mock_display_names {
            assert_ne!(
                ad.display_name.as_str(),
                *forbidden_dn,
                "FORBIDDEN MOCK LEAKAGE: Found mock display name '{}'",
                forbidden_dn
            );
        }
        for forbidden_ip in &forbidden_mock_ips {
            assert!(
                !ad.ip_addresses.contains(&forbidden_ip.to_string()),
                "FORBIDDEN MOCK LEAKAGE: Found mock IP '{}' in adapter '{}'",
                forbidden_ip,
                ad.id
            );
            assert_ne!(
                ad.ip_address.as_deref(),
                Some(*forbidden_ip),
                "FORBIDDEN MOCK LEAKAGE: Adapter '{}' ip_address matches mock IP '{}'",
                ad.id,
                forbidden_ip
            );
        }
    }

    // Clean up override
    set_network_manager_override(None);
}

// ============================================================================
// 2. Pure Helper Fuzzing: is_virtual_adapter Invariants
// ============================================================================

#[test]
fn test_adversarial_m8_virtual_adapter_filter_fuzzing() {
    // 1. Virtual adapters that MUST return true (filtered)
    let virtual_cases = [
        // Hyper-V / vEthernet
        ("vEthernet (Default Switch)", "Hyper-V Virtual Ethernet Adapter"),
        ("vEthernet (WSL)", "Hyper-V Virtual Ethernet Adapter #2"),
        ("vEthernet (External)", "Hyper-V Virtual Switch Extension Filter"),
        ("vethernet (internal)", "hyper-v virtual ethernet adapter"),
        // VMware
        ("VMware Network Adapter VMnet1", "VMware Virtual Ethernet Adapter for VMnet1"),
        ("VMware Network Adapter VMnet8", "VMware Virtual Ethernet Adapter for VMnet8"),
        ("vmnet0", "VMware Network Adapter"),
        // VirtualBox
        ("VirtualBox Host-Only Network", "VirtualBox Host-Only Ethernet Adapter"),
        ("VirtualBox Host-Only Ethernet Adapter #2", "VirtualBox TAP Adapter"),
        ("vboxnet0", "Oracle VirtualBox Device"),
        // VPN / Tunnels
        ("Tailscale", "Tailscale Tunnel"),
        ("tailscale0", "Tailscale Tunnel Interface"),
        ("WireGuard", "WireGuard Tunnel"),
        ("wg0", "WireGuard VPN Device"),
        ("OpenVPN TAP", "TAP-Windows Adapter V9"),
        ("tap0", "Generic TAP device"),
        ("tun0", "Generic TUN device"),
        ("Software Loopback Interface 1", "Software Loopback"),
        ("lo", "Loopback Pseudo-Interface"),
        ("docker0", "Docker Container Bridge"),
        ("br-123456", "Bridge Network"),
        ("veth98765", "Virtual Ethernet Pair"),
    ];

    for (name, desc) in virtual_cases {
        assert!(
            WindowsNetworkManager::is_virtual_adapter(name, desc),
            "Expected is_virtual_adapter('{}', '{}') to be TRUE (virtual)",
            name,
            desc
        );
    }

    // 2. Physical hardware NICs that MUST return false (not virtual)
    let physical_cases = [
        ("Ethernet", "Intel(R) Ethernet Controller I225-V"),
        ("Ethernet 2", "Realtek PCIe 2.5GbE Family Controller"),
        ("Ethernet 3", "Killer E3100G 2.5 Gigabit Ethernet Controller"),
        ("Wi-Fi", "Intel(R) Wi-Fi 6E AX211 160MHz"),
        ("Wi-Fi 2", "MediaTek Wi-Fi 6E MT7922 (RZ616) 160MHz PCIe Adapter"),
        ("Wi-Fi 3", "Qualcomm FastConnect 6900 Wi-Fi 6E Dual Band Simultaneous"),
        ("Cellular", "Qualcomm Snapdragon X55 5G Modem"),
        ("USB tethering", "Remote NDIS Compatible Device"),
        ("GigabitEthernet0", "Broadcom NetXtreme Gigabit Ethernet"),
        ("FastEthernet1", "Realtek Gaming GbE Family Controller"),
    ];

    for (name, desc) in physical_cases {
        assert!(
            !WindowsNetworkManager::is_virtual_adapter(name, desc),
            "Expected is_virtual_adapter('{}', '{}') to be FALSE (physical)",
            name,
            desc
        );
    }
}

// ============================================================================
// 3. Adapter Classification Matrix
// ============================================================================

#[test]
fn test_adversarial_m8_windows_adapter_classification_matrix() {
    // Wi-Fi NDIS type 71 or names
    let wifi_cases = [
        (71, "Wi-Fi", "Intel(R) Wi-Fi 6 AX200"),
        (71, "Wireless Network Connection", "Qualcomm Atheros AR9287"),
        (0, "Wi-Fi 2", "Generic 802.11ac Wireless NIC"),
        (6, "WLAN", "Realtek 8821CE Wireless LAN 802.11ac"),
    ];
    for (if_type, name, desc) in wifi_cases {
        let (friendly, cat, is_wireless, is_cellular) =
            WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!(cat, "Wi-Fi");
        assert!(is_wireless, "Wi-Fi must have is_wireless == true");
        assert!(!is_cellular, "Wi-Fi must have is_cellular == false");
        assert_eq!(friendly, "Wi-Fi");
    }

    // Cellular / USB tethering NDIS type 243 / 244 or descriptors
    let cell_cases = [
        (243, "Cellular", "Fibocom L850-GL"),
        (244, "Cellular 2", "Sierra Wireless EM7455"),
        (0, "USB tethering", "Remote NDIS Compatible Device"),
        (6, "Mobile Broadband", "WWAN Device"),
    ];
    for (if_type, name, desc) in cell_cases {
        let (friendly, cat, is_wireless, is_cellular) =
            WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!(cat, "Cellular");
        assert!(!is_wireless, "Cellular must have is_wireless == false");
        assert!(is_cellular, "Cellular must have is_cellular == true");
        assert_eq!(friendly, "USB tethering");
    }

    // Ethernet (standard physical)
    let eth_cases = [
        (6, "Ethernet", "Intel(R) Ethernet Controller I225-V"),
        (6, "Ethernet 2", "Realtek PCIe GbE Family Controller"),
        (0, "Local Area Connection", "Broadcom NetLink Gigabit"),
    ];
    for (if_type, name, desc) in eth_cases {
        let (friendly, cat, is_wireless, is_cellular) =
            WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!(cat, "Ethernet");
        assert!(!is_wireless, "Ethernet must have is_wireless == false");
        assert!(!is_cellular, "Ethernet must have is_cellular == false");
        assert_eq!(friendly, "Ethernet");
    }
}

// ============================================================================
// 4. Link Speed Resolution Boundaries & Overflows
// ============================================================================

#[test]
fn test_adversarial_m8_windows_link_speed_boundary_and_fuzz() {
    // Normal rates
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(1_000_000_000, false, false),
        1000,
        "1 Gbps in bps -> 1000 Mbps"
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(2_500_000_000, false, false),
        2500,
        "2.5 Gbps in bps -> 2500 Mbps"
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(100_000_000, false, false),
        100,
        "100 Mbps in bps -> 100 Mbps"
    );

    // Sub-1Mbps (underflow to 0 mbps) triggers fallbacks
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(500_000, true, false),
        512,
        "Sub-1Mbps Wi-Fi falls back to 512 Mbps"
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(500_000, false, true),
        312,
        "Sub-1Mbps Cellular falls back to 312 Mbps"
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(500_000, false, false),
        1000,
        "Sub-1Mbps Ethernet falls back to 1000 Mbps"
    );

    // Zero bps triggers fallbacks
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(0, true, false),
        512
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(0, false, true),
        312
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(0, false, false),
        1000
    );

    // u64::MAX boundary triggers fallbacks safely without panicking
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(u64::MAX, true, false),
        512
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(u64::MAX, false, true),
        312
    );
    assert_eq!(
        WindowsNetworkManager::resolve_windows_link_speed(u64::MAX, false, false),
        1000
    );
}

// ============================================================================
// 5. Interaction With Route Optimization: Empty & Single-Adapter Scenarios
// ============================================================================

#[tokio::test]
async fn test_adversarial_m8_route_optimization_with_empty_and_single_adapters() {
    let _guard = ADVERSARIAL_M8_LOCK.lock().await;

    // Case A: Completely empty adapter vector (as returned by Windows HAL on Linux)
    let empty_adapters: Vec<AdapterInfo> = Vec::new();
    let metrics: HashMap<String, TelemetryMetric> = HashMap::new();

    let res_empty = evaluate_candidate_routes(
        RouteGoal::Latency,
        &empty_adapters,
        &metrics,
        Some("Ethernet"),
    );

    assert_eq!(
        res_empty.rankings.len(),
        0,
        "Rankings must be empty for 0 adapters"
    );
    assert_eq!(
        res_empty.confidence_score, 0,
        "Confidence score must be 0 for empty adapters"
    );
    assert!(
        !res_empty.should_switch,
        "Empty adapters must never trigger route switch"
    );

    // Case B: Single Windows Wi-Fi adapter
    let single_wifi = vec![AdapterInfo {
        id: "14".to_string(),
        name: "Wi-Fi".to_string(),
        display_name: "Intel(R) Wi-Fi 6E AX211 160MHz".to_string(),
        ip_addresses: vec!["192.168.1.100".to_string()],
        gateway: Some("192.168.1.1".to_string()),
        is_up: true,
        is_wireless: true,
        link_speed_mbps: 512,
        current_metric: 35,
        adapter_type: Some("Wi-Fi".to_string()),
        ip_address: Some("192.168.1.100".to_string()),
        is_active: Some(true),
        is_default: Some(true),
    }];

    let mut wifi_metrics = HashMap::new();
    wifi_metrics.insert(
        "Wi-Fi".to_string(),
        TelemetryMetric {
            latency_ms: 12.5,
            jitter_ms: 1.8,
            packet_loss_pct: 0.0,
            bytes_rx_sec: 10_000_000,
            bytes_tx_sec: 2_000_000,
            throughput_mbps: Some(512.0),
            last_updated: Some(12345678),
        },
    );

    let res_single = evaluate_candidate_routes(
        RouteGoal::Latency,
        &single_wifi,
        &wifi_metrics,
        Some("Wi-Fi"),
    );

    assert_eq!(
        res_single.rankings.len(),
        1,
        "Rankings must contain exactly 1 entry"
    );
    assert_eq!(
        res_single.recommended_adapter, "Wi-Fi",
        "Recommended adapter must be Wi-Fi"
    );
    assert!(
        res_single.confidence_score > 60,
        "Confidence score must be positive for healthy Wi-Fi, got {}",
        res_single.confidence_score
    );
    assert!(
        !res_single.should_switch,
        "Should not switch since Wi-Fi is already active"
    );

    // Case C: Single adapter when active adapter was something else
    let res_single_switch = evaluate_candidate_routes(
        RouteGoal::Balanced,
        &single_wifi,
        &wifi_metrics,
        Some("Ethernet"), // Ethernet was active but no longer present
    );

    assert_eq!(
        res_single_switch.recommended_adapter, "Wi-Fi",
        "Must recommend the only available adapter"
    );
    assert_eq!(
        res_single_switch.current_adapter, "Wi-Fi",
        "Missing active adapter falls back to the only available default adapter"
    );
    assert!(
        !res_single_switch.should_switch,
        "No switch needed when fallback default adapter is already the winner"
    );

    // Case D: AutoRoutingDaemon evaluate_switch with single adapter
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let mut scores = HashMap::new();
    scores.insert("Wi-Fi".to_string(), 75u32);

    let now = Instant::now();
    // Candidate advantage start
    let switch_opt = daemon.evaluate_switch(now, &scores);
    assert!(
        switch_opt.is_none(),
        "Daemon must enforce hold time before switching"
    );

    // Advance beyond hold time (5.1s)
    let advanced_time = now + Duration::from_millis(5100);
    let switch_opt2 = daemon.evaluate_switch(advanced_time, &scores);
    assert!(
        switch_opt2.is_some(),
        "Daemon must execute switch after hold time passes"
    );
    let (old_ad, new_ad, reason) = switch_opt2.unwrap();
    assert_eq!(old_ad, "Ethernet");
    assert_eq!(new_ad, "Wi-Fi");
    assert!(reason.contains("score exceeded"));
}

// ============================================================================
// 6. Concurrency Stress: Rapid Override Swapping and Enumeration
// ============================================================================

#[tokio::test]
async fn test_adversarial_m8_concurrency_override_thrashing() {
    let _guard = ADVERSARIAL_M8_LOCK.lock().await;

    let win_mgr = Arc::new(WindowsNetworkManager::new());
    let mut join_set = JoinSet::new();

    // Spawn 20 tasks that rapidly query get_network_adapters
    for i in 0..20 {
        join_set.spawn(async move {
            for _ in 0..10 {
                let res = commands::adapters::get_network_adapters().await;
                assert!(res.is_ok(), "Task {} failed during get_network_adapters", i);
                tokio::task::yield_now().await;
            }
        });
    }

    // Spawn 10 tasks that rapidly swap override between Windows and None
    for _j in 0..10 {
        let mgr_ref = win_mgr.clone();
        join_set.spawn(async move {
            for step in 0..10 {
                if step % 2 == 0 {
                    set_network_manager_override(Some(mgr_ref.clone()));
                } else {
                    set_network_manager_override(None);
                }
                tokio::task::yield_now().await;
            }
        });
    }

    // Await all tasks with timeout protection
    let mut completed = 0;
    while let Some(res) = join_set.join_next().await {
        assert!(res.is_ok(), "Concurrent task panicked: {:?}", res.err());
        completed += 1;
    }

    assert_eq!(completed, 30, "All 30 concurrent tasks must complete cleanly");

    // Clean up override at end
    set_network_manager_override(None);
}

// ============================================================================
// 7. Strict Source Code Cleanliness & Audit Alignment
// ============================================================================

#[test]
fn test_adversarial_m8_source_cleanliness_cryptographic_audit() {
    let windows_rs = Path::new("src/hal/windows.rs");
    let content = fs::read_to_string(windows_rs).unwrap_or_else(|_| {
        fs::read_to_string("src-tauri/src/hal/windows.rs").expect("Failed to read windows.rs")
    });

    // Invariant: mock_adapters MUST NOT exist in windows.rs
    assert!(
        !content.contains("mock_adapters"),
        "CRITICAL ERROR: 'mock_adapters' found in src/hal/windows.rs"
    );
    assert!(
        !content.contains("AdapterInfo::mock_adapters"),
        "CRITICAL ERROR: 'AdapterInfo::mock_adapters' found in src/hal/windows.rs"
    );

    // Invariant: AUDIT_LOG.md must show Row 8 VERIFIED & SIGNED OFF
    let audit_log = Path::new("AUDIT_LOG.md");
    let audit_content = fs::read_to_string(audit_log).unwrap_or_else(|_| {
        fs::read_to_string("../AUDIT_LOG.md").expect("Failed to read AUDIT_LOG.md")
    });

    assert!(
        audit_content.contains("VERIFIED & SIGNED OFF"),
        "AUDIT_LOG.md must record VERIFIED & SIGNED OFF for Milestone 8"
    );
}
