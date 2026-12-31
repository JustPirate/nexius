//! Phase 2 Tier 5 Adversarial Coverage Hardening Tests for Milestone 15

use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::time::{Duration, Instant};

use nexus_net_lib::engine::route_optimizer::AutoRoutingDaemon;
use nexus_net_lib::engine::socket_inspector::SocketInspector;
use nexus_net_lib::hal::linux::{
    add_policy_routing_rule, build_nftables_script, build_policy_routing_nftables_script,
    configure_policy_routing_table, delete_policy_routing_rule, flush_policy_routing_table,
    hex_to_ipv6, parse_ipv6_route_line,
};
use nexus_net_lib::hal::windows::{
    add_policy_routing_rule as win_add_rule,
    configure_policy_routing_table as win_configure_table,
    flush_policy_routing_table as win_flush_table,
    resolve_canonical_executable_path as win_resolve_path,
};

#[tokio::test]
async fn test_adv_socket_inspector_fuzzing_and_boundary_rejection() {
    // 1. Fuzzing parse_hex_v4_endpoint
    let malformed_v4_inputs = [
        "", "   ", "0189A8C0", "0189A8C0:", ":0050", "0189A8C0:0050:EXTRA",
        "GGGGGGGG:0050", "0189A8C0:ZZZZ", "-189A8C0:0050", "0189A8C0:-050",
        "0189A8C:0050", "0189A8C00:0050", "0189A8C0:050", "0189A8C0:00050",
    ];
    for input in malformed_v4_inputs {
        assert!(SocketInspector::parse_hex_v4_endpoint(input).is_err());
    }

    // 2. Fuzzing parse_hex_v6_endpoint
    let malformed_v6_inputs = [
        "", "00000000000000000000000000000000", "00000000000000000000000000000000:",
        "0000000000000000000000000000000:0050", "000000000000000000000000000000000:0050",
        "ZZZZZZZZ000000000000000000000000:0050", "00000000000000000000000000000000:ZZZZ",
    ];
    for input in malformed_v6_inputs {
        assert!(SocketInspector::parse_hex_v6_endpoint(input).is_err());
    }

    // 3. Boundary IP validation checks
    let invalid_endpoints = [
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(0, 0, 0, 0), 0)),
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(0, 0, 0, 0), 80)),
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), 8080)),
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(127, 255, 255, 254), 53)),
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(255, 255, 255, 255), 65535)),
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(224, 0, 0, 1), 5000)),
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 1900)),
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(169, 254, 1, 1), 80)),
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 1), 0)),
        SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, 80, 0, 0)),
        SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::LOCALHOST, 80, 0, 0)),
        SocketAddr::V6(SocketAddrV6::new("ff02::1".parse().unwrap(), 80, 0, 0)),
    ];
    for ep in invalid_endpoints {
        assert!(!SocketInspector::is_valid_remote_endpoint(&ep));
    }

    // 4. Valid remote game endpoints
    let valid_endpoints = [
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 130, 45), 51234)), // Riot
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(155, 133, 248, 50), 27015)),  // Valve
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(137, 221, 106, 104), 1119)),  // Blizzard
    ];
    for ep in valid_endpoints {
        assert!(SocketInspector::is_valid_remote_endpoint(&ep));
    }
}

#[tokio::test]
async fn test_adv_hysteresis_state_machine_adversarial_stress() {
    let base_time = Instant::now();
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);
    daemon.set_link_carrier("Cellular", true);

    // 1. 1000 Rapid advantage flips (every 50ms)
    let mut scores = HashMap::new();
    for i in 0..1000 {
        let t = base_time + Duration::from_millis(i * 50);
        match i % 3 {
            0 => {
                scores.insert("Ethernet".to_string(), 50);
                scores.insert("Wi-Fi".to_string(), 90);
                scores.insert("Cellular".to_string(), 60);
            }
            1 => {
                scores.insert("Ethernet".to_string(), 50);
                scores.insert("Wi-Fi".to_string(), 60);
                scores.insert("Cellular".to_string(), 90);
            }
            _ => {
                scores.insert("Ethernet".to_string(), 85);
                scores.insert("Wi-Fi".to_string(), 60);
                scores.insert("Cellular".to_string(), 60);
            }
        }
        assert!(daemon.evaluate_switch(t, &scores).is_none());
    }
    assert_eq!(daemon.active_adapter, "Ethernet");

    // 2. Exact 15.0% threshold transition at 5.0s
    let mut fresh_daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    fresh_daemon.set_link_carrier("Ethernet", true);
    fresh_daemon.set_link_carrier("Wi-Fi", true);

    let mut th_scores = HashMap::new();
    th_scores.insert("Ethernet".to_string(), 60);
    th_scores.insert("Wi-Fi".to_string(), 75);

    let start_t = Instant::now();
    assert!(fresh_daemon.evaluate_switch(start_t, &th_scores).is_none());
    assert!(fresh_daemon.evaluate_switch(start_t + Duration::from_millis(4900), &th_scores).is_none());
    let sw = fresh_daemon.evaluate_switch(start_t + Duration::from_millis(5000), &th_scores);
    assert!(sw.is_some());
    assert_eq!(fresh_daemon.active_adapter, "Wi-Fi");

    // 3. Cooldown suppression
    th_scores.insert("Wi-Fi".to_string(), 20);
    th_scores.insert("Ethernet".to_string(), 100);
    for sec in 1..=14 {
        assert!(fresh_daemon.evaluate_switch(start_t + Duration::from_millis(5000) + Duration::from_secs(sec), &th_scores).is_none());
    }
}

