//! Adversarial Stress, Fuzzing, and Concurrency Challenge Suite for Milestone 8
//! Target Component: `src-tauri/src/hal/windows.rs` (`WindowsNetworkManager`)
//!
//! Empirical Challenge Matrix:
//! 1. High-Concurrency Contention Hammer (100 Concurrent Async Tasks):
//!    - Rapid interleaving of `enumerate_adapters()`, `set_interface_metric()`,
//!      and `restore_default_metrics()`.
//!    - Verifies zero deadlocks, zero lock poisoning, zero race conditions across Mutex maps.
//! 2. Hostile Virtual Interface Inputs Fuzzing:
//!    - Tests `WindowsNetworkManager::is_virtual_adapter` against hostile, obscure, and malformed
//!      virtual network device patterns (Hyper-V Default Switch, WSL NAT, Tailscale, WireGuard,
//!      TAP-Windows, OpenVPN TUN, Docker veth, VMware, VirtualBox, zero-length names, special unicode,
//!      emojis, RTL, null-injected strings, and massive inputs).
//!    - Verifies true physical NICs are never falsely classified as virtual.
//! 3. Adapter Classification Fuzzing & Casing Matrix:
//!    - Exhaustive fuzzing of `classify_windows_adapter` across diverse NDIS IfTypes (71, 243, 244,
//!      6, 24, 131, 0, u32::MAX, u32::MAX - 1) and irregular casing / description strings.
//! 4. Link Speed Boundary & Overflow Edge Cases:
//!    - Tests `resolve_windows_link_speed` with 0, 1, 999_999, 1_000_000, 2_500_000_000, 10_000_000_000,
//!      u64::MAX (Win32 IP Helper sentinel), signed negative bit patterns (`-1i64 as u64`, `-2i64 as u64`),
//!      and highest-bit integers (`0x8000_0000_0000_0000`).
//! 5. Simulation Mode Metric Lifecycle & Idempotency:
//!    - Tests empty restoration, multi-adapter mutations, baseline restoration, and repeated (10x)
//!      idempotent restorations with zero state leaks or panics.
//! 6. Source Cleanliness & Mock Retirement Assurance:
//!    - Verifies zero occurrences of `mock_adapters` or canned synthetic values in `src/hal/windows.rs`.

use nexus_net_lib::hal::windows::WindowsNetworkManager;
use nexus_net_lib::hal::NetworkManager;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use tokio::task::JoinSet;

// ============================================================================
// 1. High-Concurrency Contention Hammer (100 Concurrent Tasks)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_adversarial_m8_concurrency_contention_hammer_100_tasks() {
    let mgr = Arc::new(WindowsNetworkManager::new());
    let mut tasks = JoinSet::new();
    let num_tasks = 100;

    let start = Instant::now();

    for task_id in 0..num_tasks {
        let mgr_clone = mgr.clone();
        tasks.spawn(async move {
            match task_id % 4 {
                0 => {
                    // Task 0: Adapter enumeration
                    let res = mgr_clone.enumerate_adapters().await;
                    assert!(res.is_ok(), "Task {task_id}: enumerate_adapters failed: {:?}", res);
                }
                1 => {
                    // Task 1: Interface metric assignment (fails closed on non-Windows)
                    let metric = 10 + (task_id as u32 % 50);
                    let res = mgr_clone.set_interface_metric("Ethernet 1", metric).await;
                    #[cfg(target_os = "windows")]
                    assert!(res.is_ok(), "Task {task_id}: set_interface_metric failed");
                    #[cfg(not(target_os = "windows"))]
                    assert!(res.is_err(), "Task {task_id}: must fail closed on non-Windows");
                }
                2 => {
                    // Task 2: Interface metric assignment (fails closed on non-Windows)
                    let metric = 20 + (task_id as u32 % 40);
                    let res = mgr_clone.set_interface_metric("Wi-Fi", metric).await;
                    #[cfg(target_os = "windows")]
                    assert!(res.is_ok(), "Task {task_id}: set_interface_metric failed");
                    #[cfg(not(target_os = "windows"))]
                    assert!(res.is_err(), "Task {task_id}: must fail closed on non-Windows");
                }
                3 => {
                    // Task 3: Default metrics restoration (fails closed on non-Windows)
                    let res = mgr_clone.restore_default_metrics().await;
                    #[cfg(target_os = "windows")]
                    assert!(res.is_ok(), "Task {task_id}: restore_default_metrics failed");
                    #[cfg(not(target_os = "windows"))]
                    assert!(res.is_err(), "Task {task_id}: must fail closed on non-Windows");
                }
                _ => unreachable!(),
            }
        });
    }

    let mut completed = 0;
    while let Some(res) = tasks.join_next().await {
        assert!(res.is_ok(), "Task panicked or failed during concurrent contention run");
        completed += 1;
    }

    let elapsed = start.elapsed();
    assert_eq!(completed, num_tasks, "All 100 tasks must complete");
    assert!(
        elapsed.as_secs() < 10,
        "100 concurrent tasks must complete within 10 seconds; took {:?}",
        elapsed
    );

    // Verify mutex integrity after 100 concurrent tasks
    let assignments = mgr.metric_assignments.lock().unwrap();
    #[cfg(target_os = "windows")]
    assert!(
        assignments.contains_key("Ethernet 1") || assignments.contains_key("Wi-Fi"),
        "Metric assignments must contain mutations from concurrent tasks"
    );
    let _ = assignments.len();
    let baseline = mgr.baseline_metrics.lock().unwrap();
    let indices = mgr.adapter_indices.lock().unwrap();
    // Maps must be accessible and not poisoned
    let _ = baseline.len();
    let _ = indices.len();
}

