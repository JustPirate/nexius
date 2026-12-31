//! Empirical Truth Table & Downstream Consumers Stress Suite for Milestone 8 (Iteration 2)
//!
//! Validates:
//! 1. All 37 entries in the classification truth table for `classify_windows_adapter`.
//! 2. Downstream consumer `resolve_windows_link_speed` across the 37 adapters and edge speeds.
//! 3. Downstream consumer `get_network_adapters` with WindowsNetworkManager override.
//! 4. Downstream consumer route optimizer scoring and ranking across classified adapters.
//! 5. Adversarial edge cases: conflicting keywords, giant strings, unicode, and boundary NDIS types.

use nexus_net_lib::engine::route_optimizer::{evaluate_candidate_routes, score_throughput};
use nexus_net_lib::hal::windows::WindowsNetworkManager;
use nexus_net_lib::hal::set_network_manager_override;
use nexus_net_lib::models::{AdapterInfo, RouteGoal, TelemetryMetric};
use std::collections::HashMap;
use std::sync::Arc;

struct TruthTableEntry {
    index: usize,
    if_type: u32,
    name: &'static str,
    desc: &'static str,
    expected_cat: &'static str,
    expected_friendly: &'static str,
    expected_is_wireless: bool,
    expected_is_cellular: bool,
    rule_name: &'static str,
}

