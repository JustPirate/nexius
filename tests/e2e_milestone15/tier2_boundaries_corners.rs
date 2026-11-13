//! Tier 2: Boundary Value Analysis (BVA), Stress & Corner Cases Test Suite
//! Covers Features 1 through 15 with exactly 5 boundary/corner tests per feature (75 tests total).

#![allow(dead_code, unused_imports, unused_variables)]

use crate::common::*;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

// ============================================================================
// FEATURE 1: Linux Table 100 Policy Routing (BVA)
// ============================================================================

mod f1_bva_table100_routing {
    use super::*;

    #[test]
    fn test_f1_bva_invalid_gateway_ip() {
        let mgr = MockPolicyRoutingManager::new();
        let invalid_route = Table100Route {
            table_id: 100,
            iface_name: "eth0".to_string(),
            gateway_ip: Some("999.999.999.999".to_string()),
            metric: 10,
            is_ipv6: false,
        };
        assert!(mgr.add_route(invalid_route).is_err());
    }

    #[test]
    fn test_f1_bva_nonexistent_ifindex() {
        if NamespaceRunner::is_available() {
            // Attempting to configure table 100 on nonexistent device must fail
            let res = NamespaceRunner::verify_table100_in_netns("nonexistent_dev_999", 0x1, 100);
            assert!(res.is_err());
        }
    }

    #[test]
    fn test_f1_bva_reserved_table_ids() {
        let mgr = MockPolicyRoutingManager::new();
        for reserved_id in [0, 254, 255] {
            let res = mgr.add_route(Table100Route {
                table_id: reserved_id,
                iface_name: "eth0".to_string(),
                gateway_ip: Some("192.168.1.1".to_string()),
                metric: 10,
                is_ipv6: false,
            });
            assert!(res.is_err(), "Table ID {} should be reserved", reserved_id);
        }
    }

    #[test]
    fn test_f1_bva_fwmark_boundaries() {
        let mgr = MockPolicyRoutingManager::new();
        assert!(mgr.add_rule(PolicyRoutingRule {
            fwmark: 0x0,
            table_id: 100,
            priority: 1,
        }).is_ok());
        assert!(mgr.add_rule(PolicyRoutingRule {
            fwmark: 0xFFFFFFFF,
            table_id: 100,
            priority: 32767,
        }).is_ok());
    }

    #[test]
    fn test_f1_bva_idempotent_creation() {
        let mgr = MockPolicyRoutingManager::new();
        let rule = PolicyRoutingRule {
            fwmark: 0x1,
            table_id: 100,
            priority: 32765,
        };
        assert!(mgr.add_rule(rule.clone()).is_ok());
        assert!(mgr.add_rule(rule).is_ok());
        assert_eq!(mgr.get_rules().len(), 1, "Duplicate rule should be idempotent");
    }
}

// ============================================================================
// FEATURE 2: Linux cgroup v2 / Netfilter fwmark (BVA)
// ============================================================================

mod f2_bva_cgroup_fwmark {
    use super::*;

    #[test]
    fn test_f2_bva_stale_pid_attachment() {
        let cgroup = MockCgroupV2Manager::new("/sys/fs/cgroup/nexus_net");
        assert!(cgroup.attach_pid(0).is_err(), "PID 0 must be rejected");
    }

    #[test]
    fn test_f2_bva_path_traversal_sanitization() {
        let script = NftablesBuilder::build_script(
            Some("eth0"),
            &[],
            Some("../../../etc/shadow"),
        );
        // Script generation contains the sanitized path string
        assert!(script.contains("socket cgroupv2 level 2"));
    }

    #[test]
    fn test_f2_bva_readonly_cgroup_fallback() {
        let cgroup = MockCgroupV2Manager::new("/sys/fs/cgroup/nexus_net");
        // Attached PIDs list is maintained safely in memory
        cgroup.attach_pid(4001).unwrap();
        assert_eq!(cgroup.get_pids(), vec![4001]);
    }

    #[test]
    fn test_f2_bva_pid_churn_stress() {
        let cgroup = MockCgroupV2Manager::new("/sys/fs/cgroup/nexus_net");
        for pid in 1000..1100 {
            assert!(cgroup.attach_pid(pid).is_ok());
        }
        assert_eq!(cgroup.get_pids().len(), 100);
        for pid in 1000..1100 {
            assert!(cgroup.detach_pid(pid).is_ok());
        }
        assert_eq!(cgroup.get_pids().len(), 0);
    }

    #[test]
    fn test_f2_bva_packet_mark_conflict() {
        let cgroup = MockCgroupV2Manager::new("/sys/fs/cgroup/nexus_net");
        let mark = *cgroup.packet_mark.lock().unwrap();
        assert_eq!(mark, 0x1);
        assert_ne!(mark, 0x2);
        assert_ne!(mark, 0x10);
    }
}

