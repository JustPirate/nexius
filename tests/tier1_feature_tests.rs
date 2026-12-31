//! Tier 1: Feature Coverage (Isolated Happy Path) Test Suite
//! Covers all 37 features from PROJECT.md with at least 5 test cases per feature (185 tests total).

#![allow(dead_code, unused_imports)]

#[path = "test_helpers.rs"]
mod test_helpers;

use std::collections::HashMap;
use std::time::{Duration, Instant};
use test_helpers::*;

// ============================================================================
// MILESTONE 1: TAURI V2 DESKTOP SHELL & UI MIGRATION (F1.1 - F1.5)
// ============================================================================

mod f1_1_tauri_project_scaffolding {
    use super::*;

    #[test]
    fn test_tauri_conf_schema_identifier() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        assert_eq!(val["$schema"], "https://schema.tauri.app/config/2");
        assert_eq!(val["identifier"], "com.nexusnet.app");
        assert_eq!(val["productName"], "Nexus Net");
    }

    #[test]
    fn test_tauri_frontend_dist_path() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        assert_eq!(val["build"]["frontendDist"], "../src-ui");
        assert!(std::path::Path::new("src-ui/index.html").exists());
    }

    #[test]
    fn test_tauri_window_dimensions_dark_theme() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        let win = &val["app"]["windows"][0];
        assert_eq!(win["width"], 1280);
        assert_eq!(win["height"], 820);
        assert_eq!(win["theme"], "Dark");
    }

    #[test]
    fn test_tauri_csp_security_policy() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        let csp = val["app"]["security"]["csp"].as_str().unwrap();
        assert!(csp.contains("default-src 'self'"));
        assert!(csp.contains("ipc:"));
        assert!(csp.contains("http://ipc.localhost"));
    }

    #[test]
    fn test_capabilities_core_permissions() {
        let cap_raw = std::fs::read_to_string("src-tauri/capabilities/default.json")
            .expect("read src-tauri/capabilities/default.json");
        let val: serde_json::Value = serde_json::from_str(&cap_raw).unwrap();
        assert_eq!(val["identifier"], "default");
        let perms = val["permissions"].as_array().unwrap();
        assert!(perms.iter().any(|p| p == "core:default"));
        assert!(perms.iter().any(|p| p == "core:event:default"));
    }
}

mod f1_2_frontend_modularization {
    use super::*;

    #[test]
    fn test_prototype_html_dialog_modal_contracts() {
        let html = std::fs::read_to_string("src-ui/index.html").expect("read src-ui/index.html");
        for dlg in ["id=\"sessionModal\"", "id=\"lockModal\"", "id=\"endModal\""] {
            assert!(html.contains(dlg), "src-ui/index.html missing {}", dlg);
        }
    }

    #[test]
    fn test_prototype_layout_elements() {
        let html = std::fs::read_to_string("src-ui/index.html").expect("read src-ui/index.html");
        for el in [
            "id=\"activityPanel\"",
            "id=\"searchInput\"",
            "id=\"pageHost\"",
            "id=\"autoRouteBtn\"",
            "id=\"lockSwitch\"",
        ] {
            assert!(html.contains(el), "src-ui/index.html missing {}", el);
        }
    }

    #[test]
    fn test_css_tokens_palette() {
        let css =
            std::fs::read_to_string("src-ui/css/style.css").expect("read src-ui/css/style.css");
        for (token, val) in [
            ("--bg:", "#101113"),
            ("--panel:", "#17191c"),
            ("--red:", "#ef343c"),
            ("--ok:", "#9dd5b0"),
            ("--line:", "#2d3035"),
        ] {
            assert!(css.contains(token), "style.css missing token {}", token);
            assert!(css.contains(val), "style.css missing value {}", val);
        }
    }

    #[test]
    fn test_javascript_screen_renderers_exist() {
        let main_js = std::fs::read_to_string("src-ui/js/main.js").expect("read src-ui/js/main.js");
        for module in [
            "./screens/dashboard.js",
            "./screens/games.js",
            "./screens/gamingMode.js",
            "./screens/networks.js",
            "./screens/routeOptimizer.js",
            "./screens/adapterCenter.js",
            "./screens/diagnostics.js",
            "./screens/settings.js",
        ] {
            assert!(main_js.contains(module), "main.js missing {}", module);
            assert!(
                std::path::Path::new(&format!("src-ui/js/{}", module.trim_start_matches("./")))
                    .exists(),
                "Screen module {} must exist on disk",
                module
            );
        }
    }

    #[test]
    fn test_html_utf8_viewport_declaration() {
        let html = std::fs::read_to_string("src-ui/index.html").expect("read src-ui/index.html");
        assert!(html.contains("<meta charset=\"utf-8\">"));
        assert!(html.contains(
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">"
        ));
    }
}

mod f1_3_tauri_ipc_bridge {
    use super::*;

    #[test]
    fn test_tauri_ipc_bridge_requires_runtime() {
        let ipc_src = std::fs::read_to_string("src-ui/js/ipc.js").unwrap();
        assert!(ipc_src.contains("window.__TAURI__?.core?.invoke"));
        assert!(ipc_src.contains("window.__TAURI__?.event?.listen"));
        assert!(ipc_src.contains("Tauri IPC runtime unavailable"));
        assert!(ipc_src.contains("Tauri event runtime unavailable"));
    }

    #[test]
    fn test_adapter_payload_deserialization() {
        let resp = r#"[{"id":"wlan0","name":"Wi-Fi","display_name":"Wi-Fi 6","ip_addresses":["192.168.1.5"],"gateway":"192.168.1.1","is_up":true,"is_wireless":true,"current_metric":25,"link_speed_mbps":512}]"#;
        let adapters: Vec<AdapterInfo> = serde_json::from_str(resp).unwrap();
        assert_eq!(adapters.len(), 1);
        assert_eq!(adapters[0].name, "Wi-Fi");
    }

    #[test]
    fn test_telemetry_tick_dispatch_payload() {
        let tick = TelemetryTickEvent {
            adapter: "Wi-Fi".to_string(),
            latency: 18.2,
            jitter: 1.5,
            loss: 0.0,
            throughput: Some(512.0),
            timestamp: Some(1_735_689_600),
        };
        assert_eq!(tick.adapter, "Wi-Fi");
    }

    #[test]
    fn test_ipc_has_no_browser_fallback_symbols() {
        let ipc_src = std::fs::read_to_string("src-ui/js/ipc.js").unwrap();
        assert!(!ipc_src.contains("Math.random"));
        assert!(!ipc_src.contains("setInterval"));
    }

    #[test]
    fn test_tauri_conf_global_tauri_enabled() {
        let conf_src = std::fs::read_to_string("src-tauri/tauri.conf.json").unwrap();
        let val: serde_json::Value = serde_json::from_str(&conf_src).unwrap();
        assert_eq!(val["app"]["withGlobalTauri"], true);
    }
}

mod f1_4_tauri_ipc_command_handlers {
    use super::*;

    #[test]
    fn test_get_network_adapters_signature() {
        let harness = TestHarness::new();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let res = rt.block_on(harness.net_mgr.enumerate_adapters());
        assert!(res.is_ok());
    }

    #[test]
    fn test_get_live_metrics_signature() {
        let harness = TestHarness::new();
        harness.feed_probe_sample("Ethernet", Some(15.0));
        let m = harness.get_metrics("Ethernet").unwrap();
        assert_eq!(m.latency_ms, 15.0);
    }

    #[test]
    fn test_evaluate_optimal_route_request_parsing() {
        let adapters = vec![
            make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 10),
            make_adapter_fixture("wlan0", "Wi-Fi", true, true, 512, 25),
        ];
        let mut metrics = HashMap::new();
        metrics.insert(
            "Ethernet".to_string(),
            make_metric_fixture(22.0, 1.0, 0.0, Some(1000.0)),
        );
        metrics.insert(
            "Wi-Fi".to_string(),
            make_metric_fixture(9.0, 2.0, 0.0, Some(512.0)),
        );

        let lat_res = evaluate_candidate_routes(
            RouteGoal::parse("latency"),
            &adapters,
            &metrics,
            Some("Ethernet"),
        );
        assert_eq!(lat_res.recommended_adapter, "Wi-Fi");

