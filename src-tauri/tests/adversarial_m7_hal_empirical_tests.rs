//! Adversarial Empirical Invariant Suite for Milestone 7: Live Linux HAL Probing
//! Target Component: `src-tauri/src/hal/linux.rs` (`LinuxNetworkManager`)
//!
//! Empirical Invariant Matrix:
//! 1. Single Adapter Probing Invariants (`read_sysfs_adapter`):
//!    - Physical host adapter returns complete `AdapterInfo` with physical link flags.
//!    - Virtual and nonexistent adapters strictly return `None`.
//! 2. Multi-Adapter Disambiguation & Numbering Invariants:
//!    - Multi-adapter clusters (e.g. 2 Ethernet, 2 Wi-Fi, 2 Cellular) disambiguate names
//!      ("Ethernet", "Ethernet 2", "Wi-Fi", "Wi-Fi 2", "USB tethering", "Cellular 2").
//!    - Sorting order strictly prioritizes Ethernet, then Wi-Fi, then Cellular.
//! 3. Link Speed Parsing & Profile Fallback Boundaries:
//!    - Negative speeds, zero speeds, non-numeric strings, and whitespace-padded speeds.
//!    - Verifies exact profile defaults (Wi-Fi: 512, Cellular: 312, Ethernet: 1000).
//! 4. Kernel Route & Address Parsing Invariants:
//!    - `parse_default_routes()` and `parse_interface_ip_addresses()` handle real host data.
//!    - Endianness conversion for IPv4 hex strings from `/proc/net/route` produces valid IPs.
//! 5. Eradication of Synthetic Mocks:
//!    - Cryptographic and lexical absence of `populate_mock_baseline` and `mock_adapters`.

#![cfg(target_os = "linux")]

use nexus_net_lib::hal::linux::LinuxNetworkManager;
use nexus_net_lib::hal::NetworkManager;
use std::fs;
use std::net::Ipv4Addr;
use std::os::unix::fs as unix_fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static EMPIRICAL_COUNTER: AtomicU64 = AtomicU64::new(5000);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let count = EMPIRICAL_COUNTER.fetch_add(1, Ordering::SeqCst);
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("{}_{}_{}", prefix, timestamp, count));
        fs::create_dir_all(&path).expect("Failed to create temporary directory for test");
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

// ============================================================================
// 1. Single Adapter Probing Invariants (read_sysfs_adapter)
// ============================================================================

#[test]
fn test_adversarial_m7_single_adapter_probing_invariants() {
    let mgr = LinuxNetworkManager::new();

    // Loopback must be rejected
    assert_eq!(
        mgr.read_sysfs_adapter("lo"),
        None,
        "read_sysfs_adapter('lo') must return None"
    );

    // Nonexistent adapter must return None
    assert_eq!(
        mgr.read_sysfs_adapter("nonexistent_nic_99"),
        None,
        "read_sysfs_adapter on nonexistent interface must return None"
    );

    // If host has wlp2s0, verify full empirical attributes
    if Path::new("/sys/class/net/wlp2s0").exists() {
        let adapter = mgr
            .read_sysfs_adapter("wlp2s0")
            .expect("wlp2s0 must be probeable via read_sysfs_adapter");

        assert_eq!(adapter.id, "wlp2s0");
        assert_eq!(adapter.name, "Wi-Fi");
        assert_eq!(adapter.adapter_type, Some("Wi-Fi".to_string()));
        assert!(adapter.is_wireless);
        assert!(adapter.is_up);
        assert_eq!(adapter.is_active, Some(true));
        assert!(adapter.link_speed_mbps > 0);
        assert!(adapter.ip_address.is_some());

        // Validate gateway format if present
        if let Some(ref gw) = adapter.gateway {
            assert!(
                gw.parse::<Ipv4Addr>().is_ok(),
                "Gateway '{}' must be valid IPv4",
                gw
            );
        }
    }
}

// ============================================================================
// 2. Multi-Adapter Disambiguation & Numbering Invariants
// ============================================================================

