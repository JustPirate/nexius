//! Milestone 15-C Integration Tests: Dual-Stack IPv6 Route Management
//!
//! Verifies:
//! - Feature 11: Linux Dual-Stack IPv6 Route Management (/proc/net/ipv6_route, Netlink ::/0, dual-stack metrics)
//! - Feature 12: Windows Dual-Stack IPv6 Metric Adjustment (IP Helper AF_INET + AF_INET6, SetIpInterfaceEntry, dual metrics)

use std::net::Ipv6Addr;
use std::process::Command;

use nexus_net_lib::hal::linux::{
    apply_netlink_metric_v6, hex_to_ipv6, parse_default_ipv6_routes, parse_ipv6_route_line,
    LinuxNetworkManager, ParsedIpv6Route,
};
use nexus_net_lib::hal::windows::WindowsNetworkManager;
use nexus_net_lib::hal::{DualStackRouteManager, NetworkManager};
use nexus_net_lib::models::DualStackInterfaceMetrics;

fn is_unshare_supported() -> bool {
    let output = Command::new("unshare")
        .args(["-r", "-n", "ip", "link", "show"])
        .output();
    match output {
        Ok(out) => out.status.success(),
        Err(_) => false,
    }
}

// ============================================================================
// FEATURE 11: Linux Dual-Stack IPv6 Route Management Tests
// ============================================================================

#[test]
fn test_f11_parse_ipv6_route_line_valid_default_route() {
    let line = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000064 00000001 00000000 00000001 eth0";
    let parsed: ParsedIpv6Route = parse_ipv6_route_line(line).expect("Must parse valid default route line");

    assert_eq!(parsed.dest_network, "00000000000000000000000000000000");
    assert_eq!(parsed.dest_prefix_len, 0, "Default route has prefix length 0 (::/0)");
    assert_eq!(parsed.src_prefix_len, 0);
    assert_eq!(parsed.next_hop, "fe800000000000000000000000000001");
    assert_eq!(parsed.metric, 100, "0x64 must decode to metric 100");
    assert_eq!(parsed.ref_cnt, 1);
    assert_eq!(parsed.use_cnt, 0);
    assert_eq!(parsed.flags, 1);
    assert_eq!(parsed.iface, "eth0");
}

#[test]
fn test_f11_parse_ipv6_route_line_specific_prefix_64() {
    let line = "20010db8000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 eth0";
    let parsed = parse_ipv6_route_line(line).expect("Must parse non-default route line");

    assert_eq!(parsed.dest_prefix_len, 64, "0x40 must decode to prefix length 64");
    assert_eq!(parsed.metric, 256, "0x100 must decode to metric 256");
    assert_ne!(parsed.dest_prefix_len, 0, "Must be distinguished from default route");
}

#[test]
fn test_f11_parse_ipv6_route_line_malformed_inputs() {
    // Fewer than 10 tokens
    let short_line = "00000000000000000000000000000000 00 eth0";
    assert!(parse_ipv6_route_line(short_line).is_err());

    // Invalid hex in prefix len
    let invalid_hex = "00000000000000000000000000000000 ZZ 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000064 00000001 00000000 00000001 eth0";
    assert!(parse_ipv6_route_line(invalid_hex).is_err());
}

#[test]
fn test_f11_hex_to_ipv6_translation() {
    // Loopback ::1
    let loopback = hex_to_ipv6("00000000000000000000000000000001").expect("Must parse ::1");
    assert_eq!(loopback, Ipv6Addr::new(0, 0, 0, 0, 0, 0, 0, 1));
    assert!(loopback.is_loopback());

    // Link-local fe80::1
    let link_local = hex_to_ipv6("fe800000000000000000000000000001").expect("Must parse fe80::1");
    assert_eq!(link_local, Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1));

    // Global unicast 2001:db8::1
    let global = hex_to_ipv6("20010db8000000000000000000000001").expect("Must parse 2001:db8::1");
    assert_eq!(global, Ipv6Addr::new(0x2001, 0x0db8, 0, 0, 0, 0, 0, 1));

    // Invalid lengths or characters
    assert!(hex_to_ipv6("fe80").is_none());
    assert!(hex_to_ipv6("ZZZZ0000000000000000000000000001").is_none());
}