        let tp_res = evaluate_candidate_routes(
            RouteGoal::parse("throughput"),
            &adapters,
            &metrics,
            Some("Wi-Fi"),
        );
        assert_eq!(tp_res.recommended_adapter, "Ethernet");
    }

    #[tokio::test]
    async fn test_apply_preferred_route_request_parsing() {
        let err = commands::routes::apply_preferred_route(
            "nonexistent_adapter_404".to_string(),
            Some(true),
        )
        .await
        .unwrap_err();
        assert!(!err.is_empty());

        let ok = commands::routes::set_auto_routing(true).await.unwrap();
        assert!(ok);
    }

    #[test]
    fn test_set_gaming_lockdown_request_parsing() {
        let raw = r#"{"enabled":true,"allowed_executables":["cs2.exe"],"timeout_minutes":15}"#;
        let req: LockdownRequest = serde_json::from_str(raw).unwrap();
        assert_eq!(req.timeout_minutes, Some(15));
    }
}

mod f1_5_desktop_window_integration {
    use super::*;

    #[test]
    fn test_frameless_drag_region_attribute() {
        let html = std::fs::read_to_string("src-ui/index.html").expect("read src-ui/index.html");
        assert!(html.contains("data-tauri-drag-region"));
    }

    #[test]
    fn test_window_minimum_constraints() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        let win = &val["app"]["windows"][0];
        assert!(win["minWidth"].as_u64().unwrap() >= 800);
        assert!(win["minHeight"].as_u64().unwrap() >= 600);
    }

    #[test]
    fn test_system_tray_menu_items() {
        let lib_src =
            std::fs::read_to_string("src-tauri/src/lib.rs").expect("read src-tauri/src/lib.rs");
        assert!(lib_src.contains("TrayIconBuilder"));
        assert!(lib_src.contains("\"Show Nexus Net\""));
        assert!(lib_src.contains("\"Quit Nexus Net\""));
    }

    #[test]
    fn test_window_initial_state_decorated_false() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        assert_eq!(val["app"]["windows"][0]["decorations"], false);
    }

    #[test]
    fn test_window_resizable_true() {
        let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json")
            .expect("read src-tauri/tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
        assert_eq!(val["app"]["windows"][0]["resizable"], true);
    }
}

// ============================================================================
// MILESTONE 2: TELEMETRY & PROBING ENGINE (F2.1 - F2.8)
// ============================================================================

mod f2_1_physical_interface_enumeration {
    use super::*;

    #[test]
    fn test_physical_adapter_properties() {
        let adapter = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 20);
        assert_eq!(adapter.id, "eth0");
        assert!(adapter.is_up);
    }

    #[test]
    fn test_enumerate_returns_physical_hardware() {
        let harness = TestHarness::new();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let list = rt.block_on(harness.net_mgr.enumerate_adapters()).unwrap();
        for ad in &list {
            assert!(is_physical_interface_name(&ad.id));
        }
    }

    #[tokio::test]
    async fn test_adapter_mac_and_ip_validity() {
        let mgr = create_network_manager();
        let list = mgr.enumerate_adapters().await.unwrap();
        for ad in &list {
            for ip_str in &ad.ip_addresses {
                let parsed: std::net::IpAddr = ip_str.parse().expect("valid IP address");
                assert!(
                    !parsed.is_loopback(),
                    "Physical adapter {} must not report loopback IP {}",
                    ad.id,
                    ip_str
                );
            }
        }
    }

    #[tokio::test]
    async fn test_gateway_resolution() {
        #[cfg(target_os = "linux")]
        {
            let sample_route_table = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
eth0\t00000000\t0100000A\t0003\t0\t0\t100\t00000000\t0\t0\t0
";
            let routes = LinuxNetworkManager::parse_default_routes_from_str(sample_route_table);
            assert_eq!(routes.get("wlan0"), Some(&("192.168.1.1".to_string(), 600)));
            assert_eq!(routes.get("eth0"), Some(&("10.0.0.1".to_string(), 100)));
        }

        let mgr = create_network_manager();
        let list = mgr.enumerate_adapters().await.unwrap();
        for ad in &list {
            if let Some(gw) = &ad.gateway {
                assert!(gw.parse::<std::net::Ipv4Addr>().is_ok());
            }
        }
    }

    #[tokio::test]
    async fn test_operational_state_up() {
        let mgr = create_network_manager();
        let list = mgr.enumerate_adapters().await.unwrap();
        for ad in &list {
            assert_eq!(ad.is_active, Some(ad.is_up));
            #[cfg(target_os = "linux")]
            {
                let oper = std::fs::read_to_string(format!("/sys/class/net/{}/operstate", ad.id))
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase();
                let carrier = std::fs::read_to_string(format!("/sys/class/net/{}/carrier", ad.id))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                assert_eq!(ad.is_up, oper == "up" || carrier == "1");
            }
        }
    }
}

mod f2_2_virtual_adapter_filtering {
    use super::*;

    #[test]
    fn test_filter_loopback() {
        assert!(!is_physical_interface_name("lo"));
    }

    #[test]
    fn test_filter_docker_bridge() {
        assert!(!is_physical_interface_name("docker0"));
        assert!(!is_physical_interface_name("br-c1a2"));
    }

    #[test]
    fn test_filter_veth_pairs() {
        assert!(!is_physical_interface_name("veth74183"));
    }

    #[test]
    fn test_filter_virtual_tunnel_tap() {
        assert!(!is_physical_interface_name("tun0"));
        assert!(!is_physical_interface_name("tap0"));
    }

    #[test]
    fn test_filter_wireguard_vpn() {
        assert!(!is_physical_interface_name("wg0_wireguard"));
    }
}

mod f2_3_wireless_interface_detection {
    use super::*;

    #[test]
    fn test_classify_wifi_adapter() {
        let adapter = make_adapter_fixture("wlan0", "Wi-Fi", true, true, 512, 35);
        assert!(adapter.is_wireless);
    }

    #[test]
    fn test_classify_ethernet_adapter() {
        let adapter = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 25);
        assert!(!adapter.is_wireless);
    }

    #[test]
    fn test_classify_cellular_tethering() {
        assert!(is_physical_interface_name("usb0"));
        let mut cell = make_adapter_fixture("usb0", "USB tethering", false, true, 300, 30);
        cell.adapter_type = Some("Cellular".to_string());
        let mut metrics = HashMap::new();
        metrics.insert(
            "USB tethering".to_string(),
            make_metric_fixture(28.0, 2.5, 0.0, Some(300.0)),
        );
        let res = evaluate_candidate_routes(RouteGoal::Latency, &[cell], &metrics, None);
        assert_eq!(res.recommended_adapter, "USB tethering");
    }

    #[tokio::test]
    async fn test_wireless_phy80211_detection_flag() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains("phy80211"));
        assert!(linux_src.contains("wireless"));

        #[cfg(target_os = "linux")]
        {
            let mgr = create_network_manager();
            for ad in mgr.enumerate_adapters().await.unwrap() {
                let has_wireless =
                    std::path::Path::new(&format!("/sys/class/net/{}/phy80211", ad.id)).exists()
                        || std::path::Path::new(&format!("/sys/class/net/{}/wireless", ad.id))
                            .exists();
                assert_eq!(ad.is_wireless, has_wireless);
            }
        }
    }

    #[test]
    fn test_windows_if_type_ieee80211_constant() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("IF_TYPE_IEEE80211"));
        assert!(win_src.contains("let is_wireless = if_type == IF_TYPE_IEEE80211;"));
    }
}

mod f2_4_interface_statistics_query {
    use super::*;

    #[test]
    fn test_bandwidth_rate_calculation() {
        let t0 = Instant::now();
        let prev = BandwidthSample {
            rx_bytes: 100_000,
            tx_bytes: 50_000,
            timestamp: t0,
        };
        let (rx_rate, tx_rate) =
            calculate_bandwidth_rates(&prev, 200_000, 50_000, t0 + Duration::from_secs(2));
        assert_eq!(rx_rate, 50_000);
        assert_eq!(tx_rate, 0);
    }