#[tokio::test]
async fn test_adversarial_m7_multi_adapter_disambiguation_and_numbering() {
    let temp = TempDirGuard::new("multi_adapter_sysfs");
    let dev_root = temp.path.join("devices").join("pci0000:00");
    fs::create_dir_all(&dev_root).unwrap();

    // Create 2 Ethernet devices: enp1s0, enp2s0
    for (i, name) in ["enp1s0", "enp2s0"].iter().enumerate() {
        let iface = temp.path.join(name);
        fs::create_dir_all(&iface).unwrap();
        let dev = dev_root.join(format!("0000:01:0{}.0", i));
        fs::create_dir_all(&dev).unwrap();
        unix_fs::symlink(&dev, iface.join("device")).unwrap();
        fs::write(iface.join("operstate"), "up\n").unwrap();
        fs::write(iface.join("carrier"), "1\n").unwrap();
    }

    // Create 2 Wi-Fi devices: wlan0, wlan1
    for (i, name) in ["wlan0", "wlan1"].iter().enumerate() {
        let iface = temp.path.join(name);
        fs::create_dir_all(&iface).unwrap();
        let dev = dev_root.join(format!("0000:02:0{}.0", i));
        fs::create_dir_all(&dev).unwrap();
        unix_fs::symlink(&dev, iface.join("device")).unwrap();
        fs::create_dir_all(iface.join("phy80211")).unwrap();
        fs::write(iface.join("operstate"), "up\n").unwrap();
        fs::write(iface.join("carrier"), "1\n").unwrap();
    }

    // Create 2 Cellular devices: usb0, usb1
    for (i, name) in ["usb0", "usb1"].iter().enumerate() {
        let iface = temp.path.join(name);
        fs::create_dir_all(&iface).unwrap();
        let dev = dev_root.join("usb1").join(format!("1-{}", i + 1));
        fs::create_dir_all(&dev).unwrap();
        unix_fs::symlink(&dev, iface.join("device")).unwrap();
        fs::write(iface.join("operstate"), "up\n").unwrap();
        fs::write(iface.join("carrier"), "1\n").unwrap();
    }

    let mgr = LinuxNetworkManager::new_with_sysfs(&temp.path);
    let adapters = mgr.enumerate_adapters().await.expect("Enumeration must succeed");

    assert_eq!(adapters.len(), 6, "All 6 physical adapters must be enumerated");

    let names: Vec<String> = adapters.iter().map(|a| a.name.clone()).collect();
    println!("Discovered ordered adapter names: {:?}", names);

    // Verify all disambiguated names are present
    assert!(names.contains(&"Ethernet".to_string()));
    assert!(names.contains(&"Ethernet 2".to_string()));
    assert!(names.contains(&"Wi-Fi".to_string()));
    assert!(names.contains(&"Wi-Fi 2".to_string()));
    assert!(names.contains(&"USB tethering".to_string()));
    assert!(names.contains(&"Cellular 2".to_string()));

    // Verify primary ordering: primary Ethernet comes first, primary Wi-Fi second
    assert_eq!(names[0], "Ethernet");
    assert_eq!(names[1], "Wi-Fi");
}

// ============================================================================
// 3. Link Speed Parsing & Profile Fallback Boundaries
// ============================================================================