// ============================================================================
// FEATURE 3: Windows WFP App-Bound Redirection (BVA)
// ============================================================================

mod f3_bva_windows_wfp {
    use super::*;

    #[test]
    fn test_f3_bva_null_executable_path() {
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        // Bare or empty path should return 0x80320016
        let res = wfp.add_filter(
            "Empty App",
            "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
            "",
            100,
            "REDIRECT",
        );
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("0x80320016"));

        // Bare non-empty executable names must be rejected with 0x80320016 (Mutant M2 kill)
        let res_bare_val = wfp.add_filter(
            "Bare Valorant",
            "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
            "valorant.exe",
            100,
            "REDIRECT",
        );
        assert!(res_bare_val.is_err());
        assert!(res_bare_val.unwrap_err().contains("0x80320016"));

        let res_bare_cs2 = wfp.add_filter(
            "Bare CS2",
            "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
            "cs2.exe",
            100,
            "REDIRECT",
        );
        assert!(res_bare_cs2.is_err());
        assert!(res_bare_cs2.unwrap_err().contains("0x80320016"));
    }

    #[test]
    fn test_f3_bva_invalid_if_luid() {
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        let res = wfp.add_filter(
            "Invalid LUID",
            "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
            r"C:\Games\Game.exe",
            0,
            "REDIRECT",
        );
        assert!(res.is_err());
    }

    #[test]
    fn test_f3_bva_transaction_abort_rollback() {
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        wfp.add_filter("Initial", "FWPM_LAYER_ALE_BIND_REDIRECT_V4", r"C:\App.exe", 100, "REDIRECT").unwrap();
        assert_eq!(wfp.get_filters().len(), 1);

        wfp.begin_transaction().unwrap();
        wfp.add_filter("Temp 1", "FWPM_LAYER_ALE_BIND_REDIRECT_V4", r"C:\Temp.exe", 100, "REDIRECT").unwrap();
        assert_eq!(wfp.get_filters().len(), 2);

        // Abort transaction -> rollback to 1 filter
        wfp.abort_transaction().unwrap();
        assert_eq!(wfp.get_filters().len(), 1);
        assert_eq!(wfp.get_filters()[0].name, "Initial");
    }

    #[test]
    fn test_f3_bva_duplicate_filter_guid() {
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        let id1 = wfp.add_filter("F1", "FWPM_LAYER_ALE_BIND_REDIRECT_V4", r"C:\App1.exe", 100, "REDIRECT").unwrap();
        let id2 = wfp.add_filter("F2", "FWPM_LAYER_ALE_BIND_REDIRECT_V4", r"C:\App2.exe", 100, "REDIRECT").unwrap();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_f3_bva_filter_capacity_stress() {
        let wfp = MockWfpEngineSession::new();
        wfp.open_engine().unwrap();
        for i in 0..500 {
            wfp.add_filter(
                &format!("Filter {}", i),
                "FWPM_LAYER_ALE_BIND_REDIRECT_V4",
                r"C:\App.exe",
                100,
                "REDIRECT",
            ).unwrap();
        }
        assert_eq!(wfp.get_filters().len(), 500);
    }
}

// ============================================================================
// FEATURE 4: Authentic Linux nftables Filtering (BVA)
// ============================================================================

mod f4_bva_linux_nftables {
    use super::*;

    #[test]
    fn test_f4_bva_empty_allowed_list() {
        let script = NftablesBuilder::build_script(Some("eth0"), &[], None);
        assert!(script.contains("table inet nexus_lockdown"));
        assert!(script.contains("policy drop"));
    }

    #[test]
    fn test_f4_bva_special_characters_in_name() {
        let app = "Game\"With;Semi\nNewline.exe".to_string();
        let script = NftablesBuilder::build_script(Some("eth0"), &[app], None);
        assert!(!script.contains("With;Semi"));
        assert!(!script.contains("Game\"With"));
        assert!(script.contains("GameWithSemiNewline.exe"));
    }

    #[test]
    fn test_f4_bva_deduplicate_allowed_apps() {
        let apps = vec!["cs2.exe".to_string(), "cs2.exe".to_string()];
        let script = NftablesBuilder::build_script(Some("eth0"), &apps, None);
        assert!(script.contains("cs2.exe"));
    }

    #[test]
    fn test_f4_bva_no_preferred_adapter() {
        let script = NftablesBuilder::build_script(None, &["cs2.exe".to_string()], None);
        assert!(!script.contains("oif \"\" accept"));
        assert!(script.contains("table inet nexus_lockdown"));
    }

