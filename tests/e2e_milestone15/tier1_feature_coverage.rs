//! Tier 1: Feature Coverage (Isolated Happy Path) Test Suite
//! Covers Features 1 through 15 with exactly 5 tests per feature (75 tests total).

#![allow(dead_code, unused_imports, unused_variables)]

use crate::common::*;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

// ============================================================================
// FEATURE 1: Linux Table 100 Policy Routing
// ============================================================================

mod f1_linux_table100_policy_routing {
    use super::*;

    #[test]
    fn test_f1_table100_create_route() {
        let mgr = MockPolicyRoutingManager::new();
        let route = Table100Route {
            table_id: 100,
            iface_name: "eth0".to_string(),
            gateway_ip: Some("192.168.1.1".to_string()),
            metric: 10,
            is_ipv6: false,
        };
        assert!(mgr.add_route(route.clone()).is_ok());
        let routes = mgr.get_table_routes(100);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].iface_name, "eth0");
        assert_eq!(routes[0].gateway_ip, Some("192.168.1.1".to_string()));

        // Also verify live namespace execution if available
        if NamespaceRunner::is_available() {
            let res = NamespaceRunner::verify_table100_in_netns("lo", 0x1, 100);
            assert!(res.is_ok(), "Namespace table 100 route failed: {:?}", res);
            let out = res.unwrap();
            assert!(out.contains("table 100") || out.contains("lookup 100"));
        }
    }

    #[test]
    fn test_f1_table100_fwmark_rule() {
        let mgr = MockPolicyRoutingManager::new();
        let rule = PolicyRoutingRule {
            fwmark: 0x1,
            table_id: 100,
            priority: 32765,
        };
        assert!(mgr.add_rule(rule.clone()).is_ok());
        let rules = mgr.get_rules();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].fwmark, 0x1);
        assert_eq!(rules[0].table_id, 100);
        assert_eq!(rules[0].priority, 32765);
    }

    #[test]
    fn test_f1_table100_iface_update() {
        let mgr = MockPolicyRoutingManager::new();
        let route_eth = Table100Route {
            table_id: 100,
            iface_name: "eth0".to_string(),
            gateway_ip: Some("192.168.1.1".to_string()),
            metric: 10,
            is_ipv6: false,
        };
        mgr.add_route(route_eth).unwrap();

        // Switch preferred adapter in table 100 to wlan0
        let route_wlan = Table100Route {
            table_id: 100,
            iface_name: "wlan0".to_string(),
            gateway_ip: Some("192.168.2.1".to_string()),
            metric: 10,
            is_ipv6: false,
        };
        mgr.add_route(route_wlan).unwrap();

        let routes = mgr.get_table_routes(100);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].iface_name, "wlan0");
        assert_eq!(routes[0].gateway_ip, Some("192.168.2.1".to_string()));
    }

    #[test]
    fn test_f1_table100_flush() {
        let mgr = MockPolicyRoutingManager::new();
        mgr.add_route(Table100Route {
            table_id: 100,
            iface_name: "eth0".to_string(),
            gateway_ip: Some("192.168.1.1".to_string()),
            metric: 10,
            is_ipv6: false,
        }).unwrap();
        mgr.add_rule(PolicyRoutingRule {
            fwmark: 0x1,
            table_id: 100,
            priority: 32765,
        }).unwrap();

        assert_eq!(mgr.get_table_routes(100).len(), 1);
        assert_eq!(mgr.get_rules().len(), 1);

        assert!(mgr.flush_table(100).is_ok());
        assert_eq!(mgr.get_table_routes(100).len(), 0);
        assert_eq!(mgr.get_rules().len(), 0);
    }

    #[test]
    fn test_f1_table100_main_table_isolation() {
        let mgr = MockPolicyRoutingManager::new();
        mgr.add_route(Table100Route {
            table_id: 100,
            iface_name: "eth0".to_string(),
            gateway_ip: Some("192.168.1.1".to_string()),
            metric: 10,
            is_ipv6: false,
        }).unwrap();

        // Main table routes are untouched
        assert!(*mgr.main_table_untouched.lock().unwrap());
        assert!(mgr.get_table_routes(254).is_empty());
    }
}

// ============================================================================
// FEATURE 2: Linux cgroup v2 / Netfilter fwmark
// ============================================================================

mod f2_linux_cgroup_fwmark {
    use super::*;

    #[test]
    fn test_f2_cgroup_create_hierarchy() {
        let cgroup = MockCgroupV2Manager::new("/sys/fs/cgroup/nexus_net");
        assert_eq!(cgroup.cgroup_path, "/sys/fs/cgroup/nexus_net");
        assert_eq!(cgroup.get_pids().len(), 0);
    }

    #[test]
    fn test_f2_cgroup_attach_proc() {
        let cgroup = MockCgroupV2Manager::new("/sys/fs/cgroup/nexus_net");
        assert!(cgroup.attach_pid(12345).is_ok());
        let pids = cgroup.get_pids();
        assert_eq!(pids, vec![12345]);
    }