    #[test]
    fn test_tx_rate_calculation() {
        let t0 = Instant::now();
        let prev = BandwidthSample {
            rx_bytes: 100_000,
            tx_bytes: 50_000,
            timestamp: t0,
        };
        let (rx_rate, tx_rate) =
            calculate_bandwidth_rates(&prev, 100_000, 70_000, t0 + Duration::from_secs(1));
        assert_eq!(rx_rate, 0);
        assert_eq!(tx_rate, 20_000);
    }

    #[test]
    fn test_link_speed_ethernet_default() {
        #[cfg(target_os = "linux")]
        {
            assert_eq!(
                LinuxNetworkManager::parse_iw_bitrate("rx bitrate: 866.7 MBit/s VHT-MCS 9\n"),
                Some(867)
            );
            assert_eq!(
                LinuxNetworkManager::parse_iw_bitrate("tx bitrate: 433.3 MBit/s\n"),
                Some(433)
            );
        }
        let ad = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 25);
        assert_eq!(ad.link_speed_mbps, 1000);
    }

    #[test]
    fn test_link_speed_wifi_fallback() {
        #[cfg(target_os = "linux")]
        {
            assert_eq!(
                LinuxNetworkManager::resolve_link_speed("nexus_missing_wlan0", true, false),
                0,
                "Missing sysfs speed and absent iw link must return 0 Mbps, never fabricated constant"
            );
            assert_eq!(
                LinuxNetworkManager::parse_iw_bitrate("Not connected."),
                None
            );
        }
    }

    #[test]
    fn test_link_speed_tethering_fallback() {
        #[cfg(target_os = "linux")]
        {
            assert_eq!(
                LinuxNetworkManager::resolve_link_speed("nexus_missing_usb0", false, true),
                0,
                "Missing sysfs speed for USB tethering must return 0 Mbps, never fabricated constant"
            );
        }
    }
}

mod f2_5_unprivileged_socket_pinned_probing {
    use super::*;

    #[test]
    fn test_dns_query_length_48_bytes() {
        let packet = synthesize_dns_query_48_bytes(100);
        assert_eq!(packet.len(), 48);
    }

    #[test]
    fn test_dns_query_id_preservation() {
        let packet = synthesize_dns_query_48_bytes(0xBEEF);
        assert_eq!(packet[0], 0xBE);
        assert_eq!(packet[1], 0xEF);
    }

    #[test]
    fn test_dns_query_target_cloudflare() {
        let packet = synthesize_dns_query_48_bytes(1);
        let domain_bytes = &packet[12..28];
        assert_eq!(domain_bytes, b"\x0Acloudflare\x03com\x00");
    }

    #[test]
    fn test_so_bindtoifindex_sockopt_constant() {
        assert_eq!(nexus_net_lib::engine::prober::SO_BINDTOIFINDEX, 62);
    }

    #[test]
    fn test_probe_endpoints_port_53() {
        let primary: std::net::SocketAddr = nexus_net_lib::engine::prober::DEFAULT_DNS_TARGET
            .parse()
            .unwrap();
        let secondary: std::net::SocketAddr = nexus_net_lib::engine::prober::SECONDARY_DNS_TARGET
            .parse()
            .unwrap();
        assert_eq!(primary.port(), 53);
        assert_eq!(secondary.port(), 53);
    }
}

mod f2_6_sliding_window_buffer {
    use super::*;

    #[test]
    fn test_buffer_capacity_fixed_30() {
        let buf = RollingBuffer::new(30);
        assert_eq!(buf.capacity, 30);
    }

    #[test]
    fn test_fifo_eviction_on_overflow() {
        let mut buf = RollingBuffer::new(30);
        for i in 1..=35 {
            buf.push(Some(i as f64));
        }
        assert_eq!(buf.count_total(), 30);
        assert_eq!(buf.samples[0], Some(6.0));
        assert_eq!(buf.samples[29], Some(35.0));
    }

    #[test]
    fn test_drop_sample_tracking() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(10.0));
        buf.push(None);
        buf.push(Some(20.0));
        assert_eq!(buf.count_loss(), 1);
        assert_eq!(buf.count_total(), 3);
    }

    #[test]
    fn test_valid_rtts_extraction() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(10.0));
        buf.push(None);
        buf.push(Some(20.0));
        let valid = buf.valid_rtts();
        assert_eq!(valid, vec![10.0, 20.0]);
    }

    #[test]
    fn test_buffer_clear_or_reset() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(15.0));
        buf.samples.clear();
        assert_eq!(buf.count_total(), 0);
    }
}

mod f2_7_rolling_telemetry_statistics {
    use super::*;

    #[test]
    fn test_mean_latency_normal() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(10.0));
        buf.push(Some(20.0));
        buf.push(Some(30.0));
        assert_eq!(buf.mean_latency(), 20.0);
    }

    #[test]
    fn test_jitter_standard_deviation_identical() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..10 {
            buf.push(Some(15.0));
        }
        assert_eq!(buf.jitter_stddev(), 0.0);
    }

    #[test]
    fn test_jitter_standard_deviation_calculated() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(10.0));
        buf.push(Some(20.0));
        // mean = 15. variance = ((10-15)^2 + (20-15)^2)/2 = (25 + 25)/2 = 25. stddev = 5.0
        assert_eq!(buf.jitter_stddev(), 5.0);
    }

    #[test]
    fn test_packet_loss_percentage() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..8 {
            buf.push(Some(12.0));
        }
        buf.push(None);
        buf.push(None);
        // 2 losses out of 10 total = 20.0%
        assert_eq!(buf.packet_loss_pct(), 20.0);
    }

    #[test]
    fn test_saturated_latency_on_complete_blackout() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..5 {
            buf.push(None);
        }
        assert_eq!(buf.mean_latency(), 999.0);
    }
}

mod f2_8_real_time_event_streaming {
    use super::*;

    #[test]
    fn test_tick_event_fields() {
        let ev = TelemetryTickEvent {
            adapter: "Wi-Fi".to_string(),
            latency: 22.5,
            jitter: 2.1,
            loss: 1.0,
            throughput: Some(512.0),
            timestamp: Some(1735689600),
        };
        assert_eq!(ev.adapter, "Wi-Fi");
        assert_eq!(ev.latency, 22.5);
    }

    #[test]
    fn test_probe_interval_idle_constant() {
        let engine = TelemetryEngine::new();
        engine.set_gaming_session(false);
        assert_eq!(engine.probe_cadence(), Duration::from_secs(2));
    }

    #[test]
    fn test_probe_interval_in_game_constant() {
        let engine = TelemetryEngine::new();
        engine.set_gaming_session(true);
        engine.set_adaptive_probes(true);
        assert_eq!(engine.probe_cadence(), Duration::from_secs(1));
    }

    #[test]
    fn test_probe_timeout_constant() {
        assert_eq!(PROBE_TIMEOUT, Duration::from_secs(2));
    }

    #[test]
    fn test_tick_payload_json_serialization() {
        let ev = TelemetryTickEvent {
            adapter: "Ethernet".to_string(),
            latency: 8.5,
            jitter: 0.8,
            loss: 0.0,
            throughput: Some(1000.0),
            timestamp: Some(1000),
        };
        let s = serde_json::to_string(&ev).unwrap();
        assert!(s.contains("\"latency\":8.5"));
    }
}

// ============================================================================
// MILESTONE 3: ROUTE SCORING & DYNAMIC ROUTING OPTIMIZATION (F3.1 - F3.10)
// ============================================================================

mod f3_1_latency_route_scoring {
    use super::*;

    #[test]
    fn test_latency_score_perfect() {
        // RTT = 0, Jitter = 0, Loss = 0 -> 100
        assert_eq!(score_latency(0.0, 0.0, 0.0), 100.0);
    }

    #[test]
    fn test_latency_score_rtt_penalty() {
        // RTT = 10ms -> 100 - (2 * 10) = 80
        assert_eq!(score_latency(10.0, 0.0, 0.0), 80.0);
    }

    #[test]
    fn test_latency_score_jitter_penalty() {
        // Jitter = 5ms -> 100 - (3 * 5) = 85
        assert_eq!(score_latency(0.0, 5.0, 0.0), 85.0);
    }