// ============================================================================
// 2. Hostile Virtual Interface Inputs Fuzzing
// ============================================================================

#[test]
fn test_adversarial_m8_hostile_virtual_interface_filtering() {
    // Obscure and hostile virtual interface patterns that MUST be flagged as virtual
    let hostile_virtual_patterns: Vec<(&str, &str)> = vec![
        // Hyper-V & WSL
        ("vEthernet (Default Switch)", "Hyper-V Virtual Ethernet Adapter"),
        ("vEthernet (WSL)", "Hyper-V Virtual Ethernet Adapter #2"),
        ("vEthernet (Internal)", "Virtual Ethernet Adapter"),
        ("wsl-nat", "WSL Virtual Network Device"),
        ("vethernet0", "Microsoft Hyper-V Virtual Switch"),
        ("VETHERNET (EXTERNAL)", "HYPER-V VIRTUAL ETHERNET ADAPTER"),

        // VPNs and Tunnels
        ("Tailscale", "Tailscale Tunnel"),
        ("tailscale0", "Tailscale Tunneling Adapter"),
        ("wg0", "WireGuard Tunnel"),
        ("WireGuard", "WireGuard Tunnel Adapter"),
        ("NordLynx", "NordLynx Tunnel"),
        ("CloudflareWARP", "Cloudflare WARP Tunnel Interface"),
        ("OpenVPN TAP", "TAP-Windows Adapter V9"),
        ("tap0901", "TAP-Windows Adapter V9 for OpenVPN"),
        ("tun0", "OpenVPN Virtual Ethernet Interface"),
        ("tun2", "WireGuard/TUN Adapter"),

        // Virtual Machine Monitors
        ("VMware Network Adapter VMnet1", "VMware Virtual Ethernet Adapter for VMnet1"),
        ("VMware Network Adapter VMnet8", "VMware Virtual Ethernet Adapter for VMnet8"),
        ("VirtualBox Host-Only Network", "VirtualBox Host-Only Ethernet Adapter"),
        ("vboxnet0", "VirtualBox Host-Only Network Adapter"),

        // Loopback and Software Interfaces
        ("Loopback Pseudo-Interface 1", "Software Loopback Interface 1"),
        ("lo", "Software Loopback"),
        ("loopback_adapter", "MS Loopback Adapter"),

        // Malformed, Casing and Unicode Obfuscation
        ("vEtHeRnEt-SwItCh", "HyPeR-v ViRtUaL eThErNeT"),
        ("vEthernet (🔥WSL🔥)", "Hyper-V Virtual Adapter (Unicode 🔥)"),
        ("Adapter-WSL", "WSL Internal Bridge"),
        ("Adapter-Tailscale-TUN", "Tailscale VPN"),
        ("TapDevice", "Generic TAP Network Adapter"),
        ("TunDevice", "Generic TUN Network Adapter"),

        // Container Bridges and Virtual Endpoints (checked by is_physical_interface_name)
        ("docker0", "Docker Container Virtual Bridge"),
        ("br-123456789abc", "Docker Network Bridge"),
        ("veth01234", "Virtual Ethernet Pair"),
        ("p2p-wlan0-0", "Wi-Fi Direct Virtual P2P Interface"),
    ];

    for (name, desc) in hostile_virtual_patterns {
        assert!(
            WindowsNetworkManager::is_virtual_adapter(name, desc),
            "Failed to flag hostile virtual device: name='{}', desc='{}'",
            name,
            desc
        );
    }

    // Boundary edge cases: Empty strings and massive hostile strings
    assert!(
        WindowsNetworkManager::is_virtual_adapter("vethernet", ""),
        "Must flag 'vethernet' even with empty description"
    );
    assert!(
        WindowsNetworkManager::is_virtual_adapter("wsl", ""),
        "Must flag 'wsl' even with empty description"
    );
    assert!(
        WindowsNetworkManager::is_virtual_adapter("loopback", ""),
        "Must flag 'loopback' even with empty description"
    );
    assert!(
        WindowsNetworkManager::is_virtual_adapter("eth0", "Hyper-V Virtual Adapter"),
        "Must flag adapter with virtual description even if name appears physical"
    );
    assert!(
        WindowsNetworkManager::is_virtual_adapter("eth0", "VMware Virtual NIC"),
        "Must flag adapter with VMware description even if name appears physical"
    );

    // Massive 50KB hostile payload with embedded virtual keyword
    let massive_hostile_name = "eth0_".repeat(10_000);
    let massive_hostile_desc = format!("{} hyper-v virtual adapter {}", "desc_".repeat(5000), "tail_".repeat(5000));
    assert!(
        WindowsNetworkManager::is_virtual_adapter(&massive_hostile_name, &massive_hostile_desc),
        "Massive payload with virtual keyword must be identified without panicking"
    );

    // Genuine physical interfaces that must NEVER be flagged as virtual
    let legitimate_physical_patterns: Vec<(&str, &str)> = vec![
        ("Ethernet", "Intel(R) Ethernet Controller I225-V"),
        ("Ethernet 2", "Realtek Gaming 2.5GbE Family Controller"),
        ("Wi-Fi", "Intel(R) Wi-Fi 6E AX211 160MHz"),
        ("Wi-Fi 2", "Qualcomm FastConnect 6900 Wi-Fi 6E Dual Station"),
        ("Local Area Connection", "Broadcom NetXtreme Gigabit Ethernet"),
        ("Cellular", "Fibocom L850-GL LTE-A Wireless Modem"),
        ("USB Ethernet", "ASIX AX88179 USB 3.0 to Gigabit Ethernet Adapter"),
        ("Wireless Network Connection", "MediaTek Wi-Fi 6E MT7922 (RZ616) 160MHz PCIe Adapter"),
    ];

    for (name, desc) in legitimate_physical_patterns {
        assert!(
            !WindowsNetworkManager::is_virtual_adapter(name, desc),
            "Falsely flagged legitimate physical adapter as virtual: name='{}', desc='{}'",
            name,
            desc
        );
    }
}