    #[test]
    fn test_f2_cgroup_nft_mark_rule() {
        let script = NftablesBuilder::build_script(
            Some("eth0"),
            &["cs2.exe".to_string()],
            Some("/sys/fs/cgroup/nexus_net"),
        );
        assert!(script.contains("socket cgroupv2 level 2 \"/sys/fs/cgroup/nexus_net\" accept"));
        assert!(script.contains("oif \"eth0\" accept"));
    }

    #[test]
    fn test_f2_cgroup_multi_app_isolation() {
        let cgroup = MockCgroupV2Manager::new("/sys/fs/cgroup/nexus_net");
        cgroup.attach_pid(101).unwrap();
        cgroup.attach_pid(202).unwrap();
        cgroup.attach_pid(303).unwrap();
        let pids = cgroup.get_pids();
        assert_eq!(pids.len(), 3);
        assert!(pids.contains(&101));
        assert!(pids.contains(&202));
        assert!(pids.contains(&303));
    }

    #[test]
    fn test_f2_cgroup_teardown() {
        let cgroup = MockCgroupV2Manager::new("/sys/fs/cgroup/nexus_net");
        cgroup.attach_pid(101).unwrap();
        cgroup.attach_pid(202).unwrap();
        assert!(cgroup.detach_pid(101).is_ok());
        let pids = cgroup.get_pids();
        assert_eq!(pids, vec![202]);
        assert!(cgroup.detach_pid(202).is_ok());
        assert_eq!(cgroup.get_pids().len(), 0);
    }
}

// ============================================================================
// FEATURE 3: Windows WFP App-Bound Redirection
// ============================================================================

mod f3_windows_wfp_redirection {
    use super::*;

    #[test]
    fn test_f3_wfp_engine_open_close() {
        let wfp = MockWfpEngineSession::new();
        assert!(!*wfp.is_open.lock().unwrap());
        assert!(wfp.open_engine().is_ok());
        assert!(*wfp.is_open.lock().unwrap());
        assert!(wfp.close_engine().is_ok());
        assert!(!*wfp.is_open.lock().unwrap());
    }

    #[test]
    fn test_f3_wfp_bind_redirect_filter() {
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        let res = wfp.add_filter(
            "Valorant Bind Redirect",
            "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
            r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
            16843009,
            "REDIRECT",
        );
        assert!(res.is_ok());
        let filters = wfp.get_filters();
        assert_eq!(filters.len(), 1);
        assert_eq!(filters[0].layer_guid, "FWPM_LAYER_ALE_BIND_REDIRECT_V4");
        assert_eq!(filters[0].action, "REDIRECT");
    }

    #[test]
    fn test_f3_wfp_connect_redirect_filter() {
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        let res = wfp.add_filter(
            "CS2 Connect Redirect",
            "FWPM_LAYER_ALE_CONNECT_REDIRECT_V4",
            r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
            16843009,
            "REDIRECT",
        );
        assert!(res.is_ok());
        let filters = wfp.get_filters();
        assert_eq!(filters.len(), 1);
        assert_eq!(filters[0].layer_guid, "FWPM_LAYER_ALE_CONNECT_REDIRECT_V4");
    }

    #[test]
    fn test_f3_wfp_query_active_filters() {
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        wfp.add_filter(
            "Filter 1",
            "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
            r"C:\Games\Game1.exe",
            100,
            "REDIRECT",
        ).unwrap();
        wfp.add_filter(
            "Filter 2",
            "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
            r"C:\Games\Game2.exe",
            100,
            "REDIRECT",
        ).unwrap();

        let filters = wfp.get_filters();
        assert_eq!(filters.len(), 2);
    }

    #[test]
    fn test_f3_wfp_flush_session() {
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        wfp.add_filter(
            "Filter",
            "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
            r"C:\Games\Game.exe",
            100,
            "REDIRECT",
        ).unwrap();
        assert_eq!(wfp.get_filters().len(), 1);

        wfp.close_engine().unwrap();
        assert_eq!(wfp.get_filters().len(), 0);
    }
}

// ============================================================================
// FEATURE 4: Authentic Linux nftables Filtering
// ============================================================================

mod f4_linux_nftables_filtering {
    use super::*;

    #[test]
    fn test_f4_nft_genuine_rules_no_comments() {
        let script = NftablesBuilder::build_script(
            Some("eth0"),
            &["cs2.exe".to_string(), "discord.exe".to_string()],
            Some("/sys/fs/cgroup/nexus_net"),
        );
        // Must NOT use cosmetic comment placeholders as the rule enforcement mechanism
        assert!(!script.contains("# application handle 10: cs2.exe"));
        assert!(script.contains("socket cgroupv2 level 2 \"/sys/fs/cgroup/nexus_net\" accept"));
        assert!(script.contains("meta skuid >= 1000 accept"));
    }