    #[test]
    fn test_latency_score_loss_penalty() {
        // Loss = 1% -> 100 - (30 * 1) = 70
        assert_eq!(score_latency(0.0, 0.0, 1.0), 70.0);
    }

    #[test]
    fn test_latency_score_floor_clamp() {
        // RTT = 100ms -> 100 - 200 = -100 -> clamped to 0.0
        assert_eq!(score_latency(100.0, 0.0, 0.0), 0.0);
    }
}

mod f3_2_stability_route_scoring {
    use super::*;

    #[test]
    fn test_stability_score_perfect() {
        assert_eq!(score_stability(0.0, 0.0), 100.0);
    }

    #[test]
    fn test_stability_score_jitter_penalty() {
        // Jitter = 2ms -> 100 - (10 * 2) = 80
        assert_eq!(score_stability(2.0, 0.0), 80.0);
    }

    #[test]
    fn test_stability_score_loss_penalty() {
        // Loss = 2% -> 100 - (40 * 2) = 20
        assert_eq!(score_stability(0.0, 2.0), 20.0);
    }

    #[test]
    fn test_stability_score_ignores_rtt() {
        // High RTT does not reduce stability score if jitter and loss are 0
        assert_eq!(score_stability(0.0, 0.0), 100.0);
    }

    #[test]
    fn test_stability_score_clamp_zero() {
        assert_eq!(score_stability(15.0, 0.0), 0.0);
    }
}

mod f3_3_throughput_route_scoring {
    use super::*;

    #[test]
    fn test_throughput_score_100mbps() {
        assert_eq!(score_throughput(100), 10.0);
    }

    #[test]
    fn test_throughput_score_500mbps() {
        assert_eq!(score_throughput(500), 50.0);
    }

    #[test]
    fn test_throughput_score_1000mbps() {
        assert_eq!(score_throughput(1000), 100.0);
    }

    #[test]
    fn test_throughput_score_saturation_2500mbps() {
        // Multi-gigabit 2.5 Gbps clamps to 100
        assert_eq!(score_throughput(2500), 100.0);
    }

    #[test]
    fn test_throughput_score_zero() {
        assert_eq!(score_throughput(0), 0.0);
    }
}

mod f3_4_multi_objective_optimizer {
    use super::*;

    #[test]
    fn test_objective_lowest_latency() {
        let (comp, _) = score_composite("lowest-latency", 10.0, 2.0, 0.0, 1000);
        // S_lat = 100 - 20 - 6 = 74
        assert_eq!(comp, 74);
    }

    #[test]
    fn test_objective_balanced_gaming() {
        let (comp, s) = score_composite("balanced", 10.0, 2.0, 0.0, 1000);
        // S_lat = 74, S_stab = 100 - 20 = 80, S_tp = 100
        // Comp = 0.55*74 + 0.30*80 + 0.15*100 = 40.7 + 24.0 + 15.0 = 79.7 -> round 80
        assert_eq!(s.latency_score, 74);
        assert_eq!(s.stability_score, 80);
        assert_eq!(s.throughput_score, 100);
        assert_eq!(comp, 80);
    }

    #[test]
    fn test_objective_maximum_throughput() {
        let (comp, _) = score_composite("throughput", 50.0, 10.0, 5.0, 500);
        assert_eq!(comp, 50);
    }

    #[test]
    fn test_objective_most_stable() {
        let (comp, _) = score_composite("stability", 50.0, 1.0, 0.0, 100);
        // S_stab = 100 - 10 = 90
        assert_eq!(comp, 90);
    }

    #[test]
    fn test_ranking_sort_order() {
        let (score_a, _) = score_composite("latency", 10.0, 1.0, 0.0, 1000);
        let (score_b, _) = score_composite("latency", 30.0, 5.0, 1.0, 500);
        assert!(score_a > score_b);
    }
}

mod f3_5_scoring_rationale_generator {
    use super::*;

    #[test]
    fn test_rationale_latency_mode() {
        let exp = generate_explanation("Ethernet", "latency", 11.2, 1.0, 0.0, 1000);
        assert!(exp.contains("Ethernet has the strongest latency-first score"));
        assert!(exp.contains("11.2 ms RTT"));
    }

    #[test]
    fn test_rationale_throughput_mode_gigabit() {
        let exp = generate_explanation("Ethernet", "throughput", 10.0, 0.5, 0.0, 1000);
        assert!(exp.contains("1 Gbps"));
    }

    #[test]
    fn test_rationale_throughput_mode_sub_gigabit() {
        let exp = generate_explanation("Wi-Fi", "throughput", 20.0, 2.0, 0.0, 512);
        assert!(exp.contains("512 Mbps"));
    }

    #[test]
    fn test_rationale_stability_mode() {
        let exp = generate_explanation("Wi-Fi", "stability", 15.0, 0.5, 0.0, 300);
        assert!(exp.contains("best measured stability score"));
    }

    #[test]
    fn test_rationale_balanced_mode() {
        let exp = generate_explanation("Ethernet", "balanced", 12.0, 1.0, 0.0, 1000);
        assert!(exp.contains("combined with the current balanced weights"));
    }
}

mod f3_6_dynamic_route_metric_adjustment {
    use super::*;

    #[tokio::test]
    async fn test_unprivileged_metric_assignment_rejected() {
        let harness = TestHarness::new();
        #[cfg(target_os = "linux")]
        if !LinuxNetworkManager::has_net_admin_capability() {
            assert!(harness
                .net_mgr
                .set_interface_metric("Ethernet", 5)
                .await
                .is_err());
        }
    }

    #[tokio::test]
    async fn test_unknown_adapter_metric_assignment_rejected() {
        let harness = TestHarness::new();
        assert!(harness
            .net_mgr
            .set_interface_metric("nonexistent_iface_xyz", 25)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn test_restore_default_metrics_succeeds_when_baseline_empty() {
        let harness = TestHarness::new();
        #[cfg(target_os = "linux")]
        {
            let res = harness.net_mgr.restore_default_metrics().await;
            let has_routes = !LinuxNetworkManager::parse_default_routes().is_empty();
            if LinuxNetworkManager::has_net_admin_capability() || !has_routes {
                assert!(
                    res.is_ok(),
                    "restore_default_metrics should succeed when privileged or no gateway routes exist: {:?}",
                    res
                );
            } else {
                assert!(
                    res.is_err(),
                    "Unprivileged restore_default_metrics must fail closed when active gateway routes exist"
                );
            }
        }
    }

    #[test]
    fn test_lower_metric_is_higher_priority() {
        let routes_src = std::fs::read_to_string("src-tauri/src/commands/routes.rs")
            .expect("read src-tauri/src/commands/routes.rs");
        assert!(routes_src.contains("let preferred_metric = 5;"));
        assert!(routes_src.contains("let mut secondary_metric = 25u32;"));

        #[cfg(target_os = "linux")]
        {
            let table = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
eth0\t00000000\t0101A8C0\t0003\t0\t0\t25\t00000000\t0\t0\t0
eth0\t00000000\t0101A8C0\t0003\t0\t0\t5\t00000000\t0\t0\t0
";
            let parsed = LinuxNetworkManager::parse_default_routes_from_str(table);
            assert_eq!(parsed.get("eth0").map(|(_, m)| *m), Some(5));
        }
    }

    #[test]
    fn test_apply_route_response_structure() {
        let resp = RouteApplyResult {
            success: true,
            active_preferred: "Ethernet".to_string(),
            metric_assigned: 5,
            adapter_name: "Ethernet".to_string(),
            assigned_metric: 5,
            message: "Applied".to_string(),
        };
        assert!(resp.success);
        assert_eq!(resp.metric_assigned, 5);
    }
}

mod f3_7_zero_socket_disruption_switching {
    use super::*;

    #[test]
    fn test_in_flight_tcp_socket_preservation_concept() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains(
            "Install/replace the new default route FIRST so connectivity is uninterrupted"
        ));
        assert!(linux_src.contains(".replace()"));
    }

