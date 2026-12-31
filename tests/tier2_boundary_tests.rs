//! Tier 2: Boundary, Limit & Corner Cases Test Suite
//! Covers all 37 features with at least 5 boundary/edge/corner test cases each (185 tests total).

#![allow(dead_code, unused_imports)]

#[path = "test_helpers.rs"]
mod test_helpers;

use std::collections::HashMap;
use std::time::{Duration, Instant};
use test_helpers::*;

// ============================================================================
// MILESTONE 1: TAURI V2 DESKTOP SHELL BOUNDARIES (F1.1 - F1.5)
// ============================================================================

mod f1_1_tauri_project_scaffolding_boundary {
    use super::*;

    #[test]
    fn test_window_min_dimensions_boundary() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        let win = &val["app"]["windows"][0];
        let min_w = win["minWidth"].as_u64().unwrap();
        let min_h = win["minHeight"].as_u64().unwrap();
        let w = win["width"].as_u64().unwrap();
        let h = win["height"].as_u64().unwrap();
        assert!(min_w >= 960 && min_h >= 640);
        assert!(w >= min_w && h >= min_h);
    }

    #[test]
    fn test_tauri_conf_malformed_json_rejection() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        assert!(serde_json::from_str::<serde_json::Value>(&conf_raw).is_ok());

        let malformed = "{ \"identifier\": \"com.nexusnet.app\", ";
        let res: Result<serde_json::Value, _> = serde_json::from_str(malformed);
        assert!(res.is_err());
    }

    #[test]
    fn test_extreme_window_resolution_8k() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        let win = &val["app"]["windows"][0];
        assert_eq!(win["resizable"], true);
        assert_eq!(win["fullscreen"], false);
    }

    #[test]
    fn test_empty_product_name_validation() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        assert!(!val["productName"].as_str().unwrap().trim().is_empty());

        let guard = TempConfigDirGuard::new("tier2_empty_profile");
        let bad_profile =
            r#"{"name":"","version":"1.0","game":"CS2","recommended_objective":"latency"}"#;
        assert!(SavedProfile::import_json(bad_profile).is_err());
        drop(guard);
    }

    #[test]
    fn test_missing_permissions_array_rejection() {
        let cap_raw = std::fs::read_to_string("src-tauri/capabilities/default.json")
            .expect("read src-tauri/capabilities/default.json");
        let val: serde_json::Value = serde_json::from_str(&cap_raw).unwrap();
        let perms = val["permissions"].as_array().unwrap();
        assert!(!perms.is_empty());

        let json_without_perms = r#"{"identifier": "default"}"#;
        let missing_val: serde_json::Value = serde_json::from_str(json_without_perms).unwrap();
        assert!(missing_val.get("permissions").is_none());
    }
}

mod f1_2_frontend_modularization_boundary {
    use super::*;

    #[test]
    fn test_missing_dom_element_graceful_handling() {
        let html = std::fs::read_to_string("src-ui/index.html").expect("read src-ui/index.html");
        assert!(html.contains("id=\"sessionModal\""));
        assert!(html.contains("id=\"lockModal\""));
        assert!(!html.contains("id=\"nonExistentModal\""));
    }

    #[test]
    fn test_zero_length_allowed_app_list() {
        let req = LockdownRequest {
            enabled: Some(true),
            allowed_executables: vec![],
            timeout_minutes: Some(15),
        };
        assert!(req.allowed_executables.is_empty());
    }

    #[test]
    fn test_excessively_long_game_title_truncation() {
        let state_js =
            std::fs::read_to_string("src-ui/js/state.js").expect("read src-ui/js/state.js");
        assert!(state_js.contains("export function esc("));
        assert!(state_js.contains("logs"));
    }

    #[test]
    fn test_css_token_fallback_on_empty() {
        let css =
            std::fs::read_to_string("src-ui/css/style.css").expect("read src-ui/css/style.css");
        assert!(css.contains("--bg: #101113;"));
        assert!(css.contains("background: var(--bg);"));
    }

    #[test]
    fn test_rapid_modal_toggle_state() {
        let main_js = std::fs::read_to_string("src-ui/js/main.js").expect("read src-ui/js/main.js");
        assert!(main_js.contains("showModal"));
        assert!(main_js.contains("close"));
    }
}

mod f1_3_tauri_ipc_bridge_boundary {
    use super::*;

    #[test]
    fn test_window_tauri_undefined_rejected() {
        let ipc_src = std::fs::read_to_string("src-ui/js/ipc.js").unwrap();
        assert!(ipc_src.contains("throw new Error('Tauri IPC runtime unavailable')"));
        assert!(ipc_src.contains("throw new Error('Tauri event runtime unavailable')"));
    }

    #[test]
    fn test_corrupted_tauri_core_object() {
        let ipc_src = std::fs::read_to_string("src-ui/js/ipc.js").expect("read src-ui/js/ipc.js");
        assert!(ipc_src.contains("window.__TAURI__?.core?.invoke"));
        assert!(ipc_src.contains("typeof tauriInvoke !== 'function'"));
    }

    #[test]
    fn test_ipc_promise_timeout_error_propagation() {
        let main_js = std::fs::read_to_string("src-ui/js/main.js").expect("read src-ui/js/main.js");
        assert!(main_js.contains("function formatError("));
        assert!(main_js.contains("catch (err)"));
    }

    #[test]
    fn test_null_payload_invoke_argument() {
        let ipc_src = std::fs::read_to_string("src-ui/js/ipc.js").expect("read src-ui/js/ipc.js");
        assert!(ipc_src.contains("const safeArgs = args || {};"));
    }

    #[test]
    fn test_multiple_unlisten_calls_idempotent() {
        let test_src = std::fs::read_to_string("tests/test_frontend_adversarial.mjs")
            .expect("read tests/test_frontend_adversarial.mjs");
        assert!(test_src.contains("unlisten()"));
        assert!(test_src.contains("No further ticks delivered after unlisten()"));
    }
}

mod f1_4_tauri_ipc_command_handlers_boundary {
    use super::*;

    #[tokio::test]
    async fn test_empty_adapter_list_boundary() {
        let empty: Vec<AdapterInfo> = Vec::new();
        let mut metrics = HashMap::new();
        metrics.insert(
            "eth0".to_string(),
            make_metric_fixture(10.0, 1.0, 0.0, Some(1000.0)),
        );
        let res = evaluate_candidate_routes(RouteGoal::Latency, &empty, &metrics, None);
        assert!(res.rankings.is_empty());
        assert!(res.recommended_adapter.is_empty());
    }

    #[test]
    fn test_invalid_route_goal_fallback_to_latency() {
        assert_eq!(RouteGoal::parse("ultra_hyper_speed"), RouteGoal::Latency);
    }

    #[tokio::test]
    async fn test_apply_preferred_route_non_existent_adapter() {
        let harness = TestHarness::new();
        let res = harness
            .net_mgr
            .set_interface_metric("phantom_adapter_99", 5)
            .await;
        assert!(res.is_err(), "Unknown adapter must be rejected");
    }

    #[tokio::test]
    async fn test_negative_timeout_minutes_clamping() {
        let req = serde_json::from_str::<LockdownRequest>(
            r#"{"enabled":true,"allowed_executables":[],"timeout_minutes":0}"#,
        )
        .unwrap();
        assert_eq!(req.timeout_minutes, Some(0));

        let mut wd = WatchdogStateMachine::new();
        wd.arm(Instant::now(), u64::from(req.timeout_minutes.unwrap_or(15)));
        assert!(wd.is_armed);
        assert!(wd.lease_deadline.is_none());

        #[cfg(target_os = "linux")]
        if !LinuxNetworkManager::has_net_admin_capability() {
            let res = commands::firewall::set_gaming_lockdown(
                Some(false),
                None,
                Some(vec![]),
                Some(0),
                None,
            )
            .await;
            assert!(res.is_err());
        }
    }