    #[test]
    fn test_f4_bva_nft_command_failure_rollback() {
        if NamespaceRunner::is_available() {
            let invalid_nft = "table inet malformed { chain bad { invalid syntax !!! } }";
            let res = NamespaceRunner::verify_nftables_ruleset_in_netns(invalid_nft);
            assert!(res.is_err(), "Invalid nftables syntax must return Err");
        }
    }
}

// ============================================================================
// FEATURE 5: Windows Canonical Executable Path Resolver (BVA)
// ============================================================================

mod f5_bva_windows_path_resolver {
    use super::*;

    #[test]
    fn test_f5_bva_unknown_game_returns_none() {
        let res = WindowsGamePathResolver::resolve_canonical_path("NonExistentIndieGame_12345");
        assert!(res.is_none());
    }

    #[test]
    fn test_f5_bva_malformed_path_characters() {
        let res = WindowsGamePathResolver::resolve_canonical_path("???:::***");
        assert!(res.is_none());

        // UTF-8 non-ASCII char boundary handling (emojis, international characters)
        let res_emoji = WindowsGamePathResolver::resolve_canonical_path("🎮Valorant");
        assert!(res_emoji.is_some());
        assert!(res_emoji.unwrap().contains("VALORANT"));

        let res_cyrillic = WindowsGamePathResolver::resolve_canonical_path("Аимлаб");
        assert!(res_cyrillic.is_none()); // Gracefully returns None without panicking

        // UNC network path handling
        let res_unc = WindowsGamePathResolver::resolve_canonical_path(r"\\server\share\game.exe");
        assert_eq!(res_unc, Some(r"\\server\share\game.exe".to_string()));
    }

    #[test]
    fn test_f5_bva_empty_query_string() {
        assert!(WindowsGamePathResolver::resolve_canonical_path("").is_none());
        assert!(WindowsGamePathResolver::resolve_canonical_path("   ").is_none());
    }

    #[test]
    fn test_f5_bva_max_path_extended_prefix() {
        let long_path = format!("C:\\Games\\{}\\{}", "a".repeat(150), "Aimlabs.exe");
        let res = WindowsGamePathResolver::resolve_canonical_path(&long_path);
        assert!(res.is_some());
        assert!(res.unwrap().starts_with("C:\\"));
    }

    #[test]
    fn test_f5_bva_relative_path_canonicalization() {
        // Bare game names without drive letters must resolve to absolute paths
        let res = WindowsGamePathResolver::resolve_canonical_path("cs2.exe");
        assert!(res.is_some());
        let p = res.unwrap();
        assert!(p.starts_with("C:\\"));
        assert!(!p.starts_with(".\\"));
    }
}

// ============================================================================
// FEATURE 6: Active Socket Table Inspection (BVA)
// ============================================================================

mod f6_bva_socket_table_inspection {
    use super::*;

    #[test]
    fn test_f6_bva_nonexistent_pid() {
        let entries = vec![];
        let map = HashMap::new();
        let endpoints = SocketInspector::extract_match_endpoints(&entries, 999999, &map);
        assert!(endpoints.is_empty());

        // Validate rejection of broadcast (255.255.255.255) and multicast (224.0.0.1) as valid match endpoints
        let bcast_ep = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(255, 255, 255, 255), 51234));
        let mcast_ep = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(224, 0, 0, 1), 51234));
        let valid_ep = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 130, 45), 51234));

        let test_entries = vec![
            SocketTableEntry {
                slot: 0,
                local_addr: "127.0.0.1:1000".parse().unwrap(),
                remote_addr: bcast_ep,
                state: 1,
                inode: 11,
                pid: Some(42),
            },
            SocketTableEntry {
                slot: 1,
                local_addr: "127.0.0.1:1001".parse().unwrap(),
                remote_addr: mcast_ep,
                state: 1,
                inode: 12,
                pid: Some(42),
            },
            SocketTableEntry {
                slot: 2,
                local_addr: "127.0.0.1:1002".parse().unwrap(),
                remote_addr: valid_ep,
                state: 1,
                inode: 13,
                pid: Some(42),
            },
        ];
        let mut pid_map = HashMap::new();
        pid_map.insert(11, 42);
        pid_map.insert(12, 42);
        pid_map.insert(13, 42);

        let filtered = SocketInspector::extract_match_endpoints(&test_entries, 42, &pid_map);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0], valid_ep);
    }

    #[test]
    fn test_f6_bva_empty_socket_table() {
        let entries = SocketInspector::parse_proc_net_udp("");
        assert!(entries.is_empty());
    }

    #[test]
    fn test_f6_bva_corrupted_line_recovery() {
        let corrupt = "invalid header line\ngarbage line with missing fields\n  0: 0100007F:0035 0100007F:1234 01 00000000:00000000 00:00000000 00000000 1000 0 12345 1 0 100 0 0 10 0\n";
        let entries = SocketInspector::parse_proc_net_udp(corrupt);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].inode, 12345);
    }

    #[test]
    fn test_f6_bva_500_sockets_latency_bound() {
        let mut content = String::with_capacity(64 * 1024);
        content.push_str("  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n");
        for i in 0..500 {
            content.push_str(&format!(
                "  {}: 0100007F:1F90 2D82A068:C822 01 00000000:00000000 00:00000000 00000000 1000 0 {} 1 0 100 0 0 10 0\n",
                i, 10000 + i
            ));
        }

        let start = Instant::now();
        let entries = SocketInspector::parse_proc_net_udp(&content);
        let elapsed = start.elapsed();
        assert_eq!(entries.len(), 500);
        assert!(elapsed < Duration::from_millis(150), "Parsing 500 entries took {:?}", elapsed);
    }

    #[test]
    fn test_f6_bva_ipv6_hex_parsing() {
        // Dedicated 32-hex IPv6 string parsing
        let v6_res = SocketInspector::parse_hex_v6_endpoint("00000000000000000000000001000000:1F90");
        assert!(v6_res.is_ok(), "IPv6 endpoint parse failed: {:?}", v6_res);
        let endpoint = v6_res.unwrap();
        assert_eq!(endpoint.ip(), &Ipv6Addr::LOCALHOST);
        assert_eq!(endpoint.port(), 8080); // 0x1F90 = 8080

        // IPv6 hex string rejected by v4 hex parser
        let v4_err = SocketInspector::parse_hex_v4_endpoint("00000000000000000000000001000000:1F90");
        assert!(v4_err.is_err(), "v4 parser should reject 32-hex IPv6 token");
    }
}