#[tokio::test]
async fn test_adv_session_preservation_and_emergency_failover() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);
    daemon.set_gaming_session(true);

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 50);
    scores.insert("Wi-Fi".to_string(), 90);

    let now = Instant::now();
    daemon.evaluate_switch(now, &scores);
    let sw = daemon.evaluate_switch(now + Duration::from_secs(6), &scores);
    assert!(sw.is_none());
    assert_eq!(daemon.active_adapter, "Ethernet");
    assert!(daemon.pending_deferred_switch.is_some());

    // Link carrier dies mid-match on Ethernet!
    daemon.set_link_carrier("Ethernet", false);
    let failover = daemon.evaluate_switch(now + Duration::from_secs(7), &scores);
    assert!(failover.is_some());
    let (old, new_ad, reason) = failover.unwrap();
    assert_eq!(old, "Ethernet");
    assert_eq!(new_ad, "Wi-Fi");
    assert!(reason.contains("Carrier loss detected"));
}

#[tokio::test]
async fn test_adv_ipv6_route_parsing_and_metric_extremes() {
    let lines = [
        ("00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe8000000000000002155dfffe123456 00000000 00000001 00000000 00000001 eth0", 0u32),
        ("00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe8000000000000002155dfffe123456 00000400 00000001 00000000 00000001 eth0", 1024u32),
        ("00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe8000000000000002155dfffe123456 FFFFFFFF 00000001 00000000 00000001 eth0", u32::MAX),
    ];
    for (line, expected_metric) in lines {
        let parsed = parse_ipv6_route_line(line).expect("Must parse valid metric line");
        assert_eq!(parsed.metric, expected_metric);
    }

    let reject_line = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 00000400 00000001 00000000 00000201 eth0";
    let parsed_rej = parse_ipv6_route_line(reject_line).expect("Must parse reject line");
    assert!((parsed_rej.flags & 0x0200) != 0);

    assert_eq!(hex_to_ipv6(""), None);
    assert_eq!(hex_to_ipv6("fe80"), None);
    assert_eq!(hex_to_ipv6("fe8000000000000002155dfffe123456"), Some("fe80::215:5dff:fe12:3456".parse().unwrap()));
}

#[tokio::test]
async fn test_adv_policy_routing_and_nftables_template_hardening() {
    assert!(configure_policy_routing_table(1, "invalid_ip", 100).await.is_err());
    assert!(configure_policy_routing_table(1, "", 100).await.is_err());
    assert!(configure_policy_routing_table(1, "256.0.0.1", 100).await.is_err());

    assert!(configure_policy_routing_table(1, "192.168.1.1", 100).await.is_ok());
    assert!(add_policy_routing_rule(0x1, 100, 100).await.is_ok());
    assert!(delete_policy_routing_rule(0x1, 100, 100).await.is_ok());
    assert!(flush_policy_routing_table(100).await.is_ok());

    let policy_nft = build_policy_routing_nftables_script("game_cgroup", 0x1);
    assert!(policy_nft.contains("table inet nexus_policy"));
    assert!(policy_nft.contains("priority -150;"));
    assert!(policy_nft.contains("socket cgroupv2 level 1 \"game_cgroup\""));
    assert!(policy_nft.contains("meta mark set 0x1;"));

    let lockdown_nft = build_nftables_script(Some("wlp2s0"), &["cs2.exe".to_string()], None);
    assert!(lockdown_nft.contains("table inet nexus_lockdown"));
    assert!(lockdown_nft.contains("priority -150; policy drop;"));
    assert!(lockdown_nft.contains("oif \"lo\" accept"));
    assert!(lockdown_nft.contains("udp dport 53 accept"));
}

#[tokio::test]
async fn test_adv_cross_platform_wfp_and_netlink_parity() {
    assert!(win_configure_table(1, "192.168.1.1", 100).await.is_ok());
    assert!(win_add_rule(0x1, 100, 100).await.is_ok());
    assert!(win_flush_table(100).await.is_ok());

    let _ = win_resolve_path("cs2.exe");
    let _ = win_resolve_path("VALORANT.exe");
}