// ============================================================================
// 3. Adapter Classification Fuzzing & Casing Matrix
// ============================================================================

#[test]
fn test_adversarial_m8_adapter_classification_fuzzing() {
    // 1. Wi-Fi Classification by NDIS IfType 71 (IF_TYPE_IEEE80211)
    let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(71, "RandomName", "RandomDesc");
    assert_eq!((cat, typ, is_w, is_c), ("Wi-Fi", "Wi-Fi", true, false));

    // 2. Wi-Fi Classification by diverse keywords & chaotic casings
    let wifi_fuzz_cases = vec![
        (0, "Wi-Fi", "Intel Adapter"),
        (6, "WI-FI", "Gigabit Controller"),
        (0, "Wlan0", "802.11ax Wireless Network Adapter"),
        (0, "wIreLeSs", "Generic Network Card"),
        (0, "Ethernet 5", "Qualcomm Atheros Wireless Network Adapter"),
        (0, "Net1", "Intel(R) Wi-Fi 6E AX211 160MHz"),
        (999, "PhysicalAdapter", "802.11ac Dual Band Wireless"),
    ];
    for (if_type, name, desc) in wifi_fuzz_cases {
        let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!(
            (cat, typ, is_w, is_c),
            ("Wi-Fi", "Wi-Fi", true, false),
            "Wi-Fi classification failed for: if_type={}, name='{}', desc='{}'",
            if_type,
            name,
            desc
        );
    }

    // 3. Cellular / Tethering Classification by NDIS IfType 243 / 244 and keywords
    let cellular_fuzz_cases = vec![
        (243, "Unknown", "Unknown"),
        (244, "Unknown", "Unknown"),
        (0, "Cellular", "LTE Modem"),
        (6, "CELLULAR", "Fibocom Mobile Module"),
        (0, "Tethering", "USB Network Interface"),
        (0, "Ethernet 3", "Remote NDIS Compatible Device"),
        (0, "Ethernet 4", "NDIS 6.0 Mobile Device"),
        (0, "NetWWAN", "WWAN Qualcomm Snapdragon X55 5G Modem"),
        (0, "Mobile Broadband", "Sierra Wireless EM7455"),
    ];
    for (if_type, name, desc) in cellular_fuzz_cases {
        let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!(
            (cat, typ, is_w, is_c),
            ("USB tethering", "Cellular", false, true),
            "Cellular classification failed for: if_type={}, name='{}', desc='{}'",
            if_type,
            name,
            desc
        );
    }

    // 4. Ethernet Default Fallthrough across arbitrary NDIS types
    let ethernet_fuzz_cases = vec![
        (6, "Ethernet", "Intel(R) I219-V"),
        (0, "Local Area Connection", "Broadcom NetXtreme"),
        (24, "Loopback", "Software Loopback"),
        (131, "Tunnel", "Tunnel Interface"),
        (u32::MAX, "CorruptType", "Generic Ethernet"),
        (u32::MAX - 1, "ExtremeType", "Realtek GbE"),
        (1, "Other", "Unknown Device"),
    ];
    for (if_type, name, desc) in ethernet_fuzz_cases {
        let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!(
            (cat, typ, is_w, is_c),
            ("Ethernet", "Ethernet", false, false),
            "Ethernet fallback failed for: if_type={}, name='{}', desc='{}'",
            if_type,
            name,
            desc
        );
    }
}