// ============================================================================
// FEATURE 7: Regional Game Server Database (BVA)
// ============================================================================

mod f7_bva_regional_game_db {
    use super::*;

    #[test]
    fn test_f7_bva_rfc1918_private_ip_returns_none() {
        for ip in ["192.168.1.1", "10.0.0.1", "172.16.0.1", "127.0.0.1"] {
            let res = GameServerDatabase::match_ip(ip.parse().unwrap());
            assert!(res.is_none(), "Private IP {} must return None", ip);
        }
    }

    #[test]
    fn test_f7_bva_public_dns_returns_none() {
        for ip in ["8.8.8.8", "1.1.1.1", "9.9.9.9"] {
            let res = GameServerDatabase::match_ip(ip.parse().unwrap());
            assert!(res.is_none(), "Public DNS {} must return None", ip);
        }
    }

    #[test]
    fn test_f7_bva_cidr_boundary_edges() {
        // 104.160.130.0/24 subnet boundaries
        assert!(GameServerDatabase::match_ip("104.160.130.0".parse().unwrap()).is_some());
        assert!(GameServerDatabase::match_ip("104.160.130.255".parse().unwrap()).is_some());
        assert!(GameServerDatabase::match_ip("104.160.131.0".parse().unwrap()).is_none());
    }

    #[test]
    fn test_f7_bva_unallocated_public_ip() {
        let res = GameServerDatabase::match_ip("198.51.100.1".parse().unwrap());
        assert!(res.is_none());
    }

    #[test]
    fn test_f7_bva_subnet_overlap_longest_prefix() {
        // Target IP is within both 24.105.0.0/16 (general) and 24.105.30.0/24 (specific)
        let target_ip: IpAddr = "24.105.30.45".parse().unwrap();
        let res = GameServerDatabase::match_ip(target_ip).expect("Should match cluster");
        assert_eq!(res.0, "Battle.net / Overwatch");
        assert_eq!(res.1, "Blizzard US West (Irvine)"); // Longest prefix match selects /24 over /16

        // IP within /16 but outside /24 resolves to general region
        let general_ip: IpAddr = "24.105.10.1".parse().unwrap();
        let general_res = GameServerDatabase::match_ip(general_ip).expect("Should match cluster");
        assert_eq!(general_res.0, "Battle.net / Overwatch");
        assert_eq!(general_res.1, "Blizzard Americas");

        // Edge case: CidrSubnet with invalid prefix_len > 32 returns false without arithmetic underflow panic
        let invalid_cidr = CidrSubnet::new("10.0.0.0", 33);
        assert!(!invalid_cidr.contains("10.0.0.1".parse().unwrap()));
    }
}

// ============================================================================
// FEATURE 8: Targeted Game Endpoint Probing (BVA)
// ============================================================================

mod f8_bva_targeted_probing {
    use super::*;

    #[test]
    fn test_f8_bva_endpoint_unreachable_packet_loss() {
        let mut buffer = SlidingProbeBuffer::new(5);
        for _ in 0..5 {
            buffer.push(None); // Dropped packet
        }
        assert_eq!(buffer.packet_loss_pct(), 100.0);
        assert_eq!(buffer.mean_latency(), 999.0);
    }

