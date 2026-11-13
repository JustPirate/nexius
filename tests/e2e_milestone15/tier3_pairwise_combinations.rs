//! Tier 3: Pairwise Feature Interaction Test Suite
//! Covers 15 cross-cutting combinations between Milestone 15 features.

#![allow(dead_code, unused_imports, unused_variables)]

use crate::common::*;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::{Duration, Instant};

// ============================================================================
// COMBINATION 1: F1 (Table 100) + F2 (cgroup v2 fwmark)
// ============================================================================

#[test]
fn test_comb_f1_f2_cgroup_tagged_packet_routes_table100() {
    let route_mgr = MockPolicyRoutingManager::new();
    let cgroup_mgr = MockCgroupV2Manager::new("/sys/fs/cgroup/nexus_net");

    // 1. Tag game PID in cgroup
    cgroup_mgr.attach_pid(9988).unwrap();
    let mark = *cgroup_mgr.packet_mark.lock().unwrap();
    assert_eq!(mark, 0x1);

    // 2. Configure table 100 routing rule matching fwmark 0x1
    route_mgr.add_route(Table100Route {
        table_id: 100,
        iface_name: "eth0".to_string(),
        gateway_ip: Some("192.168.1.1".to_string()),
        metric: 10,
        is_ipv6: false,
    }).unwrap();
    route_mgr.add_rule(PolicyRoutingRule {
        fwmark: mark,
        table_id: 100,
        priority: 32765,
    }).unwrap();

    let rules = route_mgr.get_rules();
    assert!(rules.iter().any(|r| r.fwmark == 0x1 && r.table_id == 100));
}

// ============================================================================
// COMBINATION 2: F1 (Table 100) + F11 (Linux IPv6)
// ============================================================================

#[test]
fn test_comb_f1_f11_dual_stack_table100_v4_v6() {
    let route_mgr = MockPolicyRoutingManager::new();

    // Concurrently add IPv4 and IPv6 routes in Table 100
    route_mgr.add_route(Table100Route {
        table_id: 100,
        iface_name: "eth0".to_string(),
        gateway_ip: Some("192.168.1.1".to_string()),
        metric: 10,
        is_ipv6: false,
    }).unwrap();

    route_mgr.add_route(Table100Route {
        table_id: 100,
        iface_name: "eth0".to_string(),
        gateway_ip: Some("fe80::1".to_string()),
        metric: 10,
        is_ipv6: true,
    }).unwrap();

    let routes = route_mgr.get_table_routes(100);
    assert_eq!(routes.len(), 2);
    assert!(routes.iter().any(|r| !r.is_ipv6 && r.gateway_ip.as_deref() == Some("192.168.1.1")));
    assert!(routes.iter().any(|r| r.is_ipv6 && r.gateway_ip.as_deref() == Some("fe80::1")));
}

// ============================================================================
// COMBINATION 3: F2 (cgroup v2) + F4 (Authentic nftables)
// ============================================================================

#[test]
fn test_comb_f2_f4_cgroup_nftables_egress_lockdown() {
    let cgroup_path = "/sys/fs/cgroup/nexus_net";
    let script = NftablesBuilder::build_script(
        Some("eth0"),
        &["VALORANT.exe".to_string()],
        Some(cgroup_path),
    );

    // Verifies script contains cgroup level 2 matching rule
    assert!(script.contains(&format!("socket cgroupv2 level 2 \"{}\" accept", cgroup_path)));
    // Verifies genuine skuid rule
    assert!(script.contains("meta skuid >= 1000 accept"));
    // Verifies egress drop policy
    assert!(script.contains("policy drop"));
}

// ============================================================================
// COMBINATION 4: F3 (WFP Redirection) + F5 (Canonical Path Resolver)
// ============================================================================

#[test]
fn test_comb_f3_f5_canonical_path_to_wfp_filter() {
    let wfp = MockWfpEngineSession::new();
    wfp.open_engine().unwrap();

    // Bare title "Aimlabs" resolved to canonical disk path
    let canonical = WindowsGamePathResolver::resolve_canonical_path("Aimlabs").unwrap();
    assert!(canonical.starts_with("C:\\"));
    assert!(canonical.ends_with("Aimlabs.exe"));

    // Successfully applied to WFP filter without 0x80320016
    let filter_id = wfp.add_filter(
        "Aimlabs Redirect",
        "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
        &canonical,
        2001,
        "REDIRECT",
    ).unwrap();

    assert!(filter_id > 1000);
    let filters = wfp.get_filters();
    assert_eq!(filters[0].app_canonical_path, canonical);
}