const TRUTH_TABLE_37: [TruthTableEntry; 37] = [
    // 1-4: NDIS IfType 71 Authoritative Wi-Fi
    TruthTableEntry {
        index: 1,
        if_type: 71,
        name: "Wi-Fi",
        desc: "Intel(R) Wi-Fi 6 AX200",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Authoritative NDIS IfType 71",
    },
    TruthTableEntry {
        index: 2,
        if_type: 71,
        name: "Wireless Network Connection",
        desc: "Qualcomm Atheros AR9287",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Authoritative NDIS IfType 71",
    },
    TruthTableEntry {
        index: 3,
        if_type: 71,
        name: "RandomName",
        desc: "RandomDesc",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Authoritative NDIS IfType 71 (stress)",
    },
    TruthTableEntry {
        index: 4,
        if_type: 71,
        name: "Cellular",
        desc: "Sierra Wireless EM7455",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Authoritative NDIS IfType 71 takes absolute priority",
    },
    // 5-8: NDIS IfType 243 / 244 Authoritative Cellular
    TruthTableEntry {
        index: 5,
        if_type: 243,
        name: "Cellular",
        desc: "Fibocom L850-GL",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Authoritative NDIS IfType 243 (IF_TYPE_WWANPP)",
    },
    TruthTableEntry {
        index: 6,
        if_type: 243,
        name: "Unknown",
        desc: "Unknown",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Authoritative NDIS IfType 243",
    },
    TruthTableEntry {
        index: 7,
        if_type: 244,
        name: "Cellular 2",
        desc: "Sierra Wireless EM7455",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Authoritative NDIS IfType 244 (IF_TYPE_WWANPP2)",
    },
    TruthTableEntry {
        index: 8,
        if_type: 244,
        name: "Unknown",
        desc: "Unknown",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Authoritative NDIS IfType 244",
    },
    // 9-18: Cellular & Mobile Broadband Heuristics
    TruthTableEntry {
        index: 9,
        if_type: 0,
        name: "Mobile Broadband",
        desc: "Sierra Wireless EM7455",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Cellular keyword (sierra wireless & mobile)",
    },
    TruthTableEntry {
        index: 10,
        if_type: 0,
        name: "Cellular",
        desc: "LTE Modem",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Cellular keyword (cellular)",
    },
    TruthTableEntry {
        index: 11,
        if_type: 6,
        name: "CELLULAR",
        desc: "Fibocom Mobile Module",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Cellular keyword (cellular, mobile)",
    },
    TruthTableEntry {
        index: 12,
        if_type: 0,
        name: "Tethering",
        desc: "USB Network Interface",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Tethering keyword (tethering)",
    },
    TruthTableEntry {
        index: 13,
        if_type: 0,
        name: "Ethernet 3",
        desc: "Remote NDIS Compatible Device",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Tethering keyword (remote ndis)",
    },
    TruthTableEntry {
        index: 14,
        if_type: 0,
        name: "Ethernet 4",
        desc: "NDIS 6.0 Mobile Device",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Cellular keyword (mobile, ndis)",
    },
    TruthTableEntry {
        index: 15,
        if_type: 0,
        name: "NetWWAN",
        desc: "WWAN Qualcomm Snapdragon X55 5G Modem",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Cellular keyword (wwan)",
    },
    TruthTableEntry {
        index: 16,
        if_type: 6,
        name: "Mobile Broadband",
        desc: "WWAN Device",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Cellular keyword (mobile, wwan)",
    },
    TruthTableEntry {
        index: 17,
        if_type: 0,
        name: "Cellular",
        desc: "Telit LN920 4G LTE",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Cellular keyword (cellular)",
    },
    TruthTableEntry {
        index: 18,
        if_type: 0,
        name: "Cellular",
        desc: "Quectel RM500Q-GL 5G",
        expected_cat: "Cellular",
        expected_friendly: "USB tethering",
        expected_is_wireless: false,
        expected_is_cellular: true,
        rule_name: "Cellular keyword (cellular)",
    },
    // 19-29: Wi-Fi Heuristics
    TruthTableEntry {
        index: 19,
        if_type: 0,
        name: "Wi-Fi",
        desc: "Intel(R) Wi-Fi 6E AX211 160MHz",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (wi-fi)",
    },
    TruthTableEntry {
        index: 20,
        if_type: 0,
        name: "Wireless Network Connection",
        desc: "Killer(R) Wi-Fi 6 AX1650x 160MHz Wireless Network Adapter",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (wi-fi, wireless)",
    },
    TruthTableEntry {
        index: 21,
        if_type: 0,
        name: "Wi-Fi 2",
        desc: "Generic 802.11ac Wireless NIC",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (wi-fi, 802.11, wireless)",
    },
    TruthTableEntry {
        index: 22,
        if_type: 6,
        name: "WLAN",
        desc: "Realtek 8821CE Wireless LAN 802.11ac",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (wireless, 802.11)",
    },
    TruthTableEntry {
        index: 23,
        if_type: 0,
        name: "Wlan0",
        desc: "802.11ax Wireless Network Adapter",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (802.11, wireless)",
    },
    TruthTableEntry {
        index: 24,
        if_type: 0,
        name: "wIreLeSs",
        desc: "Generic Network Card",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword case-insensitive (wireless)",
    },
    TruthTableEntry {
        index: 25,
        if_type: 0,
        name: "Ethernet 5",
        desc: "Qualcomm Atheros Wireless Network Adapter",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (wireless)",
    },
    TruthTableEntry {
        index: 26,
        if_type: 0,
        name: "Net1",
        desc: "Intel(R) Wi-Fi 6E AX211 160MHz",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (wi-fi)",
    },
    TruthTableEntry {
        index: 27,
        if_type: 999,
        name: "PhysicalAdapter",
        desc: "802.11ac Dual Band Wireless",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (802.11, wireless)",
    },
    TruthTableEntry {
        index: 28,
        if_type: 0,
        name: "Wi-Fi",
        desc: "MediaTek Wi-Fi 6 MT7921 Wireless LAN Card",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (wi-fi, wireless)",
    },
    TruthTableEntry {
        index: 29,
        if_type: 0,
        name: "Wi-Fi",
        desc: "Broadcom 802.11ac Network Adapter",
        expected_cat: "Wi-Fi",
        expected_friendly: "Wi-Fi",
        expected_is_wireless: true,
        expected_is_cellular: false,
        rule_name: "Wi-Fi keyword (wi-fi, 802.11)",
    },
    // 30-37: Ethernet Default Fallthrough
    TruthTableEntry {
        index: 30,
        if_type: 6,
        name: "Ethernet",
        desc: "Intel(R) Ethernet Controller I225-V",
        expected_cat: "Ethernet",
        expected_friendly: "Ethernet",
        expected_is_wireless: false,
        expected_is_cellular: false,
        rule_name: "Ethernet default fallthrough",
    },
    TruthTableEntry {
        index: 31,
        if_type: 6,
        name: "Ethernet 2",
        desc: "Realtek PCIe GbE Family Controller",
        expected_cat: "Ethernet",
        expected_friendly: "Ethernet",
        expected_is_wireless: false,
        expected_is_cellular: false,
        rule_name: "Ethernet default fallthrough",
    },
    TruthTableEntry {
        index: 32,
        if_type: 0,
        name: "Local Area Connection",
        desc: "Broadcom NetLink Gigabit",
        expected_cat: "Ethernet",
        expected_friendly: "Ethernet",
        expected_is_wireless: false,
        expected_is_cellular: false,
        rule_name: "Ethernet default fallthrough",
    },
    TruthTableEntry {
        index: 33,
        if_type: 6,
        name: "Ethernet",
        desc: "Intel(R) I219-V",
        expected_cat: "Ethernet",
        expected_friendly: "Ethernet",
        expected_is_wireless: false,
        expected_is_cellular: false,
        rule_name: "Ethernet default fallthrough",
    },
    TruthTableEntry {
        index: 34,
        if_type: 0,
        name: "Local Area Connection",
        desc: "Broadcom NetXtreme",
        expected_cat: "Ethernet",
        expected_friendly: "Ethernet",
        expected_is_wireless: false,
        expected_is_cellular: false,
        rule_name: "Ethernet default fallthrough",
    },
    TruthTableEntry {
        index: 35,
        if_type: 24,
        name: "Loopback",
        desc: "Software Loopback",
        expected_cat: "Ethernet",
        expected_friendly: "Ethernet",
        expected_is_wireless: false,
        expected_is_cellular: false,
        rule_name: "Ethernet default fallthrough",
    },
    TruthTableEntry {
        index: 36,
        if_type: 131,
        name: "Tunnel",
        desc: "Tunnel Interface",
        expected_cat: "Ethernet",
        expected_friendly: "Ethernet",
        expected_is_wireless: false,
        expected_is_cellular: false,
        rule_name: "Ethernet default fallthrough",
    },
    TruthTableEntry {
        index: 37,
        if_type: u32::MAX,
        name: "CorruptType",
        desc: "Generic Ethernet",
        expected_cat: "Ethernet",
        expected_friendly: "Ethernet",
        expected_is_wireless: false,
        expected_is_cellular: false,
        rule_name: "Ethernet default fallthrough",
    },
];