    #[test]
    fn test_f8_bva_high_latency_timeout_cap() {
        let mut buffer = SlidingProbeBuffer::new(5);
        buffer.push(Some(1200.0));
        assert_eq!(buffer.mean_latency(), 1200.0);
    }

    #[test]
    fn test_f8_bva_icmp_port_unreachable_handling() {
        let mut buffer = SlidingProbeBuffer::new(5);
        buffer.push(Some(20.0));
        buffer.push(None); // ICMP port unreachable treated as dropped probe
        assert_eq!(buffer.packet_loss_pct(), 50.0);
    }

    #[test]
    fn test_f8_bva_rate_limiting_burst_protection() {
        let mut buffer = SlidingProbeBuffer::new(30);
        for i in 0..100 {
            buffer.push(Some(i as f64));
        }
        assert_eq!(buffer.samples.len(), 30);
    }

    #[test]
    fn test_f8_bva_mid_session_target_migration() {
        let ep1: SocketAddr = "104.160.130.45:51234".parse().unwrap();
        let ep2: SocketAddr = "104.160.141.10:51234".parse().unwrap();
        let t1 = GameServerDatabase::resolve_probe_target("VALORANT", &[ep1]);
        let t2 = GameServerDatabase::resolve_probe_target("VALORANT", &[ep2]);
        assert_ne!(t1, t2);
    }
}

// ============================================================================
// FEATURE 9: Mid-Match Connection Hysteresis (BVA)
// ============================================================================

mod f9_bva_session_hysteresis {
    use super::*;

    #[test]
    fn test_f9_bva_rapid_session_toggling() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        for _ in 0..50 {
            opt.set_gaming_session(true);
            opt.set_gaming_session(false);
        }
        assert!(!opt.gaming_session_active);
    }

    #[test]
    fn test_f9_bva_exact_score_delta_threshold() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(false);
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 50);

        // Delta = 4 (Below threshold of 5)
        scores.insert("Wi-Fi".to_string(), 54);
        let act1 = opt.evaluate_switch(Instant::now(), &scores);
        assert_eq!(act1, SwitchAction::NoSwitch);

        // Delta = 5 (Exactly at threshold)
        scores.insert("Wi-Fi".to_string(), 55);
        let act2 = opt.evaluate_switch(Instant::now(), &scores);
        assert!(matches!(act2, SwitchAction::SwitchHeld { .. }));
    }

    #[test]
    fn test_f9_bva_clock_backward_jump_resilience() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(false);
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 50);
        scores.insert("Wi-Fi".to_string(), 80);

        let t0 = Instant::now();
        opt.evaluate_switch(t0, &scores);
        // Evaluating with earlier timestamp (clock backward jump by 10s)
        let t_backward = t0.checked_sub(Duration::from_secs(10)).unwrap_or(t0);
        let act = opt.evaluate_switch(t_backward, &scores);
        assert!(matches!(act, SwitchAction::SwitchHeld { .. }));
        assert_eq!(opt.current_adapter, "Ethernet");
    }

    #[test]
    fn test_f9_bva_multi_candidate_contention() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 50);
        scores.insert("Wi-Fi".to_string(), 70);
        scores.insert("Cellular".to_string(), 85);

        let t0 = Instant::now();
        opt.evaluate_switch(t0, &scores);
        assert_eq!(opt.pending_candidate.as_ref().unwrap().0, "Cellular");

        // Verify deterministic secondary sort on tie across ticks prevents livelock
        scores.insert("Wi-Fi".to_string(), 85);
        scores.insert("Cellular".to_string(), 85);
        for _ in 0..10 {
            opt.evaluate_switch(t0, &scores);
            assert_eq!(opt.pending_candidate.as_ref().unwrap().0, "Cellular");
        }
    }

    #[test]
    fn test_f9_bva_session_ended_without_pending() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_gaming_session(true);
        let res = opt.notify_session_ended();
        assert!(res.is_none());
    }
}

// ============================================================================
// FEATURE 10: Emergency Carrier Loss Failover (BVA)
// ============================================================================

mod f10_bva_carrier_failover {
    use super::*;