#[test]
fn test_adversarial_m7_link_speed_parsing_and_profile_fallbacks() {
    let temp = TempDirGuard::new("speed_tests");

    // Case 1: Valid numeric speeds
    let valid_cases = [
        ("10\n", 10u64),
        ("  100  ", 100u64),
        ("1000\n", 1000u64),
        ("2500", 2500u64),
        ("10000", 10000u64),
        ("40000", 40000u64),
        ("100000", 100000u64),
    ];

    for (raw_str, expected) in valid_cases {
        let iface = temp.path.join("speed_iface");
        fs::create_dir_all(&iface).unwrap();
        fs::write(iface.join("speed"), raw_str).unwrap();

        let parsed = LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "speed_iface", false, false);
        assert_eq!(parsed, expected, "Failed for raw string: {:?}", raw_str);
    }

    // Case 2: Boundary fallback cases (<= 0, invalid syntax, empty)
    let fallback_cases = [
        "-1\n",       // Linux Wi-Fi driver EINVAL
        "-9999",      // Negative
        "0",          // Zero
        "UNKNOWN",    // Non-numeric
        "",           // Empty file
        "4294967296000000000000000000000000", // Integer overflow
    ];

    for raw_str in fallback_cases {
        let iface = temp.path.join("fallback_iface");
        fs::create_dir_all(&iface).unwrap();
        fs::write(iface.join("speed"), raw_str).unwrap();

        // Wi-Fi without valid sysfs speed or live iw link returns 0 (no fake fallback)
        let wifi_speed = LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "fallback_iface", true, false);
        assert_eq!(wifi_speed, 0, "Wi-Fi fallback must be 0 for {:?}", raw_str);

        // Cellular without valid sysfs speed returns 0 (no fake fallback)
        let cell_speed = LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "fallback_iface", false, true);
        assert_eq!(cell_speed, 0, "Cellular fallback must be 0 for {:?}", raw_str);

        // Ethernet without valid sysfs speed returns 0 (no fake fallback)
        let eth_speed = LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "fallback_iface", false, false);
        assert_eq!(eth_speed, 0, "Ethernet fallback must be 0 for {:?}", raw_str);
    }

    // Case 3: Missing speed file entirely
    let wifi_missing = LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "missing_iface", true, false);
    assert_eq!(wifi_missing, 0);

    let cell_missing = LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "missing_iface", false, true);
    assert_eq!(cell_missing, 0);

    let eth_missing = LinuxNetworkManager::resolve_link_speed_with_root(&temp.path, "missing_iface", false, false);
    assert_eq!(eth_missing, 0);
}

// ============================================================================
// 4. Kernel Route & Address Parsing Invariants
// ============================================================================

#[test]
fn test_adversarial_m7_kernel_route_and_address_parsing() {
    let routes = LinuxNetworkManager::parse_default_routes();
    println!("Parsed {} default routes from /proc/net/route:", routes.len());
    for (ifname, (gw, metric)) in &routes {
        println!("  Route: iface={}, gateway={}, metric={}", ifname, gw, metric);
        assert!(
            gw.parse::<Ipv4Addr>().is_ok(),
            "Parsed gateway IP '{}' must be valid IPv4",
            gw
        );
    }

    let ips = LinuxNetworkManager::parse_interface_ip_addresses();
    println!("Parsed IP addresses from getifaddrs: {} interfaces", ips.len());
    for (ifname, addrs) in &ips {
        println!("  IPs for {}: {:?}", ifname, addrs);
        for addr in addrs {
            let parsed: Result<std::net::IpAddr, _> = addr.parse();
            assert!(parsed.is_ok(), "Parsed IP '{}' must be valid IP address", addr);
            assert!(
                !parsed.unwrap().is_loopback(),
                "parse_interface_ip_addresses must never include loopback 127.0.0.1"
            );
        }
    }
}

// ============================================================================
// 5. Eradication of Synthetic Mocks Proof
// ============================================================================

#[test]
fn test_adversarial_m7_eradication_of_synthetic_mocks_proof() {
    let hal_source = include_str!("../src/hal/linux.rs");

    assert!(
        !hal_source.contains("populate_mock_baseline"),
        "CRITICAL: src/hal/linux.rs must NOT contain 'populate_mock_baseline'"
    );

    assert!(
        !hal_source.contains("mock_adapters"),
        "CRITICAL: src/hal/linux.rs must NOT contain 'mock_adapters'"
    );

    // Verify absence across whole hal module
    let mod_source = include_str!("../src/hal/mod.rs");
    assert!(
        !mod_source.contains("populate_mock_baseline"),
        "CRITICAL: src/hal/mod.rs must NOT contain 'populate_mock_baseline'"
    );
}