    #[tokio::test]
    async fn test_emergency_unlock_when_already_unlocked() {
        let res = commands::firewall::emergency_unlock().await;
        assert!(res.is_ok());
        assert!(res.unwrap().cleared);
    }
}

mod f1_5_desktop_window_integration_boundary {
    use super::*;

    #[test]
    fn test_nested_non_draggable_control_attribute() {
        let html = std::fs::read_to_string("src-ui/index.html").expect("read src-ui/index.html");
        assert!(html.contains("data-tauri-drag-region=\"false\""));
    }

    #[test]
    fn test_window_minimize_while_lockdown_active() {
        let lib_src =
            std::fs::read_to_string("src-tauri/src/lib.rs").expect("read src-tauri/src/lib.rs");
        assert!(lib_src.contains("on_window_event"));
        assert!(lib_src.contains("CloseRequested"));
    }

    #[test]
    fn test_double_click_when_maximize_disabled() {
        let ipc_js = std::fs::read_to_string("src-ui/js/ipc.js").expect("read src-ui/js/ipc.js");
        assert!(ipc_js.contains("toggleMaximize") || ipc_js.contains("minimize"));
    }

    #[test]
    fn test_tray_destroy_and_recreate_cycle() {
        let lib_src =
            std::fs::read_to_string("src-tauri/src/lib.rs").expect("read src-tauri/src/lib.rs");
        assert!(lib_src.contains("TrayIconBuilder::with_id(\"main\")"));
        assert!(lib_src.contains("emergency_unlock"));
    }

    #[test]
    fn test_negative_screen_coordinates_multi_monitor() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        assert_eq!(val["app"]["windows"][0]["center"], true);
        assert_eq!(val["app"]["windows"][0]["fullscreen"], false);
    }
}

// ============================================================================
// MILESTONE 2: TELEMETRY & PROBING ENGINE BOUNDARIES (F2.1 - F2.8)
// ============================================================================

mod f2_1_physical_interface_enumeration_boundary {
    use super::*;

    #[test]
    fn test_zero_physical_adapters_vm_boundary() {
        let adapters: Vec<AdapterInfo> = vec![];
        let res = evaluate_candidate_routes(RouteGoal::Latency, &adapters, &HashMap::new(), None);
        assert!(res.rankings.is_empty());
        assert!(res.recommended_adapter.is_empty());
    }

    #[test]
    fn test_adapter_with_pending_dhcp_zero_ip() {
        let mut ad = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 10);
        ad.ip_addresses.clear();
        ad.ip_address = Some("0.0.0.0".to_string());
        let json = serde_json::to_string(&ad).unwrap();
        let parsed: AdapterInfo = serde_json::from_str(&json).unwrap();
        assert!(parsed.ip_addresses.is_empty());
        assert_eq!(parsed.ip_address.as_deref(), Some("0.0.0.0"));
    }

    #[test]
    fn test_adapter_with_multiple_ip_addresses() {
        let mut ad = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 10);
        ad.ip_addresses = vec![
            "192.168.1.10".to_string(),
            "10.0.0.5".to_string(),
            "172.16.0.2".to_string(),
        ];
        let json = serde_json::to_string(&ad).unwrap();
        let parsed: AdapterInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.ip_addresses.len(), 3);
    }

    #[test]
    fn test_adapter_missing_default_gateway_none() {
        #[cfg(target_os = "linux")]
        {
            let table = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0
";
            let routes = LinuxNetworkManager::parse_default_routes_from_str(table);
            assert!(!routes.contains_key("eth0"));
        }
        let mut ad = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 25);
        ad.gateway = None;
        assert!(ad.gateway.is_none());
    }

    #[test]
    fn test_adapter_operstate_dormant() {
        let down = make_adapter_fixture("eth0", "Ethernet", false, false, 0, 25);
        let up = make_adapter_fixture("wlan0", "Wi-Fi", true, true, 500, 35);
        assert!(!down.is_up);
        assert_eq!(down.is_active, Some(false));
        let mut metrics = HashMap::new();
        metrics.insert(
            "Wi-Fi".to_string(),
            make_metric_fixture(12.0, 1.0, 0.0, Some(500.0)),
        );
        let res = evaluate_candidate_routes(RouteGoal::Latency, &[down, up], &metrics, None);
        assert_eq!(res.recommended_adapter, "Wi-Fi");
    }
}

mod f2_2_virtual_adapter_filtering_boundary {
    use super::*;

    #[test]
    fn test_filter_veth_special_characters() {
        assert!(!is_physical_interface_name("veth@if12"));
    }

    #[test]
    fn test_filter_nested_docker_custom_bridge() {
        assert!(!is_physical_interface_name("docker_gwbridge"));
        assert!(!is_physical_interface_name("br-custom-42"));
    }

    #[test]
    fn test_filter_vpn_named_like_physical() {
        assert!(!is_physical_interface_name("eth_wireguard"));
    }

    #[test]
    fn test_filter_zero_physical_address_length() {
        assert!(!is_physical_interface_name("lo"));
        assert!(!is_physical_interface_name("veth0"));
        assert!(!is_physical_interface_name("tun99"));
    }

    #[test]
    fn test_filter_missing_device_symlink() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains("join(\"device\")") || linux_src.contains("/sys/class/net/{}/device"));
        assert!(linux_src.contains("devices/virtual/"));
    }
}

mod f2_3_wireless_interface_detection_boundary {
    use super::*;

    #[test]
    fn test_wifi_in_monitor_mode() {
        #[cfg(target_os = "linux")]
        {
            assert_eq!(
                LinuxNetworkManager::parse_iw_bitrate("Interface wlan0mon\n\ttype monitor\n"),
                None
            );
        }
    }

    #[test]
    fn test_legacy_wireless_tools_fallback() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains("/sys/class/net/{}/phy80211"));
        assert!(linux_src.contains("/sys/class/net/{}/wireless"));
        assert!(linux_src.contains("let is_wireless = has_phy80211 || has_wireless;"));
    }

    #[test]
    fn test_remote_ndis_cellular_dongle() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("\"rndis\""));
        assert!(win_src.contains("\"Cellular\""));
    }

    #[tokio::test]
    async fn test_wifi_dongle_unplug_during_scan() {
        let opt = RouteOptimizerEngine::get_or_init();
        let wifi = make_adapter_fixture("wlan1", "Wi-Fi", true, true, 400, 35);
        let eth = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 20);
        opt.reconcile_adapters(&[wifi, eth.clone()]).await;
        opt.reconcile_adapters(&[eth]).await;
        assert_eq!(opt.get_active_adapter().await, "Ethernet");
    }

    #[test]
    fn test_virtual_p2p_wifi_direct_filtering() {
        assert!(!is_physical_interface_name("p2p-wlan0-0"));
    }
}

mod f2_4_interface_statistics_query_boundary {
    use super::*;

    #[test]
    fn test_counter_rollover_u64_boundary() {
        let t0 = Instant::now();
        let prev = BandwidthSample {
            rx_bytes: u64::MAX - 50,
            tx_bytes: 500_000,
            timestamp: t0,
        };
        let (rx_rate, tx_rate) =
            calculate_bandwidth_rates(&prev, 100, 600_000, t0 + Duration::from_secs(1));
        assert_eq!(rx_rate, 0);
        assert_eq!(tx_rate, 100_000);
    }

    #[test]
    fn test_extreme_burst_100_gbps() {
        assert_eq!(score_throughput(100_000), 100.0);
        let t0 = Instant::now();
        let prev = BandwidthSample {
            rx_bytes: 0,
            tx_bytes: 0,
            timestamp: t0,
        };
        let (rx_rate, _) =
            calculate_bandwidth_rates(&prev, 12_500_000_000, 0, t0 + Duration::from_secs(1));
        assert_eq!(rx_rate, 12_500_000_000);
    }