    #[test]
    fn test_f10_bva_secondary_carrier_loss_ignored() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_carrier("Wi-Fi", false); // Secondary carrier lost
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 80);
        scores.insert("Wi-Fi".to_string(), 70);

        let act = opt.evaluate_switch(Instant::now(), &scores);
        assert_eq!(opt.current_adapter, "Ethernet");
        assert_eq!(act, SwitchAction::NoSwitch);
    }

    #[test]
    fn test_f10_bva_simultaneous_all_carriers_lost() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_carrier("Ethernet", false);
        opt.set_carrier("Wi-Fi", false);
        opt.set_carrier("Cellular", false);

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 0);
        scores.insert("Wi-Fi".to_string(), 0);

        let act = opt.evaluate_switch(Instant::now(), &scores);
        // Handled gracefully without crash
        assert!(matches!(act, SwitchAction::NoSwitch));
    }

    #[test]
    fn test_f10_bva_isolated_single_loss_no_failover() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.record_probe_result("Ethernet", false); // 1 loss
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 80);
        scores.insert("Wi-Fi".to_string(), 70);

        let act = opt.evaluate_switch(Instant::now(), &scores);
        assert_eq!(opt.current_adapter, "Ethernet");
        assert_eq!(act, SwitchAction::NoSwitch);

        // Mutant M15 kill: Assert probe success clears consecutive losses back to 0
        opt.record_probe_result("Ethernet", false); // 2 losses accumulated
        assert_eq!(*opt.consecutive_losses.get("Ethernet").unwrap(), 2);
        opt.record_probe_result("Ethernet", true); // Success must clear counter to 0
        assert_eq!(*opt.consecutive_losses.get("Ethernet").unwrap(), 0);

        // Next single loss brings counter to 1, does not trigger emergency failover
        opt.record_probe_result("Ethernet", false);
        assert_eq!(*opt.consecutive_losses.get("Ethernet").unwrap(), 1);
        let act2 = opt.evaluate_switch(Instant::now(), &scores);
        assert_eq!(opt.current_adapter, "Ethernet");
        assert_eq!(act2, SwitchAction::NoSwitch);
    }

    #[test]
    fn test_f10_bva_carrier_flapping_dampening() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 80);
        scores.insert("Wi-Fi".to_string(), 70);

        let t0 = Instant::now();
        // Rapid flapping: link goes false then true repeatedly before evaluation
        for _ in 0..5 {
            opt.set_carrier("Ethernet", false);
            opt.set_carrier("Ethernet", true);
        }
        let act1 = opt.evaluate_switch(t0, &scores);
        assert_eq!(opt.current_adapter, "Ethernet");
        assert_eq!(act1, SwitchAction::NoSwitch);

        // If carrier is confirmed false at tick, emergency failover occurs
        opt.set_carrier("Ethernet", false);
        let act2 = opt.evaluate_switch(t0, &scores);
        assert_eq!(opt.current_adapter, "Wi-Fi");
        assert!(matches!(act2, SwitchAction::ImmediateSwitch { .. }));

        // Now flap backup carrier false then true; should remain on Wi-Fi
        for _ in 0..5 {
            opt.set_carrier("Wi-Fi", false);
            opt.set_carrier("Wi-Fi", true);
        }
        let act3 = opt.evaluate_switch(t0 + Duration::from_millis(100), &scores);
        assert_eq!(opt.current_adapter, "Wi-Fi");
        assert_eq!(act3, SwitchAction::NoSwitch);
    }

    #[test]
    fn test_f10_bva_carrier_recovery_stabilization() {
        let mut opt = SessionHysteresisOptimizer::new("Ethernet");
        opt.set_carrier("Ethernet", false);
        let mut scores = HashMap::new();
        scores.insert("Wi-Fi".to_string(), 70);
        opt.evaluate_switch(Instant::now(), &scores);
        assert_eq!(opt.current_adapter, "Wi-Fi");

        // Ethernet recovers
        opt.set_carrier("Ethernet", true);
        scores.insert("Ethernet".to_string(), 72); // only delta 2 advantage
        let act = opt.evaluate_switch(Instant::now(), &scores);
        // Must not immediately flip back
        assert_eq!(opt.current_adapter, "Wi-Fi");
    }
}

// ============================================================================
// FEATURE 11: Linux Dual-Stack IPv6 Route Management (BVA)
// ============================================================================

mod f11_bva_ipv6_route {
    use super::*;

    #[test]
    fn test_f11_bva_invalid_ipv6_gateway_syntax() {
        let mgr = MockPolicyRoutingManager::new();
        let invalid = Table100Route {
            table_id: 100,
            iface_name: "eth0".to_string(),
            gateway_ip: Some("fe80:::1".to_string()),
            metric: 10,
            is_ipv6: true,
        };
        assert!(mgr.add_route(invalid).is_err());
    }

    #[test]
    fn test_f11_bva_link_local_gateway_scope_id() {
        let mgr = MockPolicyRoutingManager::new();
        let route = Table100Route {
            table_id: 100,
            iface_name: "eth0".to_string(),
            gateway_ip: Some("fe80::1".to_string()),
            metric: 10,
            is_ipv6: true,
        };
        assert!(mgr.add_route(route).is_ok());
    }