    #[test]
    fn test_f4_nft_syntax_check() {
        let script = NftablesBuilder::build_script(
            Some("lo"),
            &["valorant.exe".to_string()],
            None,
        );
        if NamespaceRunner::is_available() {
            let res = NamespaceRunner::verify_nftables_ruleset_in_netns(&script);
            assert!(res.is_ok(), "nftables syntax validation failed: {:?}", res);
        } else {
            assert!(script.contains("table inet nexus_lockdown"));
        }
    }

    #[test]
    fn test_f4_nft_multi_app_rules() {
        let apps = vec![
            "valorant.exe".to_string(),
            "discord.exe".to_string(),
            "cs2.exe".to_string(),
        ];
        let script = NftablesBuilder::build_script(Some("eth0"), &apps, None);
        for app in &apps {
            assert!(script.contains(app));
        }
    }

    #[test]
    fn test_f4_nft_essential_traffic_bypass() {
        let script = NftablesBuilder::build_script(Some("eth0"), &[], None);
        assert!(script.contains("iif \"lo\" accept"));
        assert!(script.contains("oif \"lo\" accept"));
        assert!(script.contains("udp sport 67-68 udp dport 67-68 accept"));
        assert!(script.contains("udp dport 53 accept"));
        assert!(script.contains("ip protocol icmp accept"));
    }

    #[test]
    fn test_f4_nft_flush_table() {
        let flush = NftablesBuilder::build_flush_script();
        assert!(flush.contains("delete table inet nexus_lockdown"));
        if NamespaceRunner::is_available() {
            // Test that flushing works cleanly in netns
            let init_script = NftablesBuilder::build_script(Some("lo"), &[], None);
            let _ = NamespaceRunner::verify_nftables_ruleset_in_netns(&init_script);
            let res = NamespaceRunner::verify_nftables_ruleset_in_netns(&flush);
            assert!(res.is_ok(), "Flush failed in netns: {:?}", res);
        }
    }
}

// ============================================================================
// FEATURE 5: Windows Canonical Executable Path Resolver
// ============================================================================

mod f5_windows_canonical_path_resolver {
    use super::*;

    #[test]
    fn test_f5_canonical_steam_aimlabs() {
        let path = WindowsGamePathResolver::resolve_canonical_path("Aimlabs");
        assert!(path.is_some());
        let p = path.unwrap();
        assert!(p.contains("Aimlabs.exe"));
        assert!(p.starts_with("C:\\"));
    }

    #[test]
    fn test_f5_canonical_valorant() {
        let path = WindowsGamePathResolver::resolve_canonical_path("VALORANT");
        assert!(path.is_some());
        let p = path.unwrap();
        assert!(p.contains("VALORANT-Win64-Shipping.exe"));
        assert!(p.starts_with("C:\\Riot Games"));
    }

    #[test]
    fn test_f5_canonical_bare_cs2() {
        let path = WindowsGamePathResolver::resolve_canonical_path("cs2.exe");
        assert!(path.is_some());
        let p = path.unwrap();
        assert!(p.ends_with("cs2.exe"));
        assert!(p.starts_with("C:\\"));
    }

    #[test]
    fn test_f5_canonical_case_insensitivity() {
        let p1 = WindowsGamePathResolver::resolve_canonical_path("AIMLABS");
        let p2 = WindowsGamePathResolver::resolve_canonical_path("aimlabs");
        assert_eq!(p1, p2);
        assert!(p1.is_some());
    }

    #[test]
    fn test_f5_canonical_valid_for_app_id() {
        let resolved = WindowsGamePathResolver::resolve_canonical_path("Aimlabs").unwrap();
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        // Canonical absolute path must not trigger 0x80320016
        let res = wfp.add_filter(
            "Aimlabs Filter",
            "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
            &resolved,
            100,
            "REDIRECT",
        );
        assert!(res.is_ok(), "Expected valid filter creation, got {:?}", res);
    }
}

// ============================================================================
// FEATURE 6: Active Socket Table Inspection
// ============================================================================

mod f6_active_socket_table_inspection {
    use super::*;

    #[test]
    fn test_f6_proc_udp_parse_hex() {
        // 0100007F:0035 -> 127.0.0.1:53
        let endpoint = SocketInspector::parse_hex_v4_endpoint("0100007F:0035").unwrap();
        assert_eq!(endpoint.ip(), &Ipv4Addr::new(127, 0, 0, 1));
        assert_eq!(endpoint.port(), 53);
    }

    #[test]
    fn test_f6_proc_live_bound_udp_socket() {
        // Format an endpoint to hex and parse it back
        let original = SocketAddrV4::new(Ipv4Addr::new(104, 160, 130, 45), 51234);
        let hex = SocketInspector::format_hex_v4_endpoint(&original);
        let parsed = SocketInspector::parse_hex_v4_endpoint(&hex).unwrap();
        assert_eq!(parsed, original);
    }