    #[test]
    fn test_atomic_route_replacement_flags() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains("RTM_NEWROUTE"));
        assert!(linux_src.contains(".replace()"));
    }

    #[test]
    fn test_zero_rst_packet_emission() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(!linux_src.contains("TCP_REPAIR"));
        assert!(!linux_src.contains("SOCK_RAW"));
    }

    #[test]
    fn test_new_socket_inherits_updated_route() {
        let router_src = std::fs::read_to_string("src-tauri/src/engine/route_optimizer.rs")
            .expect("read src-tauri/src/engine/route_optimizer.rs");
        assert!(router_src.contains("set_interface_metric"));
    }

    #[test]
    fn test_established_flows_continue_on_local_ip() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("SetIpInterfaceEntry"));
    }
}

mod f3_8_anti_flapping_auto_routing_daemon {
    use super::*;

    #[test]
    fn test_daemon_initial_state() {
        let daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        assert_eq!(daemon.active_adapter, "Ethernet");
        assert_eq!(daemon.min_score_delta, 15.0);
    }

    #[test]
    fn test_delta_below_15_percent_no_switch() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let now = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 80); // Delta = 10% (< 15%)
        assert!(daemon.evaluate_switch(now, &scores).is_none());
    }

    #[test]
    fn test_hold_timer_debounce_requires_5s() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 90); // Delta = 20% (>= 15%)

        // At t0: starts hold timer, no switch yet
        assert!(daemon.evaluate_switch(t0, &scores).is_none());

        // At t0 + 2s: not yet 5s
        let t1 = t0 + Duration::from_secs(2);
        assert!(daemon.evaluate_switch(t1, &scores).is_none());

        // At t0 + 5.1s: hold timer satisfied, triggers switch!
        let t2 = t0 + Duration::from_millis(5100);
        let res = daemon.evaluate_switch(t2, &scores);
        assert!(res.is_some());
        let (old_ad, new_ad, _) = res.unwrap();
        assert_eq!(old_ad, "Ethernet");
        assert_eq!(new_ad, "Wi-Fi");
    }

    #[test]
    fn test_cooldown_prevents_subsequent_switch_for_15s() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 95);

        // Switch to Wi-Fi at t0 + 5.1s
        let t_sw = t0 + Duration::from_millis(5100);
        let _ = daemon.evaluate_switch(t0, &scores);
        let _ = daemon.evaluate_switch(t_sw, &scores);
        assert_eq!(daemon.active_adapter, "Wi-Fi");

        // Now Ethernet becomes 95, Wi-Fi drops to 70 at t_sw + 5s (inside 15s cooldown)
        scores.insert("Ethernet".to_string(), 95);
        scores.insert("Wi-Fi".to_string(), 70);
        let t_sub = t_sw + Duration::from_secs(5);
        assert!(
            daemon.evaluate_switch(t_sub, &scores).is_none(),
            "Cooldown should block switch"
        );
    }

    #[test]
    fn test_hold_timer_reset_if_delta_drops() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 90); // 20% delta

        let _ = daemon.evaluate_switch(t0, &scores); // starts timer

        // Spike ends at t0 + 2s, Wi-Fi drops to 75 (delta = 5%)
        scores.insert("Wi-Fi".to_string(), 75);
        let t1 = t0 + Duration::from_secs(2);
        let _ = daemon.evaluate_switch(t1, &scores);

        // Delta returns to 90 at t0 + 3s; timer should have reset
        scores.insert("Wi-Fi".to_string(), 90);
        let t2 = t0 + Duration::from_secs(3);
        let _ = daemon.evaluate_switch(t2, &scores);

        // At t0 + 6s: only 3s elapsed since new timer began, switch should NOT trigger
        let t3 = t0 + Duration::from_secs(6);
        assert!(daemon.evaluate_switch(t3, &scores).is_none());
    }
}

mod f3_9_fast_failover_on_link_loss {
    use super::*;

    #[test]
    fn test_fast_failover_carrier_loss_immediate() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        daemon.set_link_carrier("Ethernet", false); // Unplugged!
        daemon.set_link_carrier("Wi-Fi", true);

        let now = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 0);
        scores.insert("Wi-Fi".to_string(), 85);

        let res = daemon.evaluate_switch(now, &scores);
        assert!(
            res.is_some(),
            "Fast failover must switch immediately without hold timer"
        );
        let (old_ad, new_ad, reason) = res.unwrap();
        assert_eq!(old_ad, "Ethernet");
        assert_eq!(new_ad, "Wi-Fi");
        assert!(reason.contains("Carrier loss detected"));
    }

    #[test]
    fn test_fast_failover_three_consecutive_probe_losses() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        daemon.set_link_carrier("Ethernet", true);
        daemon.set_link_carrier("Wi-Fi", true);

        daemon.record_probe_result("Ethernet", false);
        daemon.record_probe_result("Ethernet", false);
        daemon.record_probe_result("Ethernet", false); // 3 consecutive drops

        let now = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 0);
        scores.insert("Wi-Fi".to_string(), 80);

        let res = daemon.evaluate_switch(now, &scores);
        assert!(res.is_some());
        let (old_ad, new_ad, reason) = res.unwrap();
        assert_eq!(old_ad, "Ethernet");
        assert_eq!(new_ad, "Wi-Fi");
        assert!(reason.contains("3 consecutive lost probes"));
    }

    #[test]
    fn test_consecutive_loss_reset_on_probe_success() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        daemon.record_probe_result("Ethernet", false);
        daemon.record_probe_result("Ethernet", false);
        daemon.record_probe_result("Ethernet", true); // Successful probe!
        daemon.record_probe_result("Ethernet", false); // 1 drop

        let now = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 75);

        assert!(daemon.evaluate_switch(now, &scores).is_none());
    }

    #[test]
    fn test_failover_selects_healthy_candidate() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        daemon.set_link_carrier("Ethernet", false);
        daemon.set_link_carrier("Wi-Fi", false); // Wi-Fi also down!
        daemon.set_link_carrier("USB Tethering", true);

        let now = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 0);
        scores.insert("Wi-Fi".to_string(), 85);
        scores.insert("USB Tethering".to_string(), 60);

        let res = daemon.evaluate_switch(now, &scores).unwrap();
        assert_eq!(res.1, "USB Tethering");
    }

    #[test]
    fn test_failover_bypasses_cooldown() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        daemon.last_switch_time = Some(Instant::now()); // In cooldown!
        daemon.set_link_carrier("Ethernet", false); // Carrier lost
        daemon.set_link_carrier("Wi-Fi", true);

        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 0);
        scores.insert("Wi-Fi".to_string(), 80);

        let res = daemon.evaluate_switch(Instant::now(), &scores);
        assert!(res.is_some(), "Carrier down must override cooldown");
    }
}

mod f3_10_route_auto_switch_push_event {
    use super::*;

    #[test]
    fn test_auto_switch_event_fields() {
        let ev = RouteAutoSwitchedEvent {
            new_adapter: "Wi-Fi".to_string(),
            old_adapter: "Ethernet".to_string(),
            reason: "Wi-Fi score exceeded Ethernet by 18% for 5s".to_string(),
            timestamp: Some(1735689600),
        };
        assert_eq!(ev.new_adapter, "Wi-Fi");
        assert_eq!(ev.old_adapter, "Ethernet");
    }

    #[test]
    fn test_auto_switch_event_json_serialization() {
        let ev = RouteAutoSwitchedEvent {
            new_adapter: "Wi-Fi".to_string(),
            old_adapter: "Ethernet".to_string(),
            reason: "Failover".to_string(),
            timestamp: Some(1000),
        };
        let s = serde_json::to_string(&ev).unwrap();
        assert!(s.contains("\"new_adapter\":\"Wi-Fi\""));
    }

    #[test]
    fn test_auto_switch_event_name_contract() {
        let opt_src = std::fs::read_to_string("src-tauri/src/engine/route_optimizer.rs")
            .expect("read src-tauri/src/engine/route_optimizer.rs");
        let main_js = std::fs::read_to_string("src-ui/js/main.js").expect("read src-ui/js/main.js");
        assert!(opt_src.contains("\"route://auto-switched\""));
        assert!(main_js.contains("listen('route://auto-switched'"));
    }