#[test]
fn test_truth_table_all_37_entries_empirically() {
    assert_eq!(TRUTH_TABLE_37.len(), 37);

    for entry in &TRUTH_TABLE_37 {
        let (friendly, cat, is_w, is_c) =
            WindowsNetworkManager::classify_windows_adapter(entry.if_type, entry.name, entry.desc);

        assert_eq!(
            cat, entry.expected_cat,
            "Entry #{}: Category mismatch for if_type={}, name='{}', desc='{}' [{}]",
            entry.index, entry.if_type, entry.name, entry.desc, entry.rule_name
        );
        assert_eq!(
            friendly, entry.expected_friendly,
            "Entry #{}: Friendly name mismatch for if_type={}, name='{}', desc='{}' [{}]",
            entry.index, entry.if_type, entry.name, entry.desc, entry.rule_name
        );
        assert_eq!(
            is_w, entry.expected_is_wireless,
            "Entry #{}: is_wireless mismatch for if_type={}, name='{}', desc='{}' [{}]",
            entry.index, entry.if_type, entry.name, entry.desc, entry.rule_name
        );
        assert_eq!(
            is_c, entry.expected_is_cellular,
            "Entry #{}: is_cellular mismatch for if_type={}, name='{}', desc='{}' [{}]",
            entry.index, entry.if_type, entry.name, entry.desc, entry.rule_name
        );
    }
}