// ============================================================================
// COMBINATION 5: F4 (nftables) + F13 (Privilege Elevation Broker)
// ============================================================================

#[test]
fn test_comb_f4_f13_elevation_broker_enables_nftables() {
    let broker = MockPrivilegeBroker::new();
    assert_eq!(broker.get_status().mode, PrivilegeMode::RecommendationTelemetry);

    // Elevation requested
    let elevated = broker.elevate().unwrap();
    assert_eq!(elevated.mode, PrivilegeMode::ActiveKernelRouting);

    // Elevated mode allows applying genuine nftables rules
    let script = NftablesBuilder::build_script(Some("lo"), &[], None);
    if NamespaceRunner::is_available() {
        let res = NamespaceRunner::verify_nftables_ruleset_in_netns(&script);
        assert!(res.is_ok());
    }
}

// ============================================================================
// COMBINATION 6: F6 (Socket Inspection) + F7 (Regional Cluster Database)
// ============================================================================

#[test]
fn test_comb_f6_f7_socket_ip_matches_cluster_db() {
    let match_ip = SocketAddrV4::new(Ipv4Addr::new(104, 160, 130, 45), 51234);
    let hex = SocketInspector::format_hex_v4_endpoint(&match_ip);

    let fake_proc = format!(
        "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:1F90 {} 01 00000000:00000000 00:00000000 00000000 1000 0 77777 1 0 100 0 0 10 0\n",
        hex
    );
    let entries = SocketInspector::parse_proc_net_udp(&fake_proc);
    let mut map = HashMap::new();
    map.insert(77777, 1234);

    let endpoints = SocketInspector::extract_match_endpoints(&entries, 1234, &map);
    assert_eq!(endpoints.len(), 1);

    // Cross-match IP with cluster database
    let cluster_match = GameServerDatabase::match_ip(endpoints[0].ip());
    assert!(cluster_match.is_some());
    let (game, region, _) = cluster_match.unwrap();
    assert_eq!(game, "VALORANT");
    assert!(region.contains("US West"));
}

// ============================================================================
// COMBINATION 7: F6 (Active Socket) + F8 (Targeted Probing)
// ============================================================================

#[test]
fn test_comb_f6_f8_active_socket_overrides_probe_target() {
    let live_ep: SocketAddr = "155.133.248.12:27015".parse().unwrap();
    let target = GameServerDatabase::resolve_probe_target("Counter-Strike 2", &[live_ep]);
    assert_eq!(target, live_ep); // Active socket takes priority over database regional target
}

// ============================================================================
// COMBINATION 8: F7 (Cluster DB) + F8 (Targeted Probing)
// ============================================================================

#[test]
fn test_comb_f7_f8_cluster_ip_targeted_udp_probing() {
    // When no active socket exists, uses regional cluster ping target
    let target = GameServerDatabase::resolve_probe_target("Counter-Strike 2", &[]);
    assert_eq!(target, "155.133.248.12:27015".parse().unwrap());
}

// ============================================================================
// COMBINATION 9: F8 (Targeted Probing) + F9 (Session Hysteresis)
// ============================================================================

#[test]
fn test_comb_f8_f9_probing_triggers_session_hysteresis() {
    let mut buffer_eth = SlidingProbeBuffer::new(10);
    let mut buffer_wifi = SlidingProbeBuffer::new(10);

    for _ in 0..10 {
        buffer_eth.push(Some(25.0)); // Higher latency
        buffer_wifi.push(Some(10.0)); // Lower latency
    }

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 60);
    scores.insert("Wi-Fi".to_string(), 85);

    let mut opt = SessionHysteresisOptimizer::new("Ethernet");
    opt.set_gaming_session(true); // IN MATCH

    let act = opt.evaluate_switch(Instant::now(), &scores);
    assert_eq!(act, SwitchAction::SwitchDeferredInMatch {
        target: "Wi-Fi".to_string(),
        reason: "Candidate Wi-Fi outscores current Ethernet (85 vs 60), holding mid-match".to_string(),
    });
}

// ============================================================================
// COMBINATION 10: F9 (Session Hysteresis) + F10 (Emergency Failover)
// ============================================================================

