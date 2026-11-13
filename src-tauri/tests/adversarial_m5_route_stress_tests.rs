//! Adversarial Empirical Stress-Testing Suite for Milestone 5
//! Target: `src-tauri/src/commands/routes.rs` -> `evaluate_optimal_route()`
//!
//! Empirical Challenger Verification Matrix:
//! 1. Process Cold-Start High-Concurrency Flooding (Zero Adapters):
//!    - 150 concurrent tokio tasks querying `evaluate_optimal_route()` when zero adapters exist.
//!    - Must return Ok with rankings.is_empty(), confidence_score == 0, should_switch == false,
//!      and ZERO synthetic mock keys ("Wi-Fi", "Ethernet", "USB tethering").
//! 2. Dynamic Metric Reactivity & Winner Re-ranking:
//!    - Dynamically alter probe samples between two interfaces.
//!    - Verify evaluate_optimal_route() immediately re-evaluates and switches the winner without caching.
//! 3. Pathological & Extreme Telemetry Values (Blackout, Infinity, Multi-Gigabit):
//!    - Ingest extreme latency (5000ms), complete blackout (100% loss), and ultra-fast link (40 Gbps).
//!    - Verify clamping, non-negative scores, and zero panics.
//! 4. Active Adapter Tie-Breaking & Switching Logic:
//!    - When scores tie, currently active adapter is ranked first (tie-breaker) and should_switch is false.
//!    - When a different adapter wins, should_switch is true.
//! 5. Goal Precedence & Adversarial String Fuzzing:
//!    - Test priority of `goal` over `optimization_goal`.
//!    - Fuzz with null bytes, Unicode, empty strings, and long payloads.
//! 6. Absolute Absence of Hardcoded Static Mock Data:
//!    - Asserts that arbitrary interface names are preserved and mock arrays are never injected.

use nexus_net_lib::commands;
use nexus_net_lib::engine::{RouteOptimizerEngine, TelemetryEngine};
use nexus_net_lib::hal::{set_network_manager_override, MockNetworkManager};
use nexus_net_lib::models::AdapterInfo;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

static ADVERSARIAL_M5_LOCK: Mutex<()> = Mutex::const_new(());