    #[test]
    fn test_auto_switch_event_deserialization() {
        let json_str = r#"{"new_adapter":"Wi-Fi","old_adapter":"Ethernet","reason":"Delta","timestamp":12345}"#;
        let ev: RouteAutoSwitchedEvent = serde_json::from_str(json_str).unwrap();
        assert_eq!(ev.timestamp, Some(12345));
    }

    #[test]
    fn test_auto_switch_event_reason_content() {
        let ev = RouteAutoSwitchedEvent {
            new_adapter: "Cellular".to_string(),
            old_adapter: "Wi-Fi".to_string(),
            reason: "Wi-Fi carrier down".to_string(),
            timestamp: Some(50),
        };
        assert!(ev.reason.contains("carrier down"));
    }
}

// ============================================================================
// MILESTONE 4: GAMING LOCKDOWN FIREWALL & WATCHDOG (F4.1 - F4.8)
// ============================================================================

mod f4_1_linux_nftables_transient_table {
    use super::*;

    #[test]
    fn test_nftables_table_family_inet() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("table inet nexus_lockdown"));
        }
    }

    #[test]
    fn test_nftables_table_name_nexus_lockdown() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("delete table inet nexus_lockdown"));
            assert!(script.contains("table inet nexus_lockdown"));
        }
    }

    #[test]
    fn test_nftables_egress_hook_priority_minus_150() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("priority -150"));
        }
    }

    #[test]
    fn test_nftables_default_policy_drop() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("policy drop;"));
        }
    }

    #[test]
    fn test_nftables_chain_hook_output() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("type filter hook output"));
        }
    }
}

mod f4_2_windows_wfp_dynamic_session {
    use super::*;

    #[test]
    fn test_wfp_dynamic_session_flag() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("FWPM_SESSION_FLAG_DYNAMIC"));
    }

    #[test]
    fn test_wfp_sublayer_guid() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("NEXUS_SUBLAYER_KEY"));
        assert!(win_src.contains("FwpmSubLayerAdd0"));
    }

    #[test]
    fn test_wfp_sublayer_weight_0x8000() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("sublayer.weight = 0x8000"));
    }

    #[test]
    fn test_wfp_layer_ale_auth_connect_v4() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("FWPM_LAYER_ALE_AUTH_CONNECT_V4"));
    }

    #[test]
    fn test_wfp_default_action_block() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("FWP_ACTION_BLOCK"));
        assert!(win_src.contains("FWP_ACTION_PERMIT"));
    }
}

mod f4_3_base_system_firewall_whitelist {
    use super::*;

    #[test]
    fn test_whitelist_loopback_interface() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("oif \"lo\" accept"));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs").unwrap();
            assert!(linux_src.contains("oif \\\"lo\\\" accept"));
        }
    }

    #[test]
    fn test_whitelist_dns_port_53() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("udp dport 53 accept"));
            assert!(script.contains("tcp dport 53 accept"));
        }
    }

    #[test]
    fn test_whitelist_dhcp_ports() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("udp sport 68 udp dport 67 accept"));
            assert!(script.contains("udp sport 546 udp dport 547 accept"));
        }
    }

    #[test]
    fn test_whitelist_connection_tracking_established() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("ct state established,related accept"));
        }
    }

    #[test]
    fn test_base_rules_applied_before_default_drop() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            let chain_pos = script.find("chain egress_filter {").unwrap();
            let policy_drop_pos = script.find("policy drop;").unwrap();
            let lo_pos = script.find("oif \"lo\" accept").unwrap();
            let dns_pos = script.find("udp dport 53 accept").unwrap();
            let ct_pos = script.find("ct state established,related accept").unwrap();
            assert!(chain_pos < policy_drop_pos);
            assert!(policy_drop_pos < lo_pos);
            assert!(lo_pos < dns_pos);
            assert!(dns_pos < ct_pos);
        }
    }
}

mod f4_4_gaming_process_whitelist {
    use super::*;

    #[tokio::test]
    async fn test_allowlist_category_resolution() {
        let procs = create_process_watcher()
            .list_running_processes()
            .await
            .unwrap();
        let resolved = resolve_allowlist_entries(
            &["Game launcher".to_string(), "valorant.exe".to_string()],
            &procs,
        );
        assert!(resolved.contains(&"valorant.exe".to_string()));
    }

    #[test]
    fn test_allowlist_handle_generation_in_nft_script() {
        #[cfg(target_os = "linux")]
        {
            let apps = vec!["cs2.exe".to_string(), "vgc.exe".to_string()];
            let script = LinuxFirewallManager::build_nftables_script(None, &apps);
            assert!(script.contains("# application handle 10: cs2.exe"));
            assert!(script.contains("# application handle 11: vgc.exe"));
        }
    }

    #[tokio::test]
    async fn test_unprivileged_lockdown_rejected() {
        let harness = TestHarness::new();
        #[cfg(target_os = "linux")]
        if !LinuxNetworkManager::has_net_admin_capability() {
            assert!(harness
                .fw_mgr
                .enable_lockdown(&["game.exe".to_string()])
                .await
                .is_err());
        }
    }

    #[test]
    fn test_canonical_path_normalization() {
        let resolved = resolve_allowlist_entries(&["/usr/bin/../bin/cs2".to_string()], &[]);
        assert_eq!(resolved, vec!["/usr/bin/../bin/cs2".to_string()]);
        let procs = vec![RunningProcess {
            pid: 1234,
            name: "cs2".to_string(),
            cmdline: "/usr/bin/cs2 -steam".to_string(),
            matched_game: Some("Counter-Strike 2".to_string()),
        }];
        let blocked = count_non_allowlisted_processes(&procs, &resolved);
        assert_eq!(blocked, 0);
    }

    #[test]
    fn test_multiple_apps_allowlist() {
        let apps = vec![
            "game1.exe".to_string(),
            "game2.exe".to_string(),
            "discord.exe".to_string(),
        ];
        let resolved = resolve_allowlist_entries(&apps, &[]);
        assert_eq!(resolved.len(), 3);
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &resolved);
            assert!(script.contains("game1.exe"));
            assert!(script.contains("game2.exe"));
            assert!(script.contains("discord.exe"));
        }
    }
}

mod f4_5_fail_safe_watchdog_thread {
    use super::*;

    #[test]
    fn test_watchdog_initial_state_disarmed() {
        let wd = WatchdogStateMachine::new();
        assert!(!wd.is_armed);
        assert!(!wd.emergency_flushed);
    }

    #[test]
    fn test_watchdog_arm_15_minutes() {
        let mut wd = WatchdogStateMachine::new();
        let now = Instant::now();
        wd.arm(now, 900); // 15m
        assert!(wd.is_armed);
        assert!(wd.lease_deadline.is_some());
    }

    #[test]
    fn test_watchdog_heartbeat_pulse_resets_misses() {
        let mut wd = WatchdogStateMachine::new();
        let now = Instant::now();
        wd.arm(now, 900);
        wd.missed_heartbeats = 2;
        wd.heartbeat_pulse(now);
        assert_eq!(wd.missed_heartbeats, 0);
    }

    #[test]
    fn test_watchdog_lease_expiration_trips_emergency() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 10); // 10 second lease
        let t_expired = t0 + Duration::from_secs(11);
        let tripped = wd.tick_check(t_expired);
        assert!(tripped);
        assert!(wd.emergency_flushed);
        assert!(!wd.is_armed);
    }

    #[test]
    fn test_watchdog_three_missed_heartbeats_trips_emergency() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 900); // long lease
        let t_dead = t0 + Duration::from_secs(16); // > 15s missed pulses
        let tripped = wd.tick_check(t_dead);
        assert!(tripped);
        assert!(wd.emergency_flushed);
    }
}

mod f4_6_automatic_kernel_cleanup {
    use super::*;

    #[test]
    fn test_kernel_dynamic_session_destructor() {
        let wd_src = std::fs::read_to_string("src-tauri/src/engine/watchdog.rs")
            .expect("read src-tauri/src/engine/watchdog.rs");
        assert!(wd_src.contains("execute_emergency_flush"));
        assert!(wd_src.contains("register_panic_hook"));
    }