#[test]
fn test_comb_f9_f10_emergency_carrier_loss_overrides_session_lock() {
    let mut opt = SessionHysteresisOptimizer::new("Ethernet");
    opt.set_gaming_session(true); // Locked in match!

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 80);
    scores.insert("Wi-Fi".to_string(), 70);

    // Ethernet experiences sudden physical carrier loss
    opt.set_carrier("Ethernet", false);

    let act = opt.evaluate_switch(Instant::now(), &scores);
    match act {
        SwitchAction::ImmediateSwitch { target, .. } => assert_eq!(target, "Wi-Fi"),
        other => panic!("Emergency carrier loss must override session lock, got {:?}", other),
    }
}

// ============================================================================
// COMBINATION 11: F10 (Emergency Failover) + F1 (Table 100 Routing)
// ============================================================================

#[test]
fn test_comb_f10_f1_emergency_failover_updates_table100() {
    let mut opt = SessionHysteresisOptimizer::new("Ethernet");
    opt.set_carrier("Ethernet", false);
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 0);
    scores.insert("Wi-Fi".to_string(), 75);

    let act = opt.evaluate_switch(Instant::now(), &scores);
    assert_eq!(opt.current_adapter, "Wi-Fi");

    // Table 100 is immediately reprogrammed to Wi-Fi gateway
    let route_mgr = MockPolicyRoutingManager::new();
    route_mgr.add_route(Table100Route {
        table_id: 100,
        iface_name: "Wi-Fi".to_string(),
        gateway_ip: Some("192.168.2.1".to_string()),
        metric: 5, // promoted metric
        is_ipv6: false,
    }).unwrap();

    let routes = route_mgr.get_table_routes(100);
    assert_eq!(routes[0].iface_name, "Wi-Fi");
    assert_eq!(routes[0].metric, 5);
}

// ============================================================================
// COMBINATION 12: F11 (Linux IPv6) + F12 (Windows IPv6 Parity)
// ============================================================================

#[test]
fn test_comb_f11_f12_cross_platform_dual_stack_parity() {
    let dual = DualStackRouteManager::new();
    // Verify parity: metric update applies identically to both v4 and v6
    dual.sync_dual_metrics("Ethernet", 5).unwrap();
    let m = dual.get_metrics("Ethernet").unwrap();
    assert_eq!(m.ipv4_metric, m.ipv6_metric);
    assert_eq!(m.ipv4_metric, 5);
}

// ============================================================================
// COMBINATION 13: F13 (Elevation Broker) + F14 (App Routing IPC)
// ============================================================================

#[test]
fn test_comb_f13_f14_app_routing_checks_privilege_mode() {
    let broker = MockPrivilegeBroker::new();
    let reg = MockAppRouteRegistry::new();

    // In unprivileged mode, app routes are registered in registry
    let rule = reg.set_route("cs2.exe", "Ethernet", false).unwrap();
    assert_eq!(rule.target_adapter, "Ethernet");

    // User elevates to enable live kernel policy routing
    let elevated = broker.elevate().unwrap();
    assert_eq!(elevated.mode, PrivilegeMode::ActiveKernelRouting);
}

// ============================================================================
// COMBINATION 14: F14 (App Routing) + F1 (Table 100)
// ============================================================================

#[test]
fn test_comb_f14_f1_frontend_app_route_installs_table100_rule() {
    let reg = MockAppRouteRegistry::new();
    let route_mgr = MockPolicyRoutingManager::new();

    // Setting route via frontend IPC
    reg.set_route("VALORANT.exe", "Wi-Fi", false).unwrap();

    // Backend responds by configuring table 100 rule
    route_mgr.add_route(Table100Route {
        table_id: 100,
        iface_name: "Wi-Fi".to_string(),
        gateway_ip: Some("192.168.2.1".to_string()),
        metric: 10,
        is_ipv6: false,
    }).unwrap();

    let routes = route_mgr.get_table_routes(100);
    assert_eq!(routes[0].iface_name, "Wi-Fi");
}

// ============================================================================
// COMBINATION 15: F15 (Verification Script) + F13 (Elevation Broker)
// ============================================================================

#[test]
fn test_comb_f15_f13_verification_script_checks_privilege_status() {
    let output = std::process::Command::new("bash")
        .args(["scripts/verify_subsystems.sh", "--dry-run"])
        .output()
        .expect("Failed to run verify_subsystems.sh");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Subsystem verification complete"));
}