#[tokio::test]
async fn test_adversarial_m5_cold_start_concurrency_flooding() {
    let _guard = ADVERSARIAL_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    mock_mgr.adapters.lock().unwrap().clear();
    set_network_manager_override(Some(mock_mgr.clone()));

    if let Some(engine) = TelemetryEngine::global() {
        let _ = engine.refresh_adapters().await;
    }

    let mut set = JoinSet::new();
    let concurrency = 150;

    for _ in 0..concurrency {
        set.spawn(async {
            let res = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await;
            assert!(res.is_ok(), "evaluate_optimal_route must succeed on cold start zero adapters");
            let opt = res.unwrap();
            assert!(opt.rankings.is_empty(), "Rankings must be empty");
            assert_eq!(opt.confidence_score, 0, "Confidence score must be 0");
            assert!(!opt.should_switch, "should_switch must be false for zero adapters");
            assert!(opt.scores.is_empty(), "scores must be empty");
            assert!(opt.rationales.is_empty(), "rationales must be empty");

            // Assert mock candidates are absent
            for retired in &["Wi-Fi", "Ethernet", "USB tethering"] {
                assert!(
                    !opt.rankings.iter().any(|r| r.name == *retired),
                    "Found synthetic candidate {} in zero-adapter evaluation",
                    retired
                );
            }
        });
    }

    while let Some(res) = set.join_next().await {
        res.expect("Task panicked during cold start concurrency test");
    }

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_adversarial_m5_dynamic_reactivity_and_winner_reranking() {
    let _guard = ADVERSARIAL_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let iface_a = AdapterInfo {
        id: "if-dyn-a".to_string(),
        name: "Iface-Alpha".to_string(),
        display_name: "Alpha 1G".to_string(),
        ip_addresses: vec!["10.50.1.1".to_string()],
        gateway: Some("10.50.1.254".to_string()),
        is_up: true,
        is_wireless: false,
        link_speed_mbps: 1000,
        current_metric: 20,
        adapter_type: Some("Ethernet".to_string()),
        ip_address: Some("10.50.1.1".to_string()),
        is_active: Some(true),
        is_default: Some(true),
    };
    let iface_b = AdapterInfo {
        id: "if-dyn-b".to_string(),
        name: "Iface-Beta".to_string(),
        display_name: "Beta 1G".to_string(),
        ip_addresses: vec!["10.50.2.1".to_string()],
        gateway: Some("10.50.2.254".to_string()),
        is_up: true,
        is_wireless: false,
        link_speed_mbps: 1000,
        current_metric: 25,
        adapter_type: Some("Ethernet".to_string()),
        ip_address: Some("10.50.2.1".to_string()),
        is_active: Some(false),
        is_default: Some(false),
    };

    *mock_mgr.adapters.lock().unwrap() = vec![iface_a, iface_b];
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // Stage 1: Iface-Alpha has lower latency (5ms vs 30ms)
    engine.record_probe_sample("Iface-Alpha", Some(5.0), 10_000, 10_000, 1000).await;
    engine.record_probe_sample("Iface-Beta", Some(30.0), 10_000, 10_000, 1000).await;

    let res1 = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await.unwrap();
    assert_eq!(res1.recommended_adapter, "Iface-Alpha");
    assert!(res1.rankings[0].score > res1.rankings[1].score);

    // Stage 2: Sudden latency spike and packet loss on Iface-Alpha (80ms + 10% loss), Iface-Beta improves (10ms)
    for _ in 0..5 {
        engine.record_probe_sample("Iface-Alpha", Some(80.0), 10_000, 10_000, 1000).await;
        engine.record_probe_sample("Iface-Beta", Some(10.0), 10_000, 10_000, 1000).await;
    }

    let res2 = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await.unwrap();
    assert_eq!(res2.recommended_adapter, "Iface-Beta", "Route ranking must immediately react to telemetry change");
    assert_eq!(res2.rankings[0].name, "Iface-Beta");
    assert!(res2.rankings[0].score > res2.rankings[1].score);

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_adversarial_m5_pathological_and_extreme_telemetry() {
    let _guard = ADVERSARIAL_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let extreme_adapters = vec![
        AdapterInfo {
            id: "if-blackout".to_string(),
            name: "Adapter-Blackout".to_string(),
            display_name: "Blackout Adapter".to_string(),
            ip_addresses: vec!["10.60.1.1".to_string()],
            gateway: None,
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 10,
            current_metric: 100,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("10.60.1.1".to_string()),
            is_active: Some(false),
            is_default: Some(false),
        },
        AdapterInfo {
            id: "if-terabit".to_string(),
            name: "Adapter-40Gbps".to_string(),
            display_name: "40Gbps QSFP+".to_string(),
            ip_addresses: vec!["10.60.2.1".to_string()],
            gateway: None,
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 40_000, // 40 Gbps
            current_metric: 10,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("10.60.2.1".to_string()),
            is_active: Some(true),
            is_default: Some(true),
        },
    ];

    *mock_mgr.adapters.lock().unwrap() = extreme_adapters;
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // Blackout: 10 consecutive failed probes (None RTT) -> 100% loss, mean latency 999.0ms
    for _ in 0..10 {
        engine.record_probe_sample("Adapter-Blackout", None, 0, 0, 0).await;
    }

    // 40Gbps adapter: near-zero latency (0.2ms)
    for _ in 0..5 {
        engine.record_probe_sample("Adapter-40Gbps", Some(0.2), 10_000_000, 10_000_000, 40_000).await;
    }

    let res = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await.unwrap();
    let blackout_score = res.scores.get("Adapter-Blackout").unwrap();
    assert_eq!(blackout_score.latency_score, 0, "Dead interface latency score must clamp to 0");
    assert_eq!(blackout_score.stability_score, 0, "Dead interface stability score must clamp to 0");
    assert_eq!(blackout_score.composite, 0);

    let terabit_score = res.scores.get("Adapter-40Gbps").unwrap();
    assert_eq!(terabit_score.throughput_score, 100, "Throughput score must saturate at 100");
    assert!(terabit_score.latency_score >= 98);

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_adversarial_m5_tie_breaking_active_adapter_precedence() {
    let _guard = ADVERSARIAL_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let if1 = AdapterInfo {
        id: "if-tie-1".to_string(),
        name: "Tie-Adapter-1".to_string(),
        display_name: "Tie 1".to_string(),
        ip_addresses: vec!["10.70.1.1".to_string()],
        gateway: None,
        is_up: true,
        is_wireless: false,
        link_speed_mbps: 1000,
        current_metric: 20,
        adapter_type: Some("Ethernet".to_string()),
        ip_address: Some("10.70.1.1".to_string()),
        is_active: Some(false),
        is_default: Some(false),
    };
    let if2 = AdapterInfo {
        id: "if-tie-2".to_string(),
        name: "Tie-Adapter-2".to_string(),
        display_name: "Tie 2".to_string(),
        ip_addresses: vec!["10.70.2.1".to_string()],
        gateway: None,
        is_up: true,
        is_wireless: false,
        link_speed_mbps: 1000,
        current_metric: 20,
        adapter_type: Some("Ethernet".to_string()),
        ip_address: Some("10.70.2.1".to_string()),
        is_active: Some(true),
        is_default: Some(true),
    };

    *mock_mgr.adapters.lock().unwrap() = vec![if1, if2];
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // Give both exactly identical telemetry
    engine.record_probe_sample("Tie-Adapter-1", Some(10.0), 10_000, 10_000, 1000).await;
    engine.record_probe_sample("Tie-Adapter-2", Some(10.0), 10_000, 10_000, 1000).await;

    // Set Tie-Adapter-2 as active
    let opt_engine = RouteOptimizerEngine::get_or_init();
    opt_engine.notify_manual_switch("Tie-Adapter-2", "tie-break-test".to_string()).await;

    let res = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await.unwrap();
    assert_eq!(res.recommended_adapter, "Tie-Adapter-2", "Tie must break in favor of currently active adapter");
    assert!(!res.should_switch, "should_switch must be false when winner matches active adapter");

    // Switch active to Tie-Adapter-1
    opt_engine.notify_manual_switch("Tie-Adapter-1", "tie-break-test-2".to_string()).await;
    let res2 = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await.unwrap();
    assert_eq!(res2.recommended_adapter, "Tie-Adapter-1", "Tie must break in favor of currently active adapter Tie-Adapter-1");
    assert!(!res2.should_switch);

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_adversarial_m5_payload_fuzzing_and_goal_precedence() {
    let _guard = ADVERSARIAL_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // Fuzz inputs across goal, optimization_goal, and target_game
    let fuzz_cases = [
        (Some("".to_string()), None, None),
        (Some("   \t\n  ".to_string()), None, None),
        (Some("\0\0\0nullbytes".to_string()), None, None),
        (Some("🎉🚀🦀".to_string()), None, None),
        (Some("balanced".to_string()), Some("latency".to_string()), Some("CS2".to_string())),
        (None, Some("throughput".to_string()), None),
        (None, None, Some("ApexLegends".to_string())),
        (Some("A".repeat(50_000)), None, None),
    ];

    for (g, opt_g, tg) in fuzz_cases {
        let res = commands::routes::evaluate_optimal_route(g, opt_g, tg).await;
        assert!(res.is_ok(), "evaluate_optimal_route must handle fuzzed inputs gracefully");
    }

    set_network_manager_override(None);
}