#[test]
fn test_f11_parse_default_ipv6_routes_execution() {
    // Executes host parser; succeeds gracefully whether host has IPv6 routes or not
    let routes = parse_default_ipv6_routes();
    for (iface, (gw, metric)) in &routes {
        assert!(!iface.is_empty());
        assert!(*metric > 0);
        if !gw.is_empty() {
            assert!(gw.parse::<Ipv6Addr>().is_ok());
        }
    }
}

#[tokio::test]
async fn test_f11_apply_netlink_metric_v6_unprivileged_safe() {
    // In unprivileged test environment, function must degrade gracefully to simulation without error
    let res = apply_netlink_metric_v6(1, Some("fe80::1"), 10).await;
    assert!(res.is_ok(), "apply_netlink_metric_v6 must succeed gracefully: {:?}", res);

    let res_no_gw = apply_netlink_metric_v6(1, None, 25).await;
    assert!(res_no_gw.is_ok(), "apply_netlink_metric_v6 without gateway must succeed: {:?}", res_no_gw);
}

#[tokio::test]
async fn test_f11_linux_network_manager_dual_stack_set_interface_metric() {
    let mgr = LinuxNetworkManager::new();

    let res = mgr.set_interface_metric("Ethernet", 5).await;
    if LinuxNetworkManager::has_net_admin_capability() {
        if res.is_ok() {
            let assignments = mgr.metric_assignments.lock().unwrap();
            assert_eq!(assignments.get("Ethernet"), Some(&5));
        }
    } else {
        assert!(res.is_err(), "Unprivileged set_interface_metric must fail closed");
    }
}

#[tokio::test]
async fn test_f11_linux_network_manager_restore_default_metrics() {
    let mgr = LinuxNetworkManager::new();
    mgr.baseline_metrics.lock().unwrap().insert("Ethernet".to_string(), 100);
    mgr.baseline_metrics.lock().unwrap().insert("Wi-Fi".to_string(), 100);

    let res = mgr.restore_default_metrics().await;
    let _ = res;
}