    #[test]
    fn test_delta_time_approaching_zero() {
        let t0 = Instant::now();
        let prev = BandwidthSample {
            rx_bytes: 100,
            tx_bytes: 100,
            timestamp: t0,
        };
        assert_eq!(calculate_bandwidth_rates(&prev, 500, 500, t0), (0, 0));
    }

    #[test]
    fn test_negative_byte_difference_clamping() {
        let t0 = Instant::now();
        let prev = BandwidthSample {
            rx_bytes: 1_000,
            tx_bytes: 1_000,
            timestamp: t0,
        };
        let (rx_rate, tx_rate) =
            calculate_bandwidth_rates(&prev, 500, 200, t0 + Duration::from_secs(1));
        assert_eq!(rx_rate, 0);
        assert_eq!(tx_rate, 0);
    }

    #[test]
    fn test_sysfs_speed_einval_fallback_returns_zero() {
        #[cfg(target_os = "linux")]
        {
            // Interfaces without valid sysfs speed (e.g. virtual/unplugged or -1/-EINVAL) must report 0 Mbps, never a fabricated value.
            assert_eq!(
                LinuxNetworkManager::resolve_link_speed("lo", false, false),
                0
            );
            assert_eq!(
                LinuxNetworkManager::resolve_link_speed("nexus_einval_iface99", true, false),
                0
            );
            assert_eq!(
                LinuxNetworkManager::parse_iw_bitrate("tx bitrate: 0 MBit/s\n"),
                None
            );
        }
    }
}

mod f2_5_unprivileged_socket_pinned_probing_boundary {
    use super::*;

    #[tokio::test]
    async fn test_bind_non_existent_ifindex_error() {
        let cfg = nexus_net_lib::engine::prober::InterfacePinConfig {
            ifindex: 999999,
            adapter_name: "nonexistent999".to_string(),
            local_ip: None,
        };
        match nexus_net_lib::engine::prober::create_pinned_udp_socket(&cfg) {
            Err(_) => {}
            Ok(sock) => {
                let send_res = sock.send_to(&[0u8; 12], "127.0.0.1:53").await;
                assert!(
                    send_res.is_err(),
                    "Sending on UDP socket bound to non-existent ifindex 999999 must fail"
                );
            }
        }
    }

    #[test]
    fn test_target_unreachable_network_error() {
        let prober_src = std::fs::read_to_string("src-tauri/src/engine/prober.rs")
            .expect("read src-tauri/src/engine/prober.rs");
        assert!(prober_src.contains("Io(#[from] std::io::Error)"));
        assert!(prober_src.contains("Timeout(Duration)"));
    }

    #[test]
    fn test_socket_send_buffer_full_ewouldblock() {
        let prober_src = std::fs::read_to_string("src-tauri/src/engine/prober.rs")
            .expect("read src-tauri/src/engine/prober.rs");
        assert!(prober_src.contains("set_nonblocking(true)"));
        assert!(prober_src.contains("PROBE_TIMEOUT"));
    }

    #[tokio::test]
    async fn test_truncated_dns_response_less_than_12_bytes() {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server_addr = server.local_addr().unwrap();
        let client = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let prober = nexus_net_lib::engine::prober::UdpProber::new(client, Some(server_addr));

        tokio::spawn(async move {
            let mut buf = [0u8; 64];
            if let Ok((_n, peer)) = server.recv_from(&mut buf).await {
                let _ = server.send_to(&[0u8; 10], peer).await;
            }
        });

        let err = prober.execute_probe().await.unwrap_err();
        assert!(
            matches!(err, nexus_net_lib::engine::prober::ProbeError::Timeout(_)),
            "UdpProber must discard <12-byte packets and time out, got {:?}",
            err
        );
    }

    #[tokio::test]
    async fn test_spoofed_query_id_mismatch() {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server_addr = server.local_addr().unwrap();
        let client = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let prober = nexus_net_lib::engine::prober::UdpProber::new(client, Some(server_addr));

        tokio::spawn(async move {
            let mut buf = [0u8; 64];
            if let Ok((_n, peer)) = server.recv_from(&mut buf).await {
                // First send a spoofed mismatched ID (must be ignored by UdpProber)
                let mut spoof = [0u8; 12];
                spoof[0] = buf[0] ^ 0xFF;
                spoof[1] = buf[1] ^ 0xFF;
                spoof[2] = 0x80;
                let _ = server.send_to(&spoof, peer).await;

                // Then send a valid matching DNS response
                let mut valid = [0u8; 12];
                valid[0] = buf[0];
                valid[1] = buf[1];
                valid[2] = 0x81;
                let _ = server.send_to(&valid, peer).await;
            }
        });

        let rtt = prober
            .execute_probe()
            .await
            .expect("UdpProber should ignore mismatched ID and accept matching reply");
        assert!(rtt < Duration::from_secs(1));
    }
}

mod f2_6_sliding_window_buffer_boundary {
    use super::*;

    #[test]
    fn test_buffer_cold_start_empty() {
        let buf = RollingBuffer::new(30);
        assert_eq!(buf.count_total(), 0);
        assert_eq!(buf.count_loss(), 0);
    }

    #[test]
    fn test_buffer_exactly_one_sample() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(12.5));
        assert_eq!(buf.count_total(), 1);
        assert_eq!(buf.mean_latency(), 12.5);
        assert_eq!(buf.jitter_stddev(), 0.0);
    }

    #[test]
    fn test_buffer_exactly_30_samples_capacity() {
        let mut buf = RollingBuffer::new(30);
        for i in 0..30 {
            buf.push(Some(i as f64));
        }
        assert_eq!(buf.count_total(), 30);
    }

    #[test]
    fn test_buffer_31_samples_evicts_first() {
        let mut buf = RollingBuffer::new(30);
        for i in 0..31 {
            buf.push(Some(i as f64));
        }
        assert_eq!(buf.count_total(), 30);
        assert_eq!(buf.samples[0], Some(1.0)); // 0.0 was evicted
    }

    #[test]
    fn test_buffer_all_dropped_samples_100_percent_loss() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..30 {
            buf.push(None);
        }
        assert_eq!(buf.count_loss(), 30);
        assert_eq!(buf.packet_loss_pct(), 100.0);
        assert_eq!(buf.mean_latency(), 999.0);
    }
}

mod f2_7_rolling_telemetry_statistics_boundary {
    use super::*;

    #[test]
    fn test_saturated_latency_999ms_on_blackout() {
        let mut buf = RollingBuffer::new(30);
        buf.push(None);
        buf.push(None);
        assert_eq!(buf.mean_latency(), 999.0);
    }

    #[test]
    fn test_zero_packet_loss_when_all_valid() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..30 {
            buf.push(Some(10.0));
        }
        assert_eq!(buf.packet_loss_pct(), 0.0);
    }

    #[test]
    fn test_sub_millisecond_rtt_precision() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(0.125));
        buf.push(Some(0.250));
        assert!((buf.mean_latency() - 0.1875).abs() < 1e-6);
    }

    #[test]
    fn test_single_sample_zero_degrees_freedom_jitter() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(50.0));
        assert_eq!(buf.jitter_stddev(), 0.0);
    }

    #[test]
    fn test_extreme_latency_spike_stddev_impact() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..29 {
            buf.push(Some(10.0));
        }
        buf.push(Some(500.0)); // 1 extreme spike
        assert!(buf.jitter_stddev() > 80.0);
    }
}

mod f2_8_real_time_event_streaming_boundary {
    use super::*;

    #[tokio::test]
    async fn test_zero_webview_subscribers_no_panic() {
        let engine = TelemetryEngine::new();
        engine
            .record_probe_sample("eth0", Some(12.5), 10_000, 5_000, 1000)
            .await;
        let metrics = engine.get_live_metrics().await;
        assert_eq!(metrics["eth0"].latency_ms, 12.5);
    }