#[test]
fn test_downstream_resolve_windows_link_speed_all_37_entries() {
    for entry in &TRUTH_TABLE_37 {
        let (_friendly, _cat, is_w, is_c) =
            WindowsNetworkManager::classify_windows_adapter(entry.if_type, entry.name, entry.desc);

        // 1. Unreported / Zero speed -> nominal profile fallback
        let speed_fallback = WindowsNetworkManager::resolve_windows_link_speed(0, is_w, is_c);
        let expected_nominal = if is_w {
            512
        } else if is_c {
            312
        } else {
            1000
        };
        assert_eq!(
            speed_fallback, expected_nominal,
            "Entry #{}: Zero speed nominal fallback failed",
            entry.index
        );

        // 2. Sentinel u64::MAX -> nominal profile fallback
        let speed_max = WindowsNetworkManager::resolve_windows_link_speed(u64::MAX, is_w, is_c);
        assert_eq!(
            speed_max, expected_nominal,
            "Entry #{}: Sentinel u64::MAX nominal fallback failed",
            entry.index
        );

        // 3. Sub-Mbps (< 1_000_000 bps) -> nominal profile fallback
        let speed_sub = WindowsNetworkManager::resolve_windows_link_speed(500_000, is_w, is_c);
        assert_eq!(
            speed_sub, expected_nominal,
            "Entry #{}: Sub-Mbps nominal fallback failed",
            entry.index
        );

        // 4. Valid reported speeds in bps -> Mbps conversion
        assert_eq!(
            WindowsNetworkManager::resolve_windows_link_speed(100_000_000, is_w, is_c),
            100,
            "Entry #{}: 100 Mbps conversion failed",
            entry.index
        );
        assert_eq!(
            WindowsNetworkManager::resolve_windows_link_speed(1_000_000_000, is_w, is_c),
            1000,
            "Entry #{}: 1000 Mbps conversion failed",
            entry.index
        );
        assert_eq!(
            WindowsNetworkManager::resolve_windows_link_speed(2_500_000_000, is_w, is_c),
            2500,
            "Entry #{}: 2.5 Gbps conversion failed",
            entry.index
        );
    }
}