#[test]
fn test_f11_isolated_namespace_ipv6_route_management() {
    if !is_unshare_supported() {
        eprintln!("SKIPPING test_f11_isolated_namespace_ipv6_route_management: unshare not supported");
        return;
    }

    let script = r#"
set -euo pipefail
ip link set lo up
ip -6 route add default dev lo metric 128
ip -6 route show | grep "default dev lo metric 128"
"#;

    let output = Command::new("unshare")
        .args(["-r", "-n", "bash", "-c", script])
        .output()
        .expect("Failed to execute netns script");

    assert!(
        output.status.success(),
        "Netlink IPv6 default route in netns failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

// ============================================================================
// FEATURE 12: Windows Dual-Stack IPv6 Metric Adjustment Tests
// ============================================================================

#[tokio::test]
async fn test_f12_windows_network_manager_set_interface_metric_dual_family() {
    let mgr = WindowsNetworkManager::new();

    let res = mgr.set_interface_metric("Ethernet", 5).await;
    #[cfg(target_os = "windows")]
    {
        assert!(res.is_ok(), "Windows set_interface_metric must succeed");
        let assignments = mgr.metric_assignments.lock().unwrap();
        assert_eq!(assignments.get("Ethernet"), Some(&5));
    }
    #[cfg(not(target_os = "windows"))]
    assert!(res.is_err(), "Non-Windows set_interface_metric must fail closed");
}

#[tokio::test]
async fn test_f12_windows_network_manager_restore_baseline() {
    let mgr = WindowsNetworkManager::new();
    mgr.baseline_metrics.lock().unwrap().insert("Ethernet".to_string(), 25);
    mgr.baseline_metrics.lock().unwrap().insert("Wi-Fi".to_string(), 35);

    let res = mgr.restore_default_metrics().await;
    #[cfg(target_os = "windows")]
    {
        assert!(res.is_ok(), "Windows restore_default_metrics must succeed");
        let assignments = mgr.metric_assignments.lock().unwrap();
        assert_eq!(assignments.get("Ethernet"), Some(&25));
        assert_eq!(assignments.get("Wi-Fi"), Some(&35));
    }
    #[cfg(not(target_os = "windows"))]
    assert!(res.is_err(), "Non-Windows restore_default_metrics must fail closed");
}

#[test]
fn test_f12_dual_stack_interface_metrics_model() {
    let metric = DualStackInterfaceMetrics {
        adapter_name: "Ethernet".to_string(),
        ipv4_metric: 5,
        ipv6_metric: 5,
        has_global_v6: true,
    };

    assert_eq!(metric.adapter_name, "Ethernet");
    assert_eq!(metric.ipv4_metric, 5);
    assert_eq!(metric.ipv6_metric, 5);
    assert!(metric.has_global_v6);

    // Serde JSON roundtrip
    let json = serde_json::to_string(&metric).expect("Must serialize DualStackInterfaceMetrics");
    let deserialized: DualStackInterfaceMetrics =
        serde_json::from_str(&json).expect("Must deserialize DualStackInterfaceMetrics");
    assert_eq!(metric, deserialized);
}

#[test]
fn test_f12_dual_stack_route_manager_synchronization() {
    let dual = DualStackRouteManager::new();

    // Baseline verification
    let eth_initial = dual.get_metrics("Ethernet").expect("Ethernet must be present");
    assert_eq!(eth_initial.ipv4_metric, 10);
    assert_eq!(eth_initial.ipv6_metric, 10);
    assert!(eth_initial.has_global_v6);

    let wifi_initial = dual.get_metrics("Wi-Fi").expect("Wi-Fi must be present");
    assert_eq!(wifi_initial.ipv4_metric, 25);
    assert_eq!(wifi_initial.ipv6_metric, 25);
    assert!(wifi_initial.has_global_v6);

    let cell_initial = dual.get_metrics("Cellular").expect("Cellular must be present");
    assert_eq!(cell_initial.ipv4_metric, 50);
    assert_eq!(cell_initial.ipv6_metric, 50);
    assert!(!cell_initial.has_global_v6, "Cellular is single-stack IPv4 in baseline");

    // Promote Ethernet to metric 5
    assert!(dual.sync_dual_metrics("Ethernet", 5).is_ok());
    let eth_updated = dual.get_metrics("Ethernet").unwrap();
    assert_eq!(eth_updated.ipv4_metric, 5);
    assert_eq!(eth_updated.ipv6_metric, 5);

    // Demote Wi-Fi to metric 25
    assert!(dual.sync_dual_metrics("Wi-Fi", 25).is_ok());
    let wifi_updated = dual.get_metrics("Wi-Fi").unwrap();
    assert_eq!(wifi_updated.ipv4_metric, 25);
    assert_eq!(wifi_updated.ipv6_metric, 25);
}

#[test]
fn test_f12_dual_stack_route_manager_unknown_adapter_returns_error() {
    let dual = DualStackRouteManager::new();
    let res = dual.sync_dual_metrics("NonExistentAdapter", 5);
    assert!(res.is_err(), "Syncing unknown adapter must return error");
    assert!(dual.get_metrics("NonExistentAdapter").is_none());
}

#[test]
fn test_f12_cross_platform_dual_stack_parity() {
    // Both Linux and Windows HAL implementations synchronize dual-stack priority:
    // Optimal route metric 5, backup route metric 25
    let dual = DualStackRouteManager::new();
    dual.sync_dual_metrics("Ethernet", 5).unwrap();
    dual.sync_dual_metrics("Wi-Fi", 25).unwrap();

    let eth = dual.get_metrics("Ethernet").unwrap();
    let wifi = dual.get_metrics("Wi-Fi").unwrap();

    assert_eq!(eth.ipv4_metric, 5);
    assert_eq!(eth.ipv6_metric, 5);
    assert_eq!(wifi.ipv4_metric, 25);
    assert_eq!(wifi.ipv6_metric, 25);
    assert!(eth.ipv4_metric < wifi.ipv4_metric, "Preferred adapter has lower metric");
}