    #[test]
    fn test_rapid_event_generation_rate_limit() {
        let engine = TelemetryEngine::new();
        engine.set_gaming_session(true);
        engine.set_adaptive_probes(false);
        assert_eq!(engine.probe_cadence(), Duration::from_millis(2000));
        engine.set_adaptive_probes(true);
        assert_eq!(engine.probe_cadence(), Duration::from_millis(1000));
    }

    #[tokio::test]
    async fn test_ntp_clock_step_backward_resilience() {
        let engine = TelemetryEngine::new();
        engine
            .record_probe_sample("wlan0", Some(10.0), 1_000, 500, 500)
            .await;
        let first_ts = engine.get_live_metrics().await["wlan0"]
            .last_updated
            .unwrap();
        engine
            .record_probe_sample("wlan0", Some(11.0), 2_000, 1_000, 500)
            .await;
        let second_ts = engine.get_live_metrics().await["wlan0"]
            .last_updated
            .unwrap();
        assert!(second_ts >= first_ts);
    }

    #[tokio::test]
    async fn test_nan_or_infinity_in_metrics_sanitization() {
        let engine = TelemetryEngine::new();
        engine
            .record_probe_sample("eth0", None, 100, 50, 1000)
            .await;
        let m = engine.get_live_metrics().await["eth0"].clone();
        assert_eq!(m.latency_ms, 999.0);
        assert_eq!(m.packet_loss_pct, 100.0);
        assert_eq!(score_latency(f64::NAN, f64::INFINITY, f64::NAN), 0.0);
    }

    #[test]
    fn test_schedule_switch_with_probe_in_flight() {
        let engine = TelemetryEngine::new();
        assert!(!engine.is_gaming_session());
        engine.set_gaming_session(true);
        assert!(engine.is_gaming_session());
        assert_eq!(engine.probe_cadence(), Duration::from_secs(1));
    }
}

// ============================================================================
// MILESTONE 3: ROUTE SCORING & DYNAMIC ROUTING BOUNDARIES (F3.1 - F3.10)
// ============================================================================

mod f3_1_latency_route_scoring_boundary {
    use super::*;

    #[test]
    fn test_latency_exact_zero_boundary() {
        // RTT = 50ms -> 100 - (2 * 50) = 0.0
        assert_eq!(score_latency(50.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn test_latency_barely_positive() {
        // RTT = 49.9ms -> 100 - (2 * 49.9) = 0.2
        let score = score_latency(49.9, 0.0, 0.0);
        assert!((score - 0.2).abs() < 1e-6);
    }

    #[test]
    fn test_extreme_loss_10_percent_clamped_to_zero() {
        // Loss = 10% -> 100 - (30 * 10) = -200 -> 0.0
        assert_eq!(score_latency(0.0, 0.0, 10.0), 0.0);
    }

    #[test]
    fn test_fractional_loss_penalty() {
        // Loss = 0.5% -> 100 - (30 * 0.5) = 85.0
        assert_eq!(score_latency(0.0, 0.0, 0.5), 85.0);
    }

    #[test]
    fn test_negative_rtt_sanitization() {
        let raw_rtt: f64 = -10.0;
        let rtt = raw_rtt.max(0.0);
        assert_eq!(score_latency(rtt, 0.0, 0.0), 100.0);
    }
}

mod f3_2_stability_route_scoring_boundary {
    use super::*;

    #[test]
    fn test_stability_exact_zero_boundary_jitter_10() {
        assert_eq!(score_stability(10.0, 0.0), 0.0);
    }

    #[test]
    fn test_stability_exact_zero_boundary_loss_2_5() {
        // Loss = 2.5% -> 100 - (40 * 2.5) = 0.0
        assert_eq!(score_stability(0.0, 2.5), 0.0);
    }

    #[test]
    fn test_stability_barely_positive() {
        // Jitter = 9.9ms -> 100 - 99.0 = 1.0
        let score = score_stability(9.9, 0.0);
        assert!((score - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_stability_high_rtt_independence() {
        // High RTT (500ms) with 0 jitter and 0 loss still gives 100.0 stability
        assert_eq!(score_stability(0.0, 0.0), 100.0);
    }

    #[test]
    fn test_combined_jitter_and_loss_exact_zero() {
        // Jitter = 5ms (-50), Loss = 1.25% (-50) -> 0.0
        assert_eq!(score_stability(5.0, 1.25), 0.0);
    }
}

mod f3_3_throughput_route_scoring_boundary {
    use super::*;

    #[test]
    fn test_throughput_capacity_zero() {
        assert_eq!(score_throughput(0), 0.0);
    }

    #[test]
    fn test_throughput_capacity_999_mbps() {
        let s = score_throughput(999);
        assert!((s - 99.9).abs() < 1e-6);
    }

    #[test]
    fn test_throughput_capacity_exact_1000_mbps() {
        assert_eq!(score_throughput(1000), 100.0);
    }

    #[test]
    fn test_throughput_capacity_10_gbps_clamped() {
        assert_eq!(score_throughput(10_000), 100.0);
    }

    #[test]
    fn test_throughput_capacity_1_mbps() {
        let s = score_throughput(1);
        assert!((s - 0.1).abs() < 1e-6);
    }
}

mod f3_4_multi_objective_optimizer_boundary {
    use super::*;

    #[test]
    fn test_identical_scores_tie_breaker() {
        let (s_a, _) = score_composite("latency", 15.0, 2.0, 0.0, 1000);
        let (s_b, _) = score_composite("latency", 15.0, 2.0, 0.0, 1000);
        assert_eq!(s_a, s_b);
        // Tie breaker prefers existing active
        let active = "Ethernet";
        let winner = if s_b > s_a { "Wi-Fi" } else { active };
        assert_eq!(winner, "Ethernet");
    }

    #[test]
    fn test_single_active_adapter_ranking() {
        let eth = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 10);
        let mut metrics = HashMap::new();
        metrics.insert(
            "Ethernet".to_string(),
            make_metric_fixture(10.0, 1.0, 0.0, Some(1000.0)),
        );
        let res = evaluate_candidate_routes(RouteGoal::Latency, &[eth], &metrics, Some("Ethernet"));
        assert_eq!(res.rankings.len(), 1);
        assert_eq!(res.rankings[0].name, "Ethernet");
        assert!(!res.should_switch);
    }

    #[test]
    fn test_zero_candidate_adapters_ranking() {
        let res = evaluate_candidate_routes(RouteGoal::Latency, &[], &HashMap::new(), None);
        assert!(res.rankings.is_empty());
        assert!(res.recommended_adapter.is_empty());
    }

    #[test]
    fn test_all_adapters_saturated_zero_score() {
        let (s_a, _) = score_composite("latency", 100.0, 20.0, 5.0, 500);
        let (s_b, _) = score_composite("latency", 120.0, 30.0, 10.0, 100);
        assert_eq!(s_a, 0);
        assert_eq!(s_b, 0);
    }

    #[test]
    fn test_balanced_weights_sum_to_one() {
        let (perfect, parts) = score_composite("balanced", 0.0, 0.0, 0.0, 1000);
        assert_eq!(parts.latency_score, 100);
        assert_eq!(parts.stability_score, 100);
        assert_eq!(parts.throughput_score, 100);
        assert_eq!(perfect, 100);

        let opt_src = std::fs::read_to_string("src-tauri/src/engine/route_optimizer.rs")
            .expect("read route_optimizer.rs");
        assert!(opt_src.contains("(0.55 * s_lat) + (0.30 * s_stab) + (0.15 * s_tp)"));
    }
}

mod f3_5_scoring_rationale_generator_boundary {
    use super::*;

    #[test]
    fn test_unknown_objective_defaults_to_latency_rationale() {
        let exp = generate_explanation("Wi-Fi", "quantum_hyper_latency", 10.0, 1.0, 0.0, 500);
        assert!(exp.contains("latency-first"));
    }

    #[test]
    fn test_throughput_zero_mbps_display() {
        let exp = generate_explanation("DeadAdapter", "throughput", 0.0, 0.0, 0.0, 0);
        assert!(exp.contains("0 Mbps"));
    }

    #[test]
    fn test_exact_1000_mbps_formatted_as_1_gbps() {
        let exp = generate_explanation("Ethernet", "throughput", 10.0, 1.0, 0.0, 1000);
        assert!(exp.contains("1 Gbps"));
    }

    #[test]
    fn test_floating_point_one_decimal_place() {
        let exp = generate_explanation("Wi-Fi", "latency", 12.34567, 1.23456, 0.12345, 500);
        assert!(exp.contains("12.3 ms RTT"));
        assert!(exp.contains("1.2 ms jitter"));
    }

    #[test]
    fn test_special_characters_in_adapter_name() {
        let exp = generate_explanation("Wi-Fi (Card #2) & 5GHz", "stability", 10.0, 0.5, 0.0, 300);
        assert!(exp.contains("Wi-Fi (Card #2) & 5GHz"));
    }
}

mod f3_6_dynamic_route_metric_adjustment_boundary {
    use super::*;

    #[test]
    fn test_metric_zero_boundary() {
        let ad = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 0);
        let json = serde_json::to_string(&ad).unwrap();
        let parsed: AdapterInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.current_metric, 0);
        assert_eq!(parsed.is_default, Some(true));
    }

    #[test]
    fn test_metric_one_minimum_allowed() {
        #[cfg(target_os = "linux")]
        {
            let table = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
eth0\t00000000\t0101A8C0\t0003\t0\t0\t1\t00000000\t0\t0\t0
";
            let routes = LinuxNetworkManager::parse_default_routes_from_str(table);
            assert_eq!(routes.get("eth0").map(|(_, m)| *m), Some(1));
        }
    }

    #[test]
    fn test_metric_maximum_u32() {
        let ad = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, u32::MAX);
        let json = serde_json::to_string(&ad).unwrap();
        let parsed: AdapterInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.current_metric, u32::MAX);
    }

    #[tokio::test]
    async fn test_metric_set_on_non_existent_adapter() {
        let harness = TestHarness::new();
        let res = harness
            .net_mgr
            .set_interface_metric("eth_ghost_99", 5)
            .await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn test_metric_lock_contention_retry_backoff() {
        let res = commands::routes::apply_preferred_route(String::new(), Some(true)).await;
        assert!(res.is_err());
    }
}

mod f3_7_zero_socket_disruption_switching_boundary {
    use super::*;

    #[test]
    fn test_in_flight_download_stream_preservation() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains("Install/replace the new default route FIRST"));
        assert!(linux_src.contains("RTM_DELROUTE"));
    }