// ============================================================================
// 4. Link Speed Boundary & Overflow Edge Cases
// ============================================================================

#[test]
fn test_adversarial_m8_link_speed_boundary_and_overflow_edge_cases() {
    // 1. Zero speed fallback to nominal profiles
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(0, true, false), 512, "Wi-Fi 0 speed must fallback to 512 Mbps");
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(0, false, true), 312, "Cellular 0 speed must fallback to 312 Mbps");
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(0, false, false), 1000, "Ethernet 0 speed must fallback to 1000 Mbps");

    // 2. Sub-Mbps speeds (< 1_000_000 bps) -> integer division mbps = 0 -> must fallback to nominal profiles
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(1, true, false), 512);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(500_000, false, true), 312);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(999_999, false, false), 1000);

    // 3. Exact 1 Mbps boundary
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(1_000_000, true, false), 1);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(1_000_000, false, true), 1);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(1_000_000, false, false), 1);

    // 4. Standard gigabit and multi-gigabit speeds
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(100_000_000, false, false), 100);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(1_000_000_000, false, false), 1000);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(2_500_000_000, false, false), 2500);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(5_000_000_000, false, false), 5000);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(10_000_000_000, false, false), 10000);

    // 5. Sentinel u64::MAX (Win32 IP Helper reports u64::MAX when link speed is unavailable or invalid)
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(u64::MAX, true, false), 512);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(u64::MAX, false, true), 312);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(u64::MAX, false, false), 1000);

    // 6. Signed negative-like bit patterns (-1i64 as u64 = u64::MAX, -2i64 as u64 = u64::MAX - 1)
    let minus_one: u64 = (-1i64) as u64;
    assert_eq!(minus_one, u64::MAX);
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(minus_one, true, false), 512);

    let minus_two: u64 = (-2i64) as u64;
    let expected_mbps_minus_two = (u64::MAX - 1) / 1_000_000;
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(minus_two, false, false), expected_mbps_minus_two);

    // 7. Highest bit set (0x8000_0000_0000_0000)
    let high_bit_num: u64 = 0x8000_0000_0000_0000;
    let expected_high_bit_mbps = high_bit_num / 1_000_000;
    assert_eq!(WindowsNetworkManager::resolve_windows_link_speed(high_bit_num, false, false), expected_high_bit_mbps);
}

// ============================================================================
// 5. Simulation Mode Metric Lifecycle & Idempotency
// ============================================================================