#[test]
fn test_downstream_route_optimizer_scoring_on_classified_adapters() {
    // Construct 3 representative adapters from the truth table:
    // 1. Sierra Wireless EM7455 (Entry #7: if_type=244) -> Cellular
    let (_f_cell, c_cell, w_cell, is_cell) =
        WindowsNetworkManager::classify_windows_adapter(244, "Cellular 2", "Sierra Wireless EM7455");
    let speed_cell = WindowsNetworkManager::resolve_windows_link_speed(0, w_cell, is_cell);
    assert_eq!(c_cell, "Cellular");
    assert_eq!(speed_cell, 312);

    let cell_adapter = AdapterInfo {
        id: "cell0".to_string(),
        name: "Cellular 2".to_string(),
        display_name: "Sierra Wireless EM7455".to_string(),
        ip_addresses: vec!["10.0.0.50".to_string()],
        gateway: Some("10.0.0.1".to_string()),
        is_up: true,
        is_wireless: w_cell,
        link_speed_mbps: speed_cell,
        current_metric: 45,
        adapter_type: Some(c_cell.to_string()),
        ip_address: Some("10.0.0.50".to_string()),
        is_active: Some(false),
        is_default: Some(false),
    };

    // 2. Intel Wi-Fi 6 AX200 (Entry #1: if_type=71) -> Wi-Fi
    let (_f_wifi, c_wifi, w_wifi, is_wifi) =
        WindowsNetworkManager::classify_windows_adapter(71, "Wi-Fi", "Intel(R) Wi-Fi 6 AX200");
    let speed_wifi = WindowsNetworkManager::resolve_windows_link_speed(0, w_wifi, is_wifi);
    assert_eq!(c_wifi, "Wi-Fi");
    assert_eq!(speed_wifi, 512);

    let wifi_adapter = AdapterInfo {
        id: "wifi0".to_string(),
        name: "Wi-Fi".to_string(),
        display_name: "Intel(R) Wi-Fi 6 AX200".to_string(),
        ip_addresses: vec!["192.168.1.100".to_string()],
        gateway: Some("192.168.1.1".to_string()),
        is_up: true,
        is_wireless: w_wifi,
        link_speed_mbps: speed_wifi,
        current_metric: 35,
        adapter_type: Some(c_wifi.to_string()),
        ip_address: Some("192.168.1.100".to_string()),
        is_active: Some(true),
        is_default: Some(false),
    };

    // 3. Intel Ethernet I225-V (Entry #30: if_type=6) -> Ethernet
    let (_f_eth, c_eth, w_eth, is_eth) =
        WindowsNetworkManager::classify_windows_adapter(6, "Ethernet", "Intel(R) Ethernet Controller I225-V");
    let speed_eth = WindowsNetworkManager::resolve_windows_link_speed(0, w_eth, is_eth);
    assert_eq!(c_eth, "Ethernet");
    assert_eq!(speed_eth, 1000);

    let eth_adapter = AdapterInfo {
        id: "eth0".to_string(),
        name: "Ethernet".to_string(),
        display_name: "Intel(R) Ethernet Controller I225-V".to_string(),
        ip_addresses: vec!["192.168.1.101".to_string()],
        gateway: Some("192.168.1.1".to_string()),
        is_up: true,
        is_wireless: w_eth,
        link_speed_mbps: speed_eth,
        current_metric: 25,
        adapter_type: Some(c_eth.to_string()),
        ip_address: Some("192.168.1.101".to_string()),
        is_active: Some(false),
        is_default: Some(true),
    };

    // Check throughput score component calculation
    let tp_eth = score_throughput(speed_eth);
    let tp_wifi = score_throughput(speed_wifi);
    let tp_cell = score_throughput(speed_cell);

    assert_eq!(tp_eth, 100.0, "Ethernet (1000 Mbps) must saturate throughput score at 100");
    assert_eq!(tp_wifi, 51.2, "Wi-Fi (512 Mbps) throughput score must be 51.2");
    assert_eq!(tp_cell, 31.2, "Cellular (312 Mbps) throughput score must be 31.2");

    // Evaluate candidate routes with all 3 adapters present
    let adapters = vec![eth_adapter, wifi_adapter, cell_adapter];
    let mut metrics = HashMap::new();

    // Equal baseline telemetry: 10ms RTT, 1ms jitter, 0% loss for all
    for name in &["Ethernet", "Wi-Fi", "Cellular 2"] {
        metrics.insert(
            name.to_string(),
            TelemetryMetric {
                latency_ms: 10.0,
                jitter_ms: 1.0,
                packet_loss_pct: 0.0,
                bytes_rx_sec: 1_000_000,
                bytes_tx_sec: 500_000,
                throughput_mbps: None,
                last_updated: None,
            },
        );
    }

    // 1. Throughput goal: Ethernet > Wi-Fi > Cellular
    let res_tp = evaluate_candidate_routes(RouteGoal::Throughput, &adapters, &metrics, Some("Ethernet"));
    assert_eq!(res_tp.rankings.len(), 3);
    assert_eq!(res_tp.rankings[0].name, "Ethernet");
    assert_eq!(res_tp.rankings[1].name, "Wi-Fi");
    assert_eq!(res_tp.rankings[2].name, "Cellular 2");
    assert_eq!(res_tp.rankings[0].throughput_score, 100);
    assert_eq!(res_tp.rankings[1].throughput_score, 51);
    assert_eq!(res_tp.rankings[2].throughput_score, 31);

    // 2. Balanced goal with realistic metrics:
    // Ethernet: 8ms, Wi-Fi: 14ms, Cellular: 45ms (with 5ms jitter and 1% loss)
    metrics.insert(
        "Ethernet".to_string(),
        TelemetryMetric {
            latency_ms: 8.0,
            jitter_ms: 0.5,
            packet_loss_pct: 0.0,
            bytes_rx_sec: 10_000_000,
            bytes_tx_sec: 5_000_000,
            throughput_mbps: None,
            last_updated: None,
        },
    );
    metrics.insert(
        "Wi-Fi".to_string(),
        TelemetryMetric {
            latency_ms: 14.0,
            jitter_ms: 2.0,
            packet_loss_pct: 0.0,
            bytes_rx_sec: 5_000_000,
            bytes_tx_sec: 2_000_000,
            throughput_mbps: None,
            last_updated: None,
        },
    );
    metrics.insert(
        "Cellular 2".to_string(),
        TelemetryMetric {
            latency_ms: 45.0,
            jitter_ms: 5.0,
            packet_loss_pct: 1.0,
            bytes_rx_sec: 1_000_000,
            bytes_tx_sec: 500_000,
            throughput_mbps: None,
            last_updated: None,
        },
    );

    let res_balanced = evaluate_candidate_routes(RouteGoal::Balanced, &adapters, &metrics, Some("Wi-Fi"));
    assert_eq!(res_balanced.rankings.len(), 3);
    // Ethernet must win over Wi-Fi and Cellular
    assert_eq!(res_balanced.rankings[0].name, "Ethernet");
    assert_eq!(res_balanced.rankings[1].name, "Wi-Fi");
    assert_eq!(res_balanced.rankings[2].name, "Cellular 2");
    assert!(
        res_balanced.rankings[0].score > res_balanced.rankings[1].score,
        "Ethernet score must exceed Wi-Fi score"
    );
    assert!(
        res_balanced.rankings[1].score > res_balanced.rankings[2].score,
        "Wi-Fi score must exceed Cellular score"
    );
}