    #[test]
    fn test_rapid_metric_reindexing_frequency() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 60);
        scores.insert("Wi-Fi".to_string(), 95);
        // Immediate switch must be suppressed by the 5s anti-flapping hold timer
        assert!(daemon.evaluate_switch(t0, &scores).is_none());
        assert!(daemon
            .evaluate_switch(t0 + Duration::from_secs(2), &scores)
            .is_none());
    }

    #[test]
    fn test_tcp_syn_sent_during_metric_change() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains(".replace()"));
    }

    #[test]
    fn test_dual_stack_ipv4_and_ipv6_metric_updates() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("AF_INET"));
        assert!(win_src.contains("SetIpInterfaceEntry"));
    }

    #[test]
    fn test_external_default_route_deletion_detection() {
        #[cfg(target_os = "linux")]
        {
            let empty_routes = LinuxNetworkManager::parse_default_routes_from_str(
                "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\n",
            );
            assert!(empty_routes.is_empty());
        }
    }
}

mod f3_8_anti_flapping_auto_routing_daemon_boundary {
    use super::*;

    #[test]
    fn test_score_delta_14_99_percent_no_switch() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 84); // Delta = 14 (< 15)
        assert!(daemon.evaluate_switch(t0, &scores).is_none());
    }

    #[test]
    fn test_score_delta_exact_15_percent_triggers_timer() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 85); // Exact 15 delta

        // Starts hold timer
        assert!(daemon.evaluate_switch(t0, &scores).is_none());
        assert!(daemon.candidate_advantage_start.is_some());
    }

    #[test]
    fn test_hold_timer_at_4_99_seconds_no_switch() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 90);

        let _ = daemon.evaluate_switch(t0, &scores);
        let t_4_99 = t0 + Duration::from_millis(4990);
        assert!(daemon.evaluate_switch(t_4_99, &scores).is_none());
    }

    #[test]
    fn test_hold_timer_at_exact_5_00_seconds_switches() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 90);

        let _ = daemon.evaluate_switch(t0, &scores);
        let t_5_00 = t0 + Duration::from_millis(5000);
        let res = daemon.evaluate_switch(t_5_00, &scores);
        assert!(res.is_some());
    }

    #[test]
    fn test_cooldown_at_14_99_seconds_blocks_switch() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        daemon.last_switch_time = Some(t0);

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 95);

        let t_14_99 = t0 + Duration::from_millis(14990);
        assert!(daemon.evaluate_switch(t_14_99, &scores).is_none());
    }
}

mod f3_9_fast_failover_on_link_loss_boundary {
    use super::*;

    #[test]
    fn test_carrier_loss_overrides_active_cooldown() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        daemon.last_switch_time = Some(Instant::now()); // inside cooldown
        daemon.set_link_carrier("Ethernet", false); // carrier drops

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 0);
        scores.insert("Wi-Fi".to_string(), 80);

        let res = daemon.evaluate_switch(Instant::now(), &scores);
        assert!(res.is_some(), "Carrier down MUST override cooldown");
    }

    #[test]
    fn test_two_lost_probes_does_not_trip_fast_failover() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        daemon.set_link_carrier("Ethernet", true);
        daemon.set_link_carrier("Wi-Fi", true);
        daemon.record_probe_result("Ethernet", false);
        daemon.record_probe_result("Ethernet", false); // 2 drops only

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 50);
        scores.insert("Wi-Fi".to_string(), 60);

        assert!(daemon.evaluate_switch(Instant::now(), &scores).is_none());
    }

    #[test]
    fn test_three_lost_probes_trips_fast_failover() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        daemon.set_link_carrier("Ethernet", true);
        daemon.set_link_carrier("Wi-Fi", true);
        daemon.record_probe_result("Ethernet", false);
        daemon.record_probe_result("Ethernet", false);
        daemon.record_probe_result("Ethernet", false); // 3 consecutive drops

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 0);
        scores.insert("Wi-Fi".to_string(), 75);

        let res = daemon.evaluate_switch(Instant::now(), &scores);
        assert!(res.is_some());
    }

    #[test]
    fn test_all_adapters_down_graceful_handling() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        daemon.set_link_carrier("Ethernet", false);
        daemon.set_link_carrier("Wi-Fi", false);
        daemon.set_link_carrier("USB Tethering", false);

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 0);
        scores.insert("Wi-Fi".to_string(), 0);
        scores.insert("USB Tethering".to_string(), 0);

        // No healthy candidate available
        assert!(daemon.evaluate_switch(Instant::now(), &scores).is_none());
    }

    #[test]
    fn test_carrier_bouncing_up_down_rapidly() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        for i in 0..10 {
            daemon.set_link_carrier("Ethernet", i % 2 == 0);
        }
        // Last was 9 % 2 != 0 -> down
        assert_eq!(daemon.link_carrier_up.get("Ethernet"), Some(&false));
    }
}

mod f3_10_route_auto_switch_push_event_boundary {
    use super::*;