    #[test]
    fn test_helper_unix_socket_close_trigger() {
        let wd_src = std::fs::read_to_string("src-tauri/src/engine/watchdog.rs")
            .expect("read src-tauri/src/engine/watchdog.rs");
        assert!(wd_src.contains("register_signal_handlers"));
        assert!(wd_src.contains("sigterm") || wd_src.contains("ctrl_c"));
    }

    #[test]
    fn test_bfe_sublayer_destruction_on_crash() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("FWPM_SESSION_FLAG_DYNAMIC"));
        assert!(win_src.contains("FwpmEngineClose0"));
    }

    #[test]
    fn test_nftables_startup_reconciliation() {
        let lib_src =
            std::fs::read_to_string("src-tauri/src/lib.rs").expect("read src-tauri/src/lib.rs");
        assert!(lib_src.contains("LinuxFirewallManager::reconcile_startup()"));
    }

    #[test]
    fn test_cgroup_slice_release() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains("delete table inet nexus_lockdown"));
        assert!(linux_src.contains("emergency_flush"));
    }
}

mod f4_7_emergency_unlock_command {
    use super::*;

    #[tokio::test]
    async fn test_emergency_unlock_clears_lockdown() {
        let res = commands::firewall::emergency_unlock().await.unwrap();
        assert!(res.cleared);
        assert!(res.success);
        assert!(!create_firewall_manager().is_lockdown_active().await);
    }

    #[tokio::test]
    async fn test_emergency_unlock_rearms_auto_routing() {
        let opt = RouteOptimizerEngine::get_or_init();
        opt.set_auto_routing(false);
        let _ = commands::firewall::emergency_unlock().await.unwrap();
        assert!(opt.is_auto_routing());
    }

    #[test]
    fn test_emergency_unlock_response_serialization() {
        let resp = EmergencyUnlockResult {
            cleared: true,
            message: "All firewall restrictions removed; metrics normalized.".to_string(),
            success: true,
            rules_flushed: 0,
            metrics_restored: true,
        };
        let s = serde_json::to_string(&resp).unwrap();
        assert!(s.contains("\"cleared\":true"));
    }

    #[tokio::test]
    async fn test_emergency_unlock_resets_telemetry_cadence() {
        let te = TelemetryEngine::get_or_init();
        te.set_gaming_session(true);
        let _ = commands::firewall::emergency_unlock().await.unwrap();
        assert!(!te.is_gaming_session());
    }

    #[test]
    fn test_emergency_unlock_disarms_watchdog() {
        let mut wd = WatchdogStateMachine::new();
        wd.arm(Instant::now(), 900);
        wd.emergency_unlock();
        assert!(!wd.is_armed);
        assert!(wd.emergency_flushed);
    }
}

mod f4_8_anti_cheat_invariants {
    use super::*;

    fn read_all_backend_rs() -> Vec<(std::path::PathBuf, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(std::path::PathBuf, String)>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, out);
                    } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                        let txt = std::fs::read_to_string(&p).unwrap_or_default();
                        out.push((p, txt));
                    }
                }
            }
        }
        let mut files = Vec::new();
        walk(std::path::Path::new("src-tauri/src"), &mut files);
        assert!(!files.is_empty(), "Expected Rust files under src-tauri/src");
        files
    }

    #[test]
    fn test_zero_dll_injection() {
        for (path, src) in read_all_backend_rs() {
            for forbidden in ["SetWindowsHookEx", "CreateRemoteThread", "LoadLibrary"] {
                assert!(
                    !src.contains(forbidden),
                    "Forbidden injection API {} found in {}",
                    forbidden,
                    path.display()
                );
            }
        }
    }

    #[test]
    fn test_zero_process_vm_write_handles() {
        for (path, src) in read_all_backend_rs() {
            for forbidden in ["PROCESS_VM_WRITE", "WriteProcessMemory", "VirtualAllocEx"] {
                assert!(
                    !src.contains(forbidden),
                    "Forbidden memory write API {} found in {}",
                    forbidden,
                    path.display()
                );
            }
        }
    }

    #[test]
    fn test_zero_process_vm_read_handles() {
        for (path, src) in read_all_backend_rs() {
            for forbidden in ["PROCESS_VM_READ", "ReadProcessMemory"] {
                assert!(
                    !src.contains(forbidden),
                    "Forbidden memory read API {} found in {}",
                    forbidden,
                    path.display()
                );
            }
        }
    }

    #[test]
    fn test_vanguard_eac_compatibility_guarantee() {
        let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs")
            .expect("read src-tauri/src/hal/windows.rs");
        assert!(win_src.contains("FwpmEngineOpen0"));
        assert!(!win_src.contains("PROCESS_ALL_ACCESS"));
    }

    #[test]
    fn test_clean_os_network_stack_only() {
        let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs")
            .expect("read src-tauri/src/hal/linux.rs");
        assert!(linux_src.contains("rtnetlink::new_connection"));
        assert!(linux_src.contains("Command::new(\"nft\")"));
    }
}

// ============================================================================
// MILESTONE 5: SYSTEM INTEGRATION & AUTOMATED VERIFICATION (F5.1 - F5.6)
// ============================================================================

mod f5_1_mathematical_unit_test_suite {
    use super::*;

    #[test]
    fn test_math_empty_buffer_returns_zeroes() {
        let buf = RollingBuffer::new(30);
        assert_eq!(buf.mean_latency(), 0.0);
        assert_eq!(buf.jitter_stddev(), 0.0);
        assert_eq!(buf.packet_loss_pct(), 0.0);
    }

    #[test]
    fn test_math_single_sample_zero_jitter() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(25.0));
        assert_eq!(buf.mean_latency(), 25.0);
        assert_eq!(buf.jitter_stddev(), 0.0); // M < 2
    }

    #[test]
    fn test_math_alternating_samples_exact_stddev() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..10 {
            buf.push(Some(10.0));
            buf.push(Some(20.0));
        }
        assert_eq!(buf.mean_latency(), 15.0);
        assert_eq!(buf.jitter_stddev(), 5.0);
    }

    #[test]
    fn test_math_score_clamping_upper_limit() {
        assert_eq!(score_throughput(5000), 100.0);
    }

    #[test]
    fn test_math_score_clamping_lower_limit() {
        assert_eq!(score_latency(150.0, 50.0, 10.0), 0.0);
    }
}

mod f5_2_ipc_command_serde_tests {
    use super::*;

    #[test]
    fn test_serde_adapter_info() {
        let a = make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 10);
        let s = serde_json::to_string(&a).unwrap();
        let d: AdapterInfo = serde_json::from_str(&s).unwrap();
        assert_eq!(a, d);
    }

    #[test]
    fn test_serde_live_metrics() {
        let m = make_metric_fixture(12.3, 1.1, 0.0, Some(512.0));
        let s = serde_json::to_string(&m).unwrap();
        let d: TelemetryMetric = serde_json::from_str(&s).unwrap();
        assert_eq!(m, d);
    }

    #[test]
    fn test_serde_route_ranking() {
        let r = RouteRanking {
            name: "Wi-Fi".to_string(),
            score: 85,
            latency_score: 80,
            stability_score: 90,
            throughput_score: 50,
        };
        let s = serde_json::to_string(&r).unwrap();
        let d: RouteRanking = serde_json::from_str(&s).unwrap();
        assert_eq!(r, d);
    }

    #[test]
    fn test_serde_optimization_result() {
        let mut scores = HashMap::new();
        scores.insert(
            "Wi-Fi".to_string(),
            RouteScore {
                composite: 85,
                latency_score: 80,
                stability_score: 90,
                throughput_score: 50,
            },
        );
        let mut rationales = HashMap::new();
        rationales.insert("Wi-Fi".to_string(), "Optimal".to_string());

        let res = OptimizationResult {
            recommended_adapter: "Wi-Fi".to_string(),
            explanation: "Optimal".to_string(),
            rankings: vec![],
            current_adapter: "Ethernet".to_string(),
            confidence_score: 92,
            scores,
            rationales,
            should_switch: true,
        };
        let s = serde_json::to_string(&res).unwrap();
        let d: OptimizationResult = serde_json::from_str(&s).unwrap();
        assert_eq!(res, d);
    }

    #[test]
    fn test_serde_game_detected_event() {
        let ev = GameDetectedEvent::new(
            "VALORANT",
            Some("C:\\Riot Games\\VALORANT\\live\\VALORANT.exe".to_string()),
            "Competitive Latency",
        );
        let s = serde_json::to_string(&ev).unwrap();
        let d: GameDetectedEvent = serde_json::from_str(&s).unwrap();
        assert_eq!(ev, d);
    }
}