#[tokio::test]
async fn test_downstream_get_network_adapters_override_compliance() {
    let win_mgr = Arc::new(WindowsNetworkManager::new());
    set_network_manager_override(Some(win_mgr.clone()));

    // Non-Windows environment returns Ok(vec![]) without synthetic mock fallback
    let adapters = nexus_net_lib::commands::adapters::get_network_adapters()
        .await
        .expect("get_network_adapters must succeed");

    assert!(
        adapters.is_empty(),
        "WindowsNetworkManager on Linux host must return empty adapter list, got: {:?}",
        adapters
    );

    // Reset override
    set_network_manager_override(None);
}

#[test]
fn test_adversarial_casing_and_conflicting_keywords() {
    // 1. Conflicting keywords: "Cellular Wi-Fi"
    // Tier 2 (cellular) is prioritized before Tier 3 (wi-fi) -> Must be Cellular!
    let (friendly, cat, is_w, is_c) =
        WindowsNetworkManager::classify_windows_adapter(0, "Cellular Wi-Fi", "Generic Adapter");
    assert_eq!(cat, "Cellular");
    assert_eq!(friendly, "USB tethering");
    assert!(!is_w);
    assert!(is_c);

    // 2. Conflicting keywords: "Wi-Fi Tethering"
    // Contains "tethering" -> Tier 2 triggers -> Cellular!
    let (friendly, cat, is_w, is_c) =
        WindowsNetworkManager::classify_windows_adapter(0, "Wi-Fi Tethering", "Mobile AP");
    assert_eq!(cat, "Cellular");
    assert_eq!(friendly, "USB tethering");
    assert!(!is_w);
    assert!(is_c);

    // 3. Conflicting keywords: "Sierra Wireless 802.11ax"
    // Contains "sierra wireless" -> Tier 2 triggers -> Cellular!
    let (friendly, cat, is_w, is_c) =
        WindowsNetworkManager::classify_windows_adapter(0, "Net", "Sierra Wireless 802.11ax");
    assert_eq!(cat, "Cellular");
    assert_eq!(friendly, "USB tethering");
    assert!(!is_w);
    assert!(is_c);

    // 4. Case-insensitivity: cElLuLaR, wI-fI, eThErNeT
    let (_, cat, _, _) = WindowsNetworkManager::classify_windows_adapter(0, "cElLuLaR", "dev");
    assert_eq!(cat, "Cellular");
    let (_, cat, _, _) = WindowsNetworkManager::classify_windows_adapter(0, "wI-fI", "dev");
    assert_eq!(cat, "Wi-Fi");
    let (_, cat, _, _) = WindowsNetworkManager::classify_windows_adapter(0, "eThErNeT", "dev");
    assert_eq!(cat, "Ethernet");

    // 5. Massive 10,000-character description with cellular keyword buried in middle
    let mut massive_desc = "a".repeat(5000);
    massive_desc.push_str(" sierra wireless ");
    massive_desc.push_str(&"b".repeat(5000));
    let (_, cat, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(0, "Adapter", &massive_desc);
    assert_eq!(cat, "Cellular");
    assert!(!is_w);
    assert!(is_c);

    // 6. Massive 10,000-character description with wifi keyword buried in middle
    let mut massive_desc_wifi = "x".repeat(5000);
    massive_desc_wifi.push_str(" 802.11 ");
    massive_desc_wifi.push_str(&"y".repeat(5000));
    let (_, cat, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(0, "Adapter", &massive_desc_wifi);
    assert_eq!(cat, "Wi-Fi");
    assert!(is_w);
    assert!(!is_c);

    // 7. Unicode and special characters
    let (_, cat, _, _) = WindowsNetworkManager::classify_windows_adapter(0, "🌐 Wi-Fi 网络", "無線LAN 802.11ax");
    assert_eq!(cat, "Wi-Fi");

    let (_, cat, _, _) = WindowsNetworkManager::classify_windows_adapter(0, "📱 Cellular 网络", "Mobile 5G Modem");
    assert_eq!(cat, "Cellular");

    // 8. Empty strings fallback to Ethernet
    let (friendly, cat, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(0, "", "");
    assert_eq!(cat, "Ethernet");
    assert_eq!(friendly, "Ethernet");
    assert!(!is_w);
    assert!(!is_c);
}