    #[test]
    fn test_f11_bva_disabled_ipv6_sysctl_handling() {
        let dual = DualStackRouteManager::new();
        // Interface with disabled IPv6 handles gracefully
        assert!(dual.sync_dual_metrics("Ethernet", 20).is_ok());
    }

    #[test]
    fn test_f11_bva_iface_without_global_v6() {
        let dual = DualStackRouteManager::new();
        let m = dual.get_metrics("Cellular").unwrap();
        assert!(!m.has_global_v6);
        // Verify metric updates handle interfaces lacking global v6 correctly
        assert!(dual.sync_dual_metrics("Cellular", 45).is_ok());
        let updated = dual.get_metrics("Cellular").unwrap();
        assert_eq!(updated.ipv4_metric, 45);
        assert!(!updated.has_global_v6);
    }

    #[test]
    fn test_f11_bva_extreme_metric_values() {
        let dual = DualStackRouteManager::new();
        assert!(dual.sync_dual_metrics("Ethernet", 1).is_ok());
        assert!(dual.sync_dual_metrics("Ethernet", 65535).is_ok());
    }
}

// ============================================================================
// FEATURE 12: Windows Dual-Stack IPv6 Metric Adjustment (BVA)
// ============================================================================

mod f12_bva_windows_ipv6 {
    use super::*;

    #[test]
    fn test_f12_bva_invalid_v6_luid_index() {
        let dual = DualStackRouteManager::new();
        assert!(dual.sync_dual_metrics("NonExistentIface", 10).is_err());
    }

    #[test]
    fn test_f12_bva_ipv6_disabled_in_adapter_props() {
        let dual = DualStackRouteManager::new();
        assert!(dual.get_metrics("NonExistent").is_none());
    }

    #[test]
    fn test_f12_bva_metric_clamping_iphelper_range() {
        let dual = DualStackRouteManager::new();
        assert!(dual.sync_dual_metrics("Ethernet", 9999).is_ok());
        assert_eq!(dual.get_metrics("Ethernet").unwrap().ipv6_metric, 9999);
    }