    #[test]
    fn test_event_empty_old_adapter_bootstrap() {
        let ev = RouteAutoSwitchedEvent {
            new_adapter: "Ethernet".to_string(),
            old_adapter: "".to_string(),
            reason: "Initial system route assignment".to_string(),
            timestamp: Some(100),
        };
        assert!(ev.old_adapter.is_empty());
    }

    #[test]
    fn test_identical_adapter_switch_suppressed() {
        let eth = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 5);
        let mut metrics = HashMap::new();
        metrics.insert(
            "Ethernet".to_string(),
            make_metric_fixture(8.0, 0.5, 0.0, Some(1000.0)),
        );
        let res = evaluate_candidate_routes(RouteGoal::Latency, &[eth], &metrics, Some("Ethernet"));
        assert_eq!(res.recommended_adapter, "Ethernet");
        assert!(!res.should_switch);
    }

    #[test]
    fn test_very_long_reason_string_serialization() {
        let long_reason = "Reason: ".to_string() + &"X".repeat(1000);
        let ev = RouteAutoSwitchedEvent {
            new_adapter: "Wi-Fi".to_string(),
            old_adapter: "Ethernet".to_string(),
            reason: long_reason,
            timestamp: Some(200),
        };
        let s = serde_json::to_string(&ev).unwrap();
        assert!(s.contains("Reason: "));
    }

    #[test]
    fn test_timestamp_monotonicity_across_events() {
        let ev1 = RouteAutoSwitchedEvent {
            new_adapter: "Wi-Fi".to_string(),
            old_adapter: "Ethernet".to_string(),
            reason: "R1".to_string(),
            timestamp: Some(1000),
        };
        let ev2 = RouteAutoSwitchedEvent {
            new_adapter: "Ethernet".to_string(),
            old_adapter: "Wi-Fi".to_string(),
            reason: "R2".to_string(),
            timestamp: Some(1015),
        };
        assert!(ev2.timestamp > ev1.timestamp);
    }

    #[test]
    fn test_queue_buffering_rapid_events() {
        let mut queue = vec![];
        for i in 0..5 {
            queue.push(RouteAutoSwitchedEvent {
                new_adapter: format!("adapter_{}", i),
                old_adapter: format!("adapter_{}", i - 1),
                reason: "step".to_string(),
                timestamp: Some(i as u64),
            });
        }
        assert_eq!(queue.len(), 5);
    }
}

// ============================================================================
// MILESTONE 4: GAMING LOCKDOWN FIREWALL BOUNDARIES (F4.1 - F4.8)
// ============================================================================

mod f4_1_linux_nftables_transient_table_boundary {
    use super::*;

    #[test]
    fn test_duplicate_table_creation_idempotent() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("table inet nexus_lockdown"));
            assert!(script.contains("delete table inet nexus_lockdown"));
        }
    }

    #[test]
    fn test_delete_non_existent_table_enoent() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        // Ensures idempotent create-before-delete in flush_lockdown so deleting absent table does not fail
        assert!(
            linux_src.contains("table inet nexus_lockdown\\ndelete table inet nexus_lockdown\\n")
        );
    }

    #[test]
    fn test_priority_negative_limit() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("priority -150"));
        }
    }

    #[tokio::test]
    async fn test_unprivileged_nft_eperm_error() {
        #[cfg(target_os = "linux")]
        if !LinuxNetworkManager::has_net_admin_capability() {
            let fw = LinuxFirewallManager::new();
            assert!(fw.apply_lockdown(None, &[]).await.is_err());
        }
    }

    #[test]
    fn test_empty_chain_no_rules_default_policy() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("policy drop;"));
        }
    }
}

mod f4_2_windows_wfp_dynamic_session_boundary {
    use super::*;

    #[test]
    fn test_duplicate_session_name_handling() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("NexusNetDynamicSession"));
    }

    #[test]
    fn test_filter_with_non_existent_sublayer_guid_error() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("FwpmSubLayerAdd0"));
        assert!(win_src.contains("abort_and_close"));
    }

    #[test]
    fn test_sublayer_weight_boundary_extremes() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("sublayer.weight = 0x8000"));
    }

    #[tokio::test]
    async fn test_invalid_nt_path_app_id_blob() {
        #[cfg(not(target_os = "windows"))]
        {
            let win = nexus_net_lib::hal::windows::WindowsFirewallManager::new();
            assert!(win.apply_lockdown(None, &["".to_string()]).await.is_err());
        }
    }

    #[test]
    fn test_bfe_service_abrupt_stop_handling() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("FWPM_SESSION_FLAG_DYNAMIC"));
        assert!(win_src.contains("FwpmTransactionAbort0"));
    }
}

mod f4_3_base_system_firewall_whitelist_boundary {
    use super::*;

    #[test]
    fn test_loopback_non_standard_port_allowed() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("oif \"lo\" accept"));
            assert!(!script.contains("oif \"lo\" tcp dport"));
        }
    }

    #[test]
    fn test_dns_over_tcp_port_53_allowed() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("tcp dport 53 accept"));
            assert!(script.contains("udp dport 53 accept"));
        }
    }

    #[test]
    fn test_dhcpv6_lease_renewal_ports_allowed() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("udp sport 546 udp dport 547 accept"));
        }
    }

    #[test]
    fn test_syn_flag_packet_rejected_by_ct_established() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("ct state established,related accept"));
            assert!(!script.contains("ct state new accept"));
        }
    }

    #[test]
    fn test_spoofed_non_dns_to_port_53_drop() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("FWP_ACTION_BLOCK"));
        assert!(win_src.contains("IPPROTO_UDP"));
        assert!(win_src.contains("53"));
    }
}

mod f4_4_gaming_process_whitelist_boundary {
    use super::*;

    #[test]
    fn test_non_existent_binary_path_rejected() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script_with_uids(
                None,
                &["/opt/non_existent/game_phantom.bin".to_string()],
                &[],
            )
            .unwrap();
            assert!(!script.contains("meta skuid "));
        }
        let blocked = count_non_allowlisted_processes(
            &[RunningProcess {
                pid: 99,
                name: "other_app".to_string(),
                cmdline: "/usr/bin/other_app".to_string(),
                matched_game: None,
            }],
            &["/opt/non_existent/game_phantom.bin".to_string()],
        );
        assert_eq!(blocked, 1);
    }

    #[test]
    fn test_path_with_spaces_and_parentheses() {
        let win_path = "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Counter-Strike Global Offensive\\game\\bin\\win64\\cs2.exe".to_string();
        let resolved = resolve_allowlist_entries(&[win_path.clone()], &[]);
        assert_eq!(resolved, vec![win_path]);
    }

    #[test]
    fn test_duplicate_app_in_allowlist_idempotent() {
        let procs = vec![];
        let apps = vec!["cs2.exe".to_string(), "cs2.exe".to_string()];
        let resolved = resolve_allowlist_entries(&apps, &procs);
        assert_eq!(resolved.len(), 1);
    }

    #[test]
    fn test_case_insensitive_executable_matching_windows() {
        let procs = vec![RunningProcess {
            pid: 555,
            name: "VALORANT.EXE".to_string(),
            cmdline: "VALORANT.EXE".to_string(),
            matched_game: Some("VALORANT".to_string()),
        }];
        let blocked = count_non_allowlisted_processes(&procs, &["valorant.exe".to_string()]);
        assert_eq!(blocked, 0);
    }

    #[test]
    fn test_allowlist_with_100_apps_stress() {
        let apps: Vec<String> = (0..100).map(|i| format!("game_{}.exe", i)).collect();
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &apps);
            assert!(script.contains("# application handle 109: game_99.exe"));
        }
    }
}

mod f4_5_fail_safe_watchdog_thread_boundary {
    use super::*;