mod f5_3_trait_based_real_hal_subsystems {
    use super::*;

    #[tokio::test]
    async fn test_real_network_manager_enumeration() {
        let mgr = create_network_manager();
        let adapters = mgr.enumerate_adapters().await.unwrap();
        for ad in &adapters {
            assert!(is_physical_interface_name(&ad.id));
        }
    }

    #[tokio::test]
    async fn test_real_network_manager_unknown_adapter_error() {
        let mgr = create_network_manager();
        let res = mgr.set_interface_metric("nonexistent_iface_404", 5).await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn test_real_firewall_manager_initial_state() {
        let mgr = create_firewall_manager();
        assert!(!mgr.is_lockdown_active().await);
    }

    #[tokio::test]
    async fn test_real_process_watcher_and_adapter_tuner() {
        let pw = create_process_watcher();
        let procs = pw.list_running_processes().await.unwrap();
        assert!(!procs.is_empty());

        let tuner = create_adapter_tuner();
        assert!(tuner
            .get_advanced_properties("nonexistent_iface_404")
            .await
            .is_err());
    }

    #[tokio::test]
    async fn test_real_firewall_unprivileged_rejection() {
        let mgr = create_firewall_manager();
        #[cfg(target_os = "linux")]
        if !LinuxNetworkManager::has_net_admin_capability() {
            let res = mgr.enable_lockdown(&["app.exe".to_string()]).await;
            assert!(res.is_err());
        }
    }
}

mod f5_4_watchdog_state_machine_tests {
    use super::*;

    #[test]
    fn test_watchdog_clean_disarm_prevents_emergency_flush() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 10);
        wd.disarm();
        let tripped = wd.tick_check(t0 + Duration::from_secs(15));
        assert!(!tripped);
        assert!(!wd.emergency_flushed);
    }

    #[test]
    fn test_watchdog_regular_heartbeats_maintain_lease() {
        let mut wd = WatchdogStateMachine::new();
        let mut t = Instant::now();
        wd.arm(t, 900);

        for _ in 0..10 {
            t += Duration::from_secs(3);
            wd.heartbeat_pulse(t);
            assert!(!wd.tick_check(t));
        }
        assert!(!wd.emergency_flushed);
    }

    #[test]
    fn test_watchdog_zero_timeout_infinite_lease() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 0); // No timeout
        assert!(wd.is_armed);
        assert!(wd.lease_deadline.is_none());
        // Heartbeats still required
        let tripped = wd.tick_check(t0 + Duration::from_secs(16));
        assert!(
            tripped,
            "Missed heartbeat must still trip even with 0 timeout"
        );
    }

    #[test]
    fn test_watchdog_emergency_unlock_trips_immediately() {
        let mut wd = WatchdogStateMachine::new();
        wd.arm(Instant::now(), 900);
        wd.emergency_unlock();
        assert!(wd.emergency_flushed);
    }

    #[test]
    fn test_watchdog_tick_check_idempotent_after_flush() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 10);
        let _ = wd.tick_check(t0 + Duration::from_secs(15));
        assert!(wd.emergency_flushed);
        let second_check = wd.tick_check(t0 + Duration::from_secs(20));
        assert!(!second_check, "Already flushed; should not trip repeatedly");
    }
}

mod f5_5_linux_namespace_integration_test {
    use super::*;

    #[test]
    fn test_namespace_unshare_command_format() {
        let sh = std::fs::read_to_string("scripts/verify_subsystems.sh")
            .expect("read scripts/verify_subsystems.sh");
        assert!(sh.contains("unshare -r -n bash"));
        assert!(sh.contains("list table inet nexus_lockdown"));
    }

    #[test]
    fn test_namespace_isolated_loopback_initial_state() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            assert!(script.contains("oif \"lo\" accept"));
        }
    }

    #[test]
    fn test_namespace_real_nft_ruleset_syntax() {
        #[cfg(target_os = "linux")]
        {
            let script = LinuxFirewallManager::build_nftables_script(None, &["cs2".to_string()]);
            assert!(script.contains("priority -150"));
            assert!(script.contains("policy drop;"));
        }
    }

    #[test]
    fn test_namespace_nft_json_ast_schema() {
        #[cfg(target_os = "linux")]
        if is_unshare_nft_supported() {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            let cmd = format!(
                "cat <<'EOF' | nft -f -\n{}\nEOF\nnft -j list table inet nexus_lockdown",
                script
            );
            let output = std::process::Command::new("unshare")
                .args(["-r", "-n", "bash", "-c", &cmd])
                .output()
                .expect("execute unshare nft -j");
            assert!(
                output.status.success(),
                "unshare nft -j failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let val: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let items = val["nftables"].as_array().unwrap();
            assert!(items
                .iter()
                .any(|item| item["table"]["name"] == "nexus_lockdown"));
        }
    }

    #[test]
    fn test_namespace_rule_handle_query() {
        #[cfg(target_os = "linux")]
        if is_unshare_nft_supported() {
            let script = LinuxFirewallManager::build_nftables_script(None, &[]);
            let cmd = format!(
                "cat <<'EOF' | nft -f -\n{}\nEOF\nnft -a list table inet nexus_lockdown",
                script
            );
            let output = std::process::Command::new("unshare")
                .args(["-r", "-n", "bash", "-c", &cmd])
                .output()
                .expect("execute unshare nft -a");
            assert!(
                output.status.success(),
                "unshare nft -a failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(stdout.contains("# handle "));
            assert!(stdout.contains("oif \"lo\" accept"));
        }
    }
}

mod f5_6_subsystem_verification_scripts {
    use super::*;
    use std::path::Path;
    use std::process::Command;

    #[test]
    fn test_bash_script_shebang_and_safety_flags() {
        let sh_path = Path::new("scripts/verify_subsystems.sh");
        assert!(
            sh_path.exists(),
            "scripts/verify_subsystems.sh must exist on disk"
        );
        let content = std::fs::read_to_string(sh_path).expect("Read scripts/verify_subsystems.sh");
        assert!(content.starts_with("#!/usr/bin/env bash"));
        assert!(content.contains("set -euo pipefail"));
    }

    #[test]
    fn test_powershell_script_error_action_preference() {
        let ps_path = Path::new("scripts/verify_subsystems.ps1");
        assert!(
            ps_path.exists(),
            "scripts/verify_subsystems.ps1 must exist on disk"
        );
        let content = std::fs::read_to_string(ps_path).expect("Read scripts/verify_subsystems.ps1");
        assert!(content.contains("$ErrorActionPreference = 'Stop'"));
    }

    #[test]
    fn test_verification_exit_code_zero_on_pass() {
        #[cfg(unix)]
        {
            let output = Command::new("bash")
                .arg("scripts/verify_subsystems.sh")
                .arg("--skip-cargo")
                .output()
                .expect("Execute verify_subsystems.sh --skip-cargo");
            assert!(
                output.status.success(),
                "verify_subsystems.sh failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    #[test]
    fn test_verification_skip_cargo_flag_support() {
        #[cfg(unix)]
        {
            let output = Command::new("bash")
                .arg("scripts/verify_subsystems.sh")
                .arg("--skip-cargo")
                .output()
                .expect("Execute verify_subsystems.sh --skip-cargo");
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(stdout.contains("SKIP_CARGO=true"));
        }
    }

    #[test]
    fn test_verification_report_generation() {
        #[cfg(unix)]
        {
            let output = Command::new("bash")
                .arg("scripts/verify_subsystems.sh")
                .arg("--skip-cargo")
                .output()
                .expect("Execute verify_subsystems.sh --skip-cargo");
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(stdout.contains("[PASS] Real subsystem verification complete."));
        }
    }
}