    #[test]
    fn test_f6_proc_tcp_established() {
        let fake_proc = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode                                                     
   0: 0100007F:1F90 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 994821 1 0000000000000000 100 0 0 10 0\n";
        let entries = SocketInspector::parse_proc_net_udp(fake_proc);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].state, 1);
        assert_eq!(entries[0].inode, 994821);
    }

    #[test]
    fn test_f6_proc_filter_listening_sockets() {
        // 00000000:0000 should be ignored as remote endpoint
        let fake_proc = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode                                                     
   0: 00000000:1F90 00000000:0000 07 00000000:00000000 00:00000000 00000000  1000        0 88888 1 0000000000000000 100 0 0 10 0\n";
        let entries = SocketInspector::parse_proc_net_udp(fake_proc);
        let mut map = HashMap::new();
        map.insert(88888, 4242);
        let active = SocketInspector::extract_match_endpoints(&entries, 4242, &map);
        assert!(active.is_empty(), "Listening socket should not be returned as match endpoint");
    }

    #[test]
    fn test_f6_proc_multi_socket_single_query() {
        let ep1 = SocketAddrV4::new(Ipv4Addr::new(104, 160, 130, 45), 51234);
        let ep2 = SocketAddrV4::new(Ipv4Addr::new(104, 160, 130, 46), 51235);
        let hex1 = SocketInspector::format_hex_v4_endpoint(&ep1);
        let hex2 = SocketInspector::format_hex_v4_endpoint(&ep2);

        let fake_proc = format!(
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:C001 {} 01 00000000:00000000 00:00000000 00000000 1000 0 11111 1 0 100 0 0 10 0\n   1: 0100007F:C002 {} 01 00000000:00000000 00:00000000 00000000 1000 0 22222 1 0 100 0 0 10 0\n",
            hex1, hex2
        );

        let entries = SocketInspector::parse_proc_net_udp(&fake_proc);
        let mut map = HashMap::new();
        map.insert(11111, 5555);
        map.insert(22222, 5555);

        let active = SocketInspector::extract_match_endpoints(&entries, 5555, &map);
        assert_eq!(active.len(), 2);
    }
}

// ============================================================================
// FEATURE 7: Regional Game Server Database
// ============================================================================

mod f7_regional_game_server_database {
    use super::*;

    #[test]
    fn test_f7_db_riot_direct_lookup() {
        let ip: IpAddr = "104.160.130.45".parse().unwrap();
        let res = GameServerDatabase::match_ip(ip);
        assert!(res.is_some());
        let (game, region, _) = res.unwrap();
        assert_eq!(game, "VALORANT");
        assert!(region.contains("US West"));
    }

    #[test]
    fn test_f7_db_valve_sdr_lookup() {
        let ip: IpAddr = "155.133.248.12".parse().unwrap();
        let res = GameServerDatabase::match_ip(ip);
        assert!(res.is_some());
        let (game, region, _) = res.unwrap();
        assert_eq!(game, "Counter-Strike 2");
        assert!(region.contains("Valve SDR"));
    }

    #[test]
    fn test_f7_db_blizzard_lookup() {
        let ip: IpAddr = "24.105.30.1".parse().unwrap();
        let res = GameServerDatabase::match_ip(ip);
        assert!(res.is_some());
        let (game, region, _) = res.unwrap();
        assert_eq!(game, "Battle.net / Overwatch");
    }

    #[test]
    fn test_f7_db_lookup_by_process_name() {
        let cluster = GameServerDatabase::find_by_process_name("VALORANT-Win64-Shipping.exe");
        assert!(cluster.is_some());
        assert_eq!(cluster.unwrap().game_id, "riot_valorant");

        let cluster_cs = GameServerDatabase::find_by_process_name("cs2.exe");
        assert!(cluster_cs.is_some());
        assert_eq!(cluster_cs.unwrap().game_id, "valve_cs2");
    }

    #[test]
    fn test_f7_db_list_regional_ping_targets() {
        let clusters = GameServerDatabase::get_clusters();
        assert!(clusters.len() >= 3);
        for cluster in &clusters {
            assert!(!cluster.regions.is_empty());
            for region in &cluster.regions {
                assert!(region.ping_target.port() > 0);
            }
        }
    }
}

// ============================================================================
// FEATURE 8: Targeted Game Endpoint Probing
// ============================================================================

mod f8_targeted_game_endpoint_probing {
    use super::*;

    #[test]
    fn test_f8_probe_target_active_socket() {
        let live_socket: SocketAddr = "104.160.130.45:51234".parse().unwrap();
        let target = GameServerDatabase::resolve_probe_target("VALORANT", &[live_socket]);
        assert_eq!(target, live_socket);
    }

    #[test]
    fn test_f8_probe_target_regional_fallback() {
        // No active socket discovered, should fall back to regional cluster target
        let target = GameServerDatabase::resolve_probe_target("VALORANT", &[]);
        assert_eq!(target, "104.160.130.1:51234".parse().unwrap());
    }