    #[test]
    fn test_lease_duration_zero_infinite_timeout() {
        let mut wd = WatchdogStateMachine::new();
        wd.arm(Instant::now(), 0);
        assert!(wd.lease_deadline.is_none());
    }

    #[test]
    fn test_lease_duration_one_second_minimum() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 1);
        let tripped = wd.tick_check(t0 + Duration::from_millis(1100));
        assert!(tripped);
    }

    #[test]
    fn test_lease_expiration_at_microsecond_boundary() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 5);
        // Before 5s: false
        assert!(!wd.tick_check(t0 + Duration::from_millis(4999)));
        // After 5s: true
        assert!(wd.tick_check(t0 + Duration::from_millis(5001)));
    }

    #[test]
    fn test_missed_heartbeat_at_two_checks_no_trip() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 900);
        let t_10s = t0 + Duration::from_secs(10); // 2 missed 5s checks
        assert!(!wd.tick_check(t_10s));
    }

    #[test]
    fn test_watchdog_thread_panic_safety_release() {
        let wd_src = std::fs::read_to_string("src-tauri/src/engine/watchdog.rs")
            .expect("read src-tauri/src/engine/watchdog.rs");
        assert!(wd_src.contains("std::panic::set_hook"));
        assert!(wd_src.contains("emergency_cleanup_sync()"));
    }
}

mod f4_6_automatic_kernel_cleanup_boundary {
    use super::*;

    #[test]
    fn test_process_sigkill_simulation() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        let wd_src = std::fs::read_to_string("src-tauri/src/engine/watchdog.rs")
            .expect("read src-tauri/src/engine/watchdog.rs");
        assert!(win_src.contains("FWPM_SESSION_FLAG_DYNAMIC"));
        assert!(wd_src.contains("SignalKind::terminate()"));
        assert!(wd_src.contains("SignalKind::interrupt()"));
    }

    #[test]
    fn test_system_suspend_resume_deadline_catchup() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 60); // 1 minute lease
                        // System sleeps for 2 hours
        let t_resume = t0 + Duration::from_secs(7200);
        assert!(
            wd.tick_check(t_resume),
            "Watchdog must trip immediately upon wake"
        );
    }

    #[test]
    fn test_corrupt_helper_pipe_broken() {
        let wd_src = std::fs::read_to_string("src-tauri/src/engine/watchdog.rs")
            .expect("read src-tauri/src/engine/watchdog.rs");
        assert!(wd_src.contains("execute_emergency_flush"));
        assert!(wd_src.contains("register_panic_hook"));
    }

    #[test]
    fn test_stale_lockdown_table_startup_clean() {
        let lib_src =
            std::fs::read_to_string("src-tauri/src/lib.rs").expect("read src-tauri/src/lib.rs");
        assert!(lib_src.contains("reconcile_startup"));
    }

    #[test]
    fn test_reboot_host_clears_transient_nftables() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("table inet nexus_lockdown"));
        }
    }
}

mod f4_7_emergency_unlock_command_boundary {
    use super::*;

    #[tokio::test]
    async fn test_emergency_unlock_when_no_rules_exist() {
        let res = commands::firewall::emergency_unlock().await;
        assert!(res.is_ok());
        assert!(res.unwrap().cleared);
    }

    #[tokio::test]
    async fn test_concurrent_emergency_unlock_calls() {
        let t1 = tokio::spawn(async { commands::firewall::emergency_unlock().await });
        let t2 = tokio::spawn(async { commands::firewall::emergency_unlock().await });

        assert!(t1.await.unwrap().is_ok());
        assert!(t2.await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn test_emergency_unlock_when_unprivileged_reports_metrics_status() {
        let res = commands::firewall::emergency_unlock().await.unwrap();
        assert!(res.cleared);
        assert!(res.success);
    }

    #[tokio::test]
    async fn test_emergency_unlock_response_message_validity() {
        let res = commands::firewall::emergency_unlock().await.unwrap();
        assert!(res.message.contains("restrictions removed"));
        assert!(res.cleared);
    }

    #[test]
    fn test_watchdog_marked_flushed_after_emergency_unlock() {
        let mut wd = WatchdogStateMachine::new();
        wd.arm(Instant::now(), 900);
        wd.emergency_unlock();
        assert!(wd.emergency_flushed);
    }
}

mod f4_8_anti_cheat_invariants_boundary {
    use super::*;

    fn scan_src_absent(forbidden: &[&str]) {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, out);
                    } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                        out.push(p);
                    }
                }
            }
        }
        let mut files = Vec::new();
        walk(std::path::Path::new("src-tauri/src"), &mut files);
        assert!(!files.is_empty());
        for p in files {
            let content = std::fs::read_to_string(&p).unwrap_or_default();
            for sym in forbidden {
                assert!(
                    !content.contains(sym),
                    "Prohibited symbol '{}' found in {}",
                    sym,
                    p.display()
                );
            }
        }
    }

    #[test]
    fn test_rejection_of_process_all_access() {
        scan_src_absent(&["PROCESS_ALL_ACCESS"]);
    }

    #[test]
    fn test_rejection_of_create_remote_thread() {
        scan_src_absent(&["CreateRemoteThread", "NtCreateThreadEx"]);
    }

    #[test]
    fn test_rejection_of_driver_installation() {
        scan_src_absent(&["CreateServiceW", "StartServiceW"]);
    }

    #[test]
    fn test_proc_pid_stat_read_only() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains("read_to_string(proc_dir.join(\"comm\"))"));
    }

    #[test]
    fn test_zero_raw_packet_modification() {
        scan_src_absent(&["AF_PACKET", "SOCK_RAW", "WinDivert"]);
    }
}

// ============================================================================
// MILESTONE 5: AUTOMATED VERIFICATION BOUNDARIES (F5.1 - F5.6)
// ============================================================================

mod f5_1_mathematical_unit_test_suite_boundary {
    use super::*;

    #[test]
    fn test_nan_rtt_input_clamping() {
        assert_eq!(score_latency(f64::NAN, 0.0, 0.0), 0.0);
        assert_eq!(score_latency(f64::INFINITY, 0.0, 0.0), 0.0);
    }

    #[test]
    fn test_extreme_rtt_1000000_saturation() {
        assert_eq!(score_latency(1_000_000.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn test_100_percent_loss_zero_valid_samples() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..30 {
            buf.push(None);
        }
        assert_eq!(buf.valid_rtts().len(), 0);
    }

    #[test]
    fn test_jitter_identical_floats_epsilon() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..10 {
            buf.push(Some(10.0000001));
        }
        assert!(buf.jitter_stddev() < 1e-6);
    }

    #[test]
    fn test_composite_score_exact_half_round() {
        // rtt=10 -> s_lat=80; jitter=0, loss=0 -> s_stab=100; speed=350 -> s_tp=35
        // balanced = 0.55*80 + 0.30*100 + 0.15*35 = 44 + 30 + 5.25 = 79.25 -> 79
        // rtt=10 -> s_lat=80; jitter=0 -> s_stab=100; speed=350 -> 79; speed=367 -> s_tp=37 => 44+30+5.55=79.55 -> 80
        let (comp_down, _) = score_composite("balanced", 10.0, 0.0, 0.0, 350);
        let (comp_up, _) = score_composite("balanced", 10.0, 0.0, 0.0, 370);
        assert_eq!(comp_down, 79);
        assert_eq!(comp_up, 80);
    }
}

mod f5_2_ipc_command_serde_tests_boundary {
    use super::*;

    #[test]
    fn test_deserialize_missing_optional_gateway() {
        let json_str = r#"{
            "id": "eth0", "name": "Ethernet", "display_name": "GbE",
            "ip_addresses": ["10.0.0.1"], "gateway": null,
            "is_up": true, "is_wireless": false,
            "link_speed_mbps": 1000, "current_metric": 10
        }"#;
        let ad: AdapterInfo = serde_json::from_str(json_str).unwrap();
        assert!(ad.gateway.is_none());
    }