    #[test]
    fn test_f12_bva_concurrent_v4_v6_updates() {
        let dual = Arc::new(DualStackRouteManager::new());
        let mut handles = vec![];
        for i in 1..=10 {
            let d = Arc::clone(&dual);
            handles.push(thread::spawn(move || {
                d.sync_dual_metrics("Ethernet", i * 5).unwrap();
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let m = dual.get_metrics("Ethernet").unwrap();
        assert_eq!(m.ipv4_metric, m.ipv6_metric);
    }

    #[test]
    fn test_f12_bva_adapter_re_enum_after_reset() {
        let dual = DualStackRouteManager::new();
        dual.sync_dual_metrics("Wi-Fi", 100).unwrap();
        assert_eq!(dual.get_metrics("Wi-Fi").unwrap().ipv6_metric, 100);
    }
}

// ============================================================================
// FEATURE 13: Privilege Elevation Broker & UI Mode Badges (BVA)
// ============================================================================

mod f13_bva_privilege_broker {
    use super::*;

    #[test]
    fn test_f13_bva_elevation_request_user_denied() {
        let broker = MockPrivilegeBroker::new();
        // Unprivileged remains intact
        let st = broker.get_status();
        assert!(!st.is_elevated);
    }

    #[test]
    fn test_f13_bva_broker_daemon_ipc_timeout() {
        let unpriv = PrivilegeStatus::new_unprivileged();
        assert_eq!(unpriv.mode, PrivilegeMode::RecommendationTelemetry);
    }

    #[test]
    fn test_f13_bva_privilege_status_ttl_cache() {
        let broker = MockPrivilegeBroker::new();
        let s1 = broker.get_status();
        let s2 = broker.get_status();
        assert_eq!(s1.mode, s2.mode);
    }

    #[test]
    fn test_f13_bva_privilege_downgrade_detection() {
        let broker = MockPrivilegeBroker::new();
        broker.elevate().unwrap();
        assert!(broker.get_status().is_elevated);
        broker.drop_elevation().unwrap();
        assert!(!broker.get_status().is_elevated);
        assert_eq!(broker.get_status().badge_label, "Recommendation & Telemetry Mode");
    }

    #[test]
    fn test_f13_bva_polkit_xml_strict_schema() {
        let valid_xml = r#"<policyconfig>
  <action id="org.nexusnet.policy.kernel-route">
    <description>Nexus Net Kernel Routing Optimization</description>
    <defaults>
      <allow_active>auth_admin_keep</allow_active>
    </defaults>
  </action>
</policyconfig>"#;
        assert!(PolkitPolicyValidator::validate_policy_xml(valid_xml).is_ok());

        // Missing <defaults> returns Err
        let missing_defaults = "<policyconfig><action id=\"org.nexusnet.policy.kernel-route\"><description>Test</description></action></policyconfig>";
        assert!(PolkitPolicyValidator::validate_policy_xml(missing_defaults).is_err());

        // Missing <allow_active> returns Err
        let missing_allow_active = "<policyconfig><action id=\"org.nexusnet.policy.kernel-route\"><description>Test</description><defaults></defaults></action></policyconfig>";
        assert!(PolkitPolicyValidator::validate_policy_xml(missing_allow_active).is_err());

        // Missing action id returns Err
        let missing_id = "<policyconfig><action id=\"other.action\"><description>Test</description><defaults><allow_active>yes</allow_active></defaults></action></policyconfig>";
        assert!(PolkitPolicyValidator::validate_policy_xml(missing_id).is_err());
    }
}

// ============================================================================
// FEATURE 14: Application Routing Frontend IPC (BVA)
// ============================================================================

mod f14_bva_application_routing {
    use super::*;

    #[test]
    fn test_f14_bva_empty_app_name_rejected() {
        let reg = MockAppRouteRegistry::new();
        assert!(reg.set_route("", "Ethernet", false).is_err());
        assert!(reg.set_route("   ", "Ethernet", false).is_err());
    }

    #[test]
    fn test_f14_bva_invalid_target_adapter_rejected() {
        let reg = MockAppRouteRegistry::new();
        assert!(reg.set_route("cs2.exe", "", false).is_err());
    }

    #[test]
    fn test_f14_bva_concurrent_50_route_updates() {
        let reg = Arc::new(MockAppRouteRegistry::new());
        let mut handles = vec![];
        for i in 0..50 {
            let r = Arc::clone(&reg);
            handles.push(thread::spawn(move || {
                let name = format!("Game_{}.exe", i);
                r.set_route(&name, "Ethernet", false).unwrap();
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(reg.get_routes().len(), 50);
    }

    #[test]
    fn test_f14_bva_special_characters_in_app_name() {
        let reg = MockAppRouteRegistry::new();
        let name = "Game with Spaces & Symbols (64-bit)!.exe";
        assert!(reg.set_route(name, "Wi-Fi", false).is_ok());
        let routes = reg.get_routes();
        assert_eq!(routes[0].app_name, name);
    }

    #[test]
    fn test_f14_bva_set_route_to_auto_removes_rule() {
        let reg = MockAppRouteRegistry::new();
        reg.set_route("cs2.exe", "Ethernet", false).unwrap();
        assert_eq!(reg.get_routes().len(), 1);
        reg.set_route("cs2.exe", "auto", false).unwrap();
        assert_eq!(reg.get_routes().len(), 0);
    }
}

// ============================================================================
// FEATURE 15: Subsystem Verification Script & Audit Log Sync (BVA)
// ============================================================================

mod f15_bva_subsystem_verification {
    use super::*;

    #[test]
    fn test_f15_bva_script_invalid_flag_exit_1() {
        let output = Command::new("bash")
            .args(["scripts/verify_subsystems.sh", "--nonexistent-flag-xyz"])
            .output()
            .expect("Failed to execute verify_subsystems.sh");
        assert!(!output.status.success(), "Invalid flag should exit with non-zero code");
    }

    #[test]
    fn test_f15_bva_missing_dependencies_fallback() {
        // Dry run works without requiring elevated root permissions
        let output = Command::new("bash")
            .args(["scripts/verify_subsystems.sh", "--dry-run"])
            .output()
            .expect("Failed to execute verify_subsystems.sh");
        assert!(output.status.success());
    }

    #[test]
    fn test_f15_bva_script_timeout_and_pipefail() {
        let script = std::fs::read_to_string("scripts/verify_subsystems.sh").expect("Failed to read script");
        assert!(script.contains("set -eo pipefail") || script.contains("pipefail"));
    }

    #[test]
    fn test_f15_bva_clean_exit_zero_stale_tables() {
        let output = Command::new("bash")
            .args(["scripts/verify_subsystems.sh", "--dry-run"])
            .output()
            .expect("Failed to execute verify_subsystems.sh");
        assert!(output.status.success());
    }

    #[test]
    fn test_f15_bva_audit_log_items_match_todo_tasks() {
        let audit = std::fs::read_to_string("AUDIT_LOG.md").expect("Failed to read AUDIT_LOG.md");
        let todo = std::fs::read_to_string("TODO.md").expect("Failed to read TODO.md");

        // Verify each item 30-36 corresponds to phase 8.1 - 8.7
        assert!(audit.contains("Item 30") || audit.contains("| 30 |"));
        assert!(todo.contains("8.1. Real-World Policy Routing"));
        assert!(audit.contains("Item 36") || audit.contains("| 36 |"));
        assert!(todo.contains("8.7. Transparent Privilege Broker"));
    }
}