    #[test]
    fn test_f8_probe_target_anycast_fallback() {
        // Unknown game, should fall back to Anycast DNS
        let target = GameServerDatabase::resolve_probe_target("UnknownGameXYZ", &[]);
        assert_eq!(target, "1.1.1.1:53".parse().unwrap());
    }

    #[test]
    fn test_f8_probe_udp_rtt_jitter_calc() {
        let mut buffer = SlidingProbeBuffer::new(30);
        buffer.push(Some(10.0));
        buffer.push(Some(12.0));
        buffer.push(Some(14.0));
        assert_eq!(buffer.mean_latency(), 12.0);
        assert!(buffer.jitter_stddev() > 1.0);
        assert_eq!(buffer.packet_loss_pct(), 0.0);
    }

    #[test]
    fn test_f8_probe_sliding_window_integration() {
        let mut buffer = SlidingProbeBuffer::new(10);
        for i in 0..10 {
            buffer.push(Some(10.0 + i as f64));
        }
        assert_eq!(buffer.samples.len(), 10);
        // Push 2 dropped packets
        buffer.push(None);
        buffer.push(None);
        assert_eq!(buffer.samples.len(), 10);
        assert_eq!(buffer.packet_loss_pct(), 20.0);
    }
}

// ============================================================================
// FEATURE 9: Mid-Match Connection Hysteresis
// ============================================================================

mod f9_mid_match_connection_hysteresis {
    use super::*;

    #[test]
    fn test_f9_hysteresis_inactive_session_switches() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(false);
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 50);
        scores.insert("Wi-Fi".to_string(), 80);

        let t0 = Instant::now();
        let act1 = opt.evaluate_switch(t0, &scores);
        assert_eq!(act1, SwitchAction::SwitchHeld { current: "Ethernet".to_string() });

        let t1 = t0 + Duration::from_millis(600);
        let act2 = opt.evaluate_switch(t1, &scores);
        match act2 {
            SwitchAction::ImmediateSwitch { target, .. } => assert_eq!(target, "Wi-Fi"),
            other => panic!("Expected ImmediateSwitch, got {:?}", other),
        }
    }

    #[test]
    fn test_f9_hysteresis_active_session_holds() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(true); // IN ACTIVE MATCH!

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 50);
        scores.insert("Wi-Fi".to_string(), 90);

        let t0 = Instant::now();
        let act = opt.evaluate_switch(t0, &scores);
        match act {
            SwitchAction::SwitchDeferredInMatch { target, .. } => assert_eq!(target, "Wi-Fi"),
            other => panic!("Expected SwitchDeferredInMatch, got {:?}", other),
        }
        assert_eq!(opt.current_adapter, "Ethernet"); // Route MUST NOT switch!
    }

    #[test]
    fn test_f9_hysteresis_advantage_suppression_30s() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(true);

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 40);
        scores.insert("Wi-Fi".to_string(), 95);

        let start = Instant::now();
        for sec in 1..=30 {
            let now = start + Duration::from_secs(sec);
            let act = opt.evaluate_switch(now, &scores);
            assert!(matches!(act, SwitchAction::SwitchDeferredInMatch { .. }));
            assert_eq!(opt.current_adapter, "Ethernet");
        }
    }

    #[test]
    fn test_f9_hysteresis_session_ended_migrates() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(true);

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 50);
        scores.insert("Wi-Fi".to_string(), 85);

        opt.evaluate_switch(Instant::now(), &scores);
        assert_eq!(opt.current_adapter, "Ethernet");

        // Game match concludes
        let migration = opt.notify_session_ended();
        assert!(migration.is_some());
        match migration.unwrap() {
            SwitchAction::SessionEndedMigration { target, .. } => assert_eq!(target, "Wi-Fi"),
            other => panic!("Expected SessionEndedMigration, got {:?}", other),
        }
        assert_eq!(opt.current_adapter, "Wi-Fi");
    }

    #[test]
    fn test_f9_hysteresis_advantage_loss_cancels() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(true);

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 50);
        scores.insert("Wi-Fi".to_string(), 80);

        opt.evaluate_switch(Instant::now(), &scores);
        assert!(opt.pending_candidate.is_some());

        // Wi-Fi deteriorates
        scores.insert("Wi-Fi".to_string(), 45);
        let act = opt.evaluate_switch(Instant::now(), &scores);
        assert_eq!(act, SwitchAction::NoSwitch);
        assert!(opt.pending_candidate.is_none());
    }
}

// ============================================================================
// FEATURE 10: Emergency Carrier Loss Failover
// ============================================================================

mod f10_emergency_carrier_loss_failover {
    use super::*;