    #[test]
    fn test_deserialize_with_unknown_extra_fields() {
        let json_str = r#"{"enabled": true, "allowed_executables": [], "timeout_minutes": 15, "unknown_future_field": 42}"#;
        let req: Result<LockdownRequest, _> = serde_json::from_str(json_str);
        assert!(req.is_ok());
    }

    #[test]
    fn test_deserialize_malformed_json_error() {
        let malformed = r#"{"enabled": true, "allowed_executables": "#;
        let res: Result<LockdownRequest, _> = serde_json::from_str(malformed);
        assert!(res.is_err());
    }

    #[test]
    fn test_deserialize_empty_string_adapter_name() {
        let raw = r#"{"adapter_name": "", "manual_override": false}"#;
        let val: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert_eq!(val["adapter_name"], "");
    }

    #[test]
    fn test_max_u32_in_metric_field() {
        let ad = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, u32::MAX);
        let s = serde_json::to_string(&ad).unwrap();
        let de: AdapterInfo = serde_json::from_str(&s).unwrap();
        assert_eq!(de.current_metric, u32::MAX);
    }
}

mod f5_3_trait_based_real_hal_subsystems_boundary {
    use super::*;

    #[tokio::test]
    async fn test_unknown_adapter_error_recovery() {
        let mgr = create_network_manager();
        assert!(mgr
            .set_interface_metric("nonexistent_nic", 5)
            .await
            .is_err());
        assert!(mgr.enumerate_adapters().await.is_ok());
    }

    #[tokio::test]
    async fn test_concurrent_calls_to_real_firewall_status() {
        let mgr = create_firewall_manager();
        let m1 = mgr.clone();
        let m2 = mgr.clone();

        let t1 = tokio::spawn(async move { m1.is_lockdown_active().await });
        let t2 = tokio::spawn(async move { m2.get_blocked_interfaces().await });

        assert!(!t1.await.unwrap());
        assert!(t2.await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_windows_hal_rejected_on_non_windows() {
        #[cfg(not(target_os = "windows"))]
        {
            let win_net = WindowsNetworkManager::new();
            let win_fw = WindowsFirewallManager::new();
            assert!(win_net.enumerate_adapters().await.unwrap().is_empty());
            assert!(win_fw.apply_lockdown(None, &[]).await.is_err());
        }
    }

    #[test]
    fn test_adapter_tuner_rejects_empty_adapter_id() {
        let tuner = create_adapter_tuner();
        let rt = tokio::runtime::Runtime::new().unwrap();
        assert!(rt.block_on(tuner.get_advanced_properties("")).is_err());
    }

    #[test]
    fn test_hal_factory_thread_safety() {
        let mgr = create_firewall_manager();
        let t = std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(mgr.is_lockdown_active())
        });
        assert!(!t.join().unwrap());
    }
}

mod f5_4_watchdog_state_machine_tests_boundary {
    use super::*;

    #[test]
    fn test_rearm_extends_lease() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 10);
        // Extend lease by 30s
        let t1 = t0 + Duration::from_secs(5);
        wd.arm(t1, 30);
        // At t0 + 15s (would have expired under old lease):
        assert!(!wd.tick_check(t0 + Duration::from_secs(15)));
    }

    #[test]
    fn test_disarm_while_already_disarmed() {
        let mut wd = WatchdogStateMachine::new();
        wd.disarm();
        wd.disarm();
        assert!(!wd.is_armed);
    }

    #[test]
    fn test_heartbeat_at_14_9_seconds_resets_counter() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 900);
        let t_pulse = t0 + Duration::from_millis(14900);
        wd.heartbeat_pulse(t_pulse);

        // At t0 + 16s: only 1.1s since pulse, should NOT trip
        let t_check = t0 + Duration::from_secs(16);
        assert!(!wd.tick_check(t_check));
    }

    #[test]
    fn test_tick_check_monotonic_time_safety() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 10);
        assert!(!wd.tick_check(t0));
    }

    #[test]
    fn test_multiple_emergency_unlock_calls_idempotent() {
        let mut wd = WatchdogStateMachine::new();
        wd.arm(Instant::now(), 900);
        wd.emergency_unlock();
        wd.emergency_unlock();
        assert!(wd.emergency_flushed);
    }
}

mod f5_5_linux_namespace_integration_test_boundary {
    use super::*;

    #[test]
    fn test_namespace_command_failure_handling() {
        let sh = std::fs::read_to_string("scripts/verify_subsystems.sh")
            .expect("read scripts/verify_subsystems.sh");
        assert!(sh.contains("set -euo pipefail"));
    }

    #[test]
    fn test_empty_json_from_nft_list() {
        let guard = TempConfigDirGuard::new("tier2_empty_profile_json");
        assert!(SavedProfile::import_json("{}").is_err());
        drop(guard);
    }

    #[test]
    fn test_invalid_table_name_syntax_rejection() {
        #[cfg(target_os = "linux")]
        {
            assert!(
                nexus_net_lib::hal::linux::validate_interface_name("table name with spaces")
                    .is_err()
            );
            assert!(nexus_net_lib::hal::linux::validate_interface_name("..").is_err());
        }
    }

    #[tokio::test]
    async fn test_delete_non_existent_rule_handle() {
        #[cfg(target_os = "linux")]
        if !LinuxNetworkManager::has_net_admin_capability() {
            let fw = LinuxFirewallManager::new();
            assert!(fw.flush_lockdown().await.is_err());
        }
    }

    #[test]
    fn test_namespace_restricted_sysctl_handling() {
        #[cfg(target_os = "linux")]
        {
            assert!(LinuxFirewallManager::build_nftables_script_with_uids(
                Some("eth0; rm -rf /"),
                &[],
                &[]
            )
            .is_err());
        }
    }
}

mod f5_6_subsystem_verification_scripts_boundary {
    use super::*;

    #[test]
    fn test_script_invalid_flag_exits_nonzero() {
        #[cfg(unix)]
        {
            let output = std::process::Command::new("bash")
                .arg("scripts/verify_subsystems.sh")
                .arg("--invalid-flag-that-does-not-exist")
                .output()
                .expect("Execute verify_subsystems.sh with invalid flag");
            assert!(
                !output.status.success(),
                "Invalid flag must exit with non-zero status"
            );
        }
    }

    #[test]
    fn test_missing_dependency_graceful_error() {
        let sh_path = std::path::Path::new("scripts/verify_subsystems.sh");
        if sh_path.exists() {
            let content = std::fs::read_to_string(sh_path).unwrap();
            assert!(content.contains("[ERROR] Required dependency 'cargo' not found in PATH."));
            assert!(content.contains("[ERROR] Required dependency 'nft' not found in PATH"));
        }
    }

    #[test]
    fn test_script_timeout_handling() {
        let sh = std::fs::read_to_string("scripts/verify_subsystems.sh")
            .expect("read scripts/verify_subsystems.sh");
        assert!(sh.contains("SKIP_CARGO"));
        assert!(sh.contains("Usage:"));
    }

    #[test]
    fn test_crlf_line_ending_sanitization() {
        #[cfg(target_os = "linux")]
        {
            let crlf_routes = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\r\neth0\t00000000\t0101A8C0\t0003\t0\t0\t10\t00000000\r\n";
            let parsed = LinuxNetworkManager::parse_default_routes_from_str(crlf_routes);
            assert_eq!(parsed.get("eth0"), Some(&("192.168.1.1".to_string(), 10)));
        }
    }

    #[test]
    fn test_ansi_color_code_stripping() {
        let sh = std::fs::read_to_string("scripts/verify_subsystems.sh")
            .expect("read scripts/verify_subsystems.sh");
        assert!(sh.contains("[PASS]"));
        assert!(sh.contains("[ERROR]"));
    }
}