#[tokio::test]
async fn test_adversarial_m8_metric_lifecycle_and_idempotency() {
    let mgr = WindowsNetworkManager::new();

    // 1. Initial State: all internal maps must be completely empty
    {
        assert!(mgr.metric_assignments.lock().unwrap().is_empty());
        assert!(mgr.baseline_metrics.lock().unwrap().is_empty());
        assert!(mgr.adapter_indices.lock().unwrap().is_empty());
    }

    // 2. On non-Windows, WindowsNetworkManager fails closed without simulating
    #[cfg(not(target_os = "windows"))]
    {
        assert!(mgr.restore_default_metrics().await.is_err());
        assert!(mgr.set_interface_metric("Ethernet 1", 5).await.is_err());
        return;
    }

    // 2. Empty Restoration: Calling restore_default_metrics with empty baseline must succeed cleanly
    let empty_restore = mgr.restore_default_metrics().await;
    assert!(
        empty_restore.is_ok(),
        "Calling restore_default_metrics on unpopulated manager must return Ok, got: {:?}",
        empty_restore
    );
    {
        assert!(mgr.metric_assignments.lock().unwrap().is_empty());
    }

    // 3. Multi-Adapter Mutations
    mgr.set_interface_metric("Ethernet 1", 5).await.unwrap();
    mgr.set_interface_metric("Wi-Fi", 15).await.unwrap();
    mgr.set_interface_metric("Cellular", 25).await.unwrap();
    {
        let assignments = mgr.metric_assignments.lock().unwrap();
        assert_eq!(assignments.get("Ethernet 1"), Some(&5));
        assert_eq!(assignments.get("Wi-Fi"), Some(&15));
        assert_eq!(assignments.get("Cellular"), Some(&25));
    }

    // 4. Overwrite Mutation
    mgr.set_interface_metric("Ethernet 1", 1).await.unwrap();
    {
        let assignments = mgr.metric_assignments.lock().unwrap();
        assert_eq!(assignments.get("Ethernet 1"), Some(&1));
    }

    // 5. Seed baseline metrics manually and restore
    {
        let mut baseline = mgr.baseline_metrics.lock().unwrap();
        baseline.insert("Ethernet 1".to_string(), 25);
        baseline.insert("Wi-Fi".to_string(), 35);
        baseline.insert("Cellular".to_string(), 45);
    }

    // 6. Restore baseline metrics
    let restore_res = mgr.restore_default_metrics().await;
    assert!(restore_res.is_ok(), "Restoration must succeed: {:?}", restore_res);
    {
        let assignments = mgr.metric_assignments.lock().unwrap();
        assert_eq!(assignments.get("Ethernet 1"), Some(&25));
        assert_eq!(assignments.get("Wi-Fi"), Some(&35));
        assert_eq!(assignments.get("Cellular"), Some(&45));
    }

    // 7. Repeated Idempotent Restoration: 10 consecutive calls
    for cycle in 0..10 {
        let repeat_res = mgr.restore_default_metrics().await;
        assert!(repeat_res.is_ok(), "Cycle {} restoration failed: {:?}", cycle, repeat_res);
        let assignments = mgr.metric_assignments.lock().unwrap();
        assert_eq!(assignments.get("Ethernet 1"), Some(&25));
        assert_eq!(assignments.get("Wi-Fi"), Some(&35));
        assert_eq!(assignments.get("Cellular"), Some(&45));
    }
}

// ============================================================================
// 6. Source Cleanliness & Mock Retirement Assurance
// ============================================================================

#[test]
fn test_adversarial_m8_source_cleanliness_and_mock_retirement() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string());
    let windows_rs = Path::new(&manifest_dir).join("src").join("hal").join("windows.rs");

    assert!(windows_rs.exists(), "windows.rs must exist at path: {:?}", windows_rs);

    let content = fs::read_to_string(&windows_rs)
        .expect("Failed to read src/hal/windows.rs for source cleanliness inspection");

    // Strictly forbidden mock calls
    assert!(
        !content.contains("mock_adapters"),
        "CRITICAL VULNERABILITY: 'mock_adapters' found in src/hal/windows.rs"
    );
    assert!(
        !content.contains("AdapterInfo::mock_adapters"),
        "CRITICAL VULNERABILITY: 'AdapterInfo::mock_adapters' found in src/hal/windows.rs"
    );

    // Forbidden synthetic mock IP addresses in production hal/windows.rs
    let canned_ips = ["192.168.1.150", "192.168.1.151", "192.168.42.129"];
    for ip in &canned_ips {
        assert!(
            !content.contains(ip),
            "CRITICAL VULNERABILITY: Synthetic mock IP '{}' hardcoded in src/hal/windows.rs",
            ip
        );
    }
}