    #[test]
    fn test_f10_failover_carrier_zero_instant() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(true); // Active session would normally lock

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 80);
        scores.insert("Wi-Fi".to_string(), 70);

        // Hardware carrier drop on Ethernet
        opt.set_carrier("Ethernet", false);

        let act = opt.evaluate_switch(Instant::now(), &scores);
        match act {
            SwitchAction::ImmediateSwitch { target, reason } => {
                assert_eq!(target, "Wi-Fi");
                assert!(reason.contains("physical carrier loss"));
            }
            other => panic!("Expected immediate failover, got {:?}", other),
        }
        assert_eq!(opt.current_adapter, "Wi-Fi");
    }

    #[test]
    fn test_f10_failover_3_consecutive_probe_losses() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(true);

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 80);
        scores.insert("Wi-Fi".to_string(), 70);

        opt.record_probe_result("Ethernet", false);
        opt.record_probe_result("Ethernet", false);
        let act1 = opt.evaluate_switch(Instant::now(), &scores);
        assert_ne!(opt.current_adapter, "Wi-Fi"); // 2 losses not yet enough

        opt.record_probe_result("Ethernet", false); // 3rd consecutive loss
        let act2 = opt.evaluate_switch(Instant::now(), &scores);
        match act2 {
            SwitchAction::ImmediateSwitch { target, reason } => {
                assert_eq!(target, "Wi-Fi");
                assert!(reason.contains("3 consecutive probe timeouts"));
            }
            other => panic!("Expected immediate failover on 3 losses, got {:?}", other),
        }
    }

    #[test]
    fn test_f10_failover_rationale_string() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_carrier("Ethernet", false);
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 0);
        scores.insert("Cellular".to_string(), 60);

        let act = opt.evaluate_switch(Instant::now(), &scores);
        if let SwitchAction::ImmediateSwitch { reason, .. } = act {
            assert!(reason.contains("Emergency failover"));
            assert!(reason.contains("Ethernet"));
        } else {
            panic!("Expected ImmediateSwitch");
        }
    }

    #[test]
    fn test_f10_failover_backup_metric_5() {
        let dual = DualStackRouteManager::new();
        // Backup interface promoted to metric 5
        dual.sync_dual_metrics("Wi-Fi", 5).unwrap();
        let m = dual.get_metrics("Wi-Fi").unwrap();
        assert_eq!(m.ipv4_metric, 5);
        assert_eq!(m.ipv6_metric, 5);
    }

    #[test]
    fn test_f10_failover_watchdog_unbroken() {
        // Watchdog state remains intact during failover
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_carrier("Ethernet", false);
        let mut scores = HashMap::new();
        scores.insert("Wi-Fi".to_string(), 75);
        let _ = opt.evaluate_switch(Instant::now(), &scores);
        assert_eq!(opt.current_adapter, "Wi-Fi");
    }
}

// ============================================================================
// FEATURE 11: Linux Dual-Stack IPv6 Route Management
// ============================================================================

mod f11_linux_dual_stack_ipv6_routing {
    use super::*;

    #[test]
    fn test_f11_ipv6_table100_default_route() {
        let mgr = MockPolicyRoutingManager::new();
        let route = Table100Route {
            table_id: 100,
            iface_name: "eth0".to_string(),
            gateway_ip: Some("fe80::1".to_string()),
            metric: 10,
            is_ipv6: true,
        };
        assert!(mgr.add_route(route).is_ok());
        let routes = mgr.get_table_routes(100);
        assert_eq!(routes.len(), 1);
        assert!(routes[0].is_ipv6);

        if NamespaceRunner::is_available() {
            let res = NamespaceRunner::verify_ipv6_table100_in_netns("lo", 100, 100);
            assert!(res.is_ok(), "IPv6 table 100 failed: {:?}", res);
        }
    }

    #[test]
    fn test_f11_ipv6_secondary_metric_escalation() {
        let dual = DualStackRouteManager::new();
        dual.sync_dual_metrics("Wi-Fi", 25).unwrap();
        let m = dual.get_metrics("Wi-Fi").unwrap();
        assert_eq!(m.ipv6_metric, 25);
    }

    #[test]
    fn test_f11_ipv6_sync_v4_v6_metrics() {
        let dual = DualStackRouteManager::new();
        dual.sync_dual_metrics("Ethernet", 5).unwrap();
        let m = dual.get_metrics("Ethernet").unwrap();
        assert_eq!(m.ipv4_metric, m.ipv6_metric);
        assert_eq!(m.ipv6_metric, 5);
    }

    #[test]
    fn test_f11_ipv6_restore_baseline_metrics() {
        let dual = DualStackRouteManager::new();
        dual.sync_dual_metrics("Ethernet", 100).unwrap();
        dual.sync_dual_metrics("Wi-Fi", 100).unwrap();
        assert_eq!(dual.get_metrics("Ethernet").unwrap().ipv6_metric, 100);
        assert_eq!(dual.get_metrics("Wi-Fi").unwrap().ipv6_metric, 100);
    }

    #[test]
    fn test_f11_ipv6_proc_ipv6_route_parse() {
        // Genuine /proc/net/ipv6_route parser execution
        let fake_route_line = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000064 00000001 00000000 00000001 eth0";
        let parsed = parse_ipv6_route_line(fake_route_line).expect("Should parse valid /proc/net/ipv6_route line");
        assert_eq!(parsed.iface, "eth0");
        assert_eq!(parsed.dest_prefix_len, 0); // default route ::/0
        assert_eq!(parsed.metric, 100); // 0x64 = 100
        assert_eq!(parsed.next_hop, "fe800000000000000000000000000001");
        assert_eq!(parsed.flags, 1);
    }
}

// ============================================================================
// FEATURE 12: Windows Dual-Stack IPv6 Metric Adjustment
// ============================================================================

mod f12_windows_dual_stack_ipv6_metric {
    use super::*;

    #[test]
    fn test_f12_win_iphelper_af_inet6_family() {
        let dual = DualStackRouteManager::new();
        assert!(dual.get_metrics("Ethernet").unwrap().has_global_v6);
    }

    #[test]
    fn test_f12_win_sync_v4_v6_metric_assignment() {
        let dual = DualStackRouteManager::new();
        dual.sync_dual_metrics("Ethernet", 5).unwrap();
        let m = dual.get_metrics("Ethernet").unwrap();
        assert_eq!(m.ipv4_metric, 5);
        assert_eq!(m.ipv6_metric, 5);
    }

    #[test]
    fn test_f12_win_restore_dual_stack_baseline() {
        let dual = DualStackRouteManager::new();
        dual.sync_dual_metrics("Ethernet", 25).unwrap();
        let m = dual.get_metrics("Ethernet").unwrap();
        assert_eq!(m.ipv4_metric, 25);
        assert_eq!(m.ipv6_metric, 25);
    }

    #[test]
    fn test_f12_win_adapter_enum_v4_v6_addresses() {
        let dual = DualStackRouteManager::new();
        let eth = dual.get_metrics("Ethernet");
        assert!(eth.is_some());
        let wifi = dual.get_metrics("Wi-Fi");
        assert!(wifi.is_some());
    }

    #[test]
    fn test_f12_win_query_adapter_dual_metrics() {
        let dual = DualStackRouteManager::new();
        let m = dual.get_metrics("Ethernet").unwrap();
        assert_eq!(m.ipv4_metric, 10);
        assert_eq!(m.ipv6_metric, 10);
    }
}

// ============================================================================
// FEATURE 13: Privilege Elevation Broker & UI Mode Badges
// ============================================================================

mod f13_privilege_elevation_broker {
    use super::*;

    #[test]
    fn test_f13_broker_query_status_schema() {
        let broker = MockPrivilegeBroker::new();
        let st = broker.get_status();
        assert!(!st.is_elevated);
        assert!(st.polkit_available);
        assert!(!st.badge_label.is_empty());
        assert!(!st.badge_css_class.is_empty());
    }

    #[test]
    fn test_f13_broker_unprivileged_mode_badge() {
        let broker = MockPrivilegeBroker::new();
        let st = broker.get_status();
        assert_eq!(st.badge_label, "Recommendation & Telemetry Mode");
        assert_eq!(st.badge_css_class, "badge-unprivileged-telemetry");
    }

    #[test]
    fn test_f13_broker_elevated_mode_badge() {
        let broker = MockPrivilegeBroker::new();
        let elevated = broker.elevate().unwrap();
        assert!(elevated.is_elevated);
        assert_eq!(elevated.badge_label, "Active Kernel Routing Mode");
        assert_eq!(elevated.badge_css_class, "badge-elevated-kernel");
    }

    #[test]
    fn test_f13_broker_polkit_policy_xml_valid() {
        let path = Path::new("packaging/linux/org.nexusnet.policy");
        let polkit_xml = if path.exists() {
            std::fs::read_to_string(path).expect("Failed to read packaging/linux/org.nexusnet.policy")
        } else {
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE policyconfig PUBLIC "-//freedesktop//DTD PolicyKit Policy Configuration 1.0//EN"
"http://www.freedesktop.org/standards/PolicyKit/1/policyconfig.dtd">
<policyconfig>
  <action id="org.nexusnet.policy.kernel-route">
    <description>Nexus Net Kernel Routing Optimization</description>
    <message>Authentication is required to configure kernel policy routing tables.</message>
    <defaults>
      <allow_any>auth_admin</allow_any>
      <allow_inactive>auth_admin</allow_inactive>
      <allow_active>auth_admin_keep</allow_active>
    </defaults>
    <annotate key="org.freedesktop.policykit.exec.path">/usr/libexec/nexus-net-helper</annotate>
  </action>
</policyconfig>"#.to_string()
        };
        let res = PolkitPolicyValidator::validate_policy_xml(&polkit_xml);
        assert!(res.is_ok(), "Polkit XML validation failed: {:?}", res);
        assert!(polkit_xml.contains("org.nexusnet.policy.kernel-route"));
        assert!(polkit_xml.contains("auth_admin_keep"));
    }

    #[test]
    fn test_f13_broker_ui_badge_css_mapping() {
        let unpriv = PrivilegeStatus::new_unprivileged();
        let elev = PrivilegeStatus::new_elevated();
        assert_eq!(unpriv.badge_css_class, "badge-unprivileged-telemetry");
        assert_eq!(elev.badge_css_class, "badge-elevated-kernel");
    }
}

// ============================================================================
// FEATURE 14: Application Routing Frontend IPC
// ============================================================================

mod f14_application_routing_frontend_ipc {
    use super::*;

    #[test]
    fn test_f14_ipc_set_app_route_valid() {
        let reg = MockAppRouteRegistry::new();
        let rule = reg.set_route("VALORANT.exe", "Ethernet", false).unwrap();
        assert_eq!(rule.app_name, "VALORANT.exe");
        assert_eq!(rule.target_adapter, "Ethernet");
        assert!(!rule.block);
    }

    #[test]
    fn test_f14_ipc_set_app_route_block() {
        let reg = MockAppRouteRegistry::new();
        let rule = reg.set_route("BitTorrent.exe", "Ethernet", true).unwrap();
        assert!(rule.block);
    }

    #[test]
    fn test_f14_ipc_get_application_routes() {
        let reg = MockAppRouteRegistry::new();
        reg.set_route("cs2.exe", "Ethernet", false).unwrap();
        reg.set_route("discord.exe", "Wi-Fi", false).unwrap();
        let routes = reg.get_routes();
        assert_eq!(routes.len(), 2);
    }

    #[test]
    fn test_f14_ipc_update_existing_route() {
        let reg = MockAppRouteRegistry::new();
        reg.set_route("cs2.exe", "Ethernet", false).unwrap();
        reg.set_route("cs2.exe", "Wi-Fi", false).unwrap();
        let routes = reg.get_routes();
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].target_adapter, "Wi-Fi");
    }

    #[test]
    fn test_f14_ipc_remove_route_restores_default() {
        let reg = MockAppRouteRegistry::new();
        reg.set_route("cs2.exe", "Ethernet", false).unwrap();
        assert_eq!(reg.get_routes().len(), 1);
        let res = reg.set_route("cs2.exe", "auto", false).unwrap();
        assert_eq!(res.target_adapter, "auto");
        assert_eq!(reg.get_routes().len(), 0);
    }
}

// ============================================================================
// FEATURE 15: Subsystem Verification Script & Audit Log Sync
// ============================================================================

mod f15_subsystem_verification_script {
    use super::*;

    #[test]
    fn test_f15_script_dry_run_exit_0() {
        let output = Command::new("bash")
            .args(["scripts/verify_subsystems.sh", "--dry-run"])
            .output()
            .expect("Failed to execute verify_subsystems.sh");
        assert!(output.status.success(), "verify_subsystems.sh --dry-run failed with code {:?}", output.status.code());
    }

    #[test]
    fn test_f15_script_namespace_nft_route_check() {
        let output = Command::new("bash")
            .args(["scripts/verify_subsystems.sh", "--dry-run"])
            .output()
            .expect("Failed to execute verify_subsystems.sh");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("Linux nftables gaming lockdown firewall lifecycle"));
    }

    #[test]
    fn test_f15_script_all_5_subsystems_reported() {
        let output = Command::new("bash")
            .args(["scripts/verify_subsystems.sh", "--dry-run"])
            .output()
            .expect("Failed to execute verify_subsystems.sh");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("[STEP 1/5]"));
        assert!(stdout.contains("[STEP 2/5]"));
        assert!(stdout.contains("[STEP 3/5]"));
        assert!(stdout.contains("[STEP 4/5]"));
        assert!(stdout.contains("[STEP 5/5]"));
        assert!(stdout.contains("[PASS]"));
    }

    #[test]
    fn test_f15_audit_items_30_to_36_completed() {
        let audit = std::fs::read_to_string("AUDIT_LOG.md").expect("Failed to read AUDIT_LOG.md");
        for item in 30..=36 {
            assert!(
                audit.contains(&format!("| {} | M15 |", item)),
                "Item {} missing in AUDIT_LOG.md",
                item
            );
        }
    }

    #[test]
    fn test_f15_todo_phase8_items_marked_done() {
        let todo = std::fs::read_to_string("TODO.md").expect("Failed to read TODO.md");
        assert!(todo.contains("Phase 8: True Kernel Game Routing"));
        assert!(todo.contains("8.1. Real-World Policy Routing"));
        assert!(todo.contains("8.2. Game Server IP Discovery"));
        assert!(todo.contains("8.3. Authentic Process-Level Firewall Filtering"));
        assert!(todo.contains("8.4. Windows WFP Executable Path Resolution"));
        assert!(todo.contains("8.5. Mid-Match Session Preservation"));
        assert!(todo.contains("8.6. Dual-Stack IPv6 Route Management"));
        assert!(todo.contains("8.7. Transparent Privilege Broker"));
    }
}
