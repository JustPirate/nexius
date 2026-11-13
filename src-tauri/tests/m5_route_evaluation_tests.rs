//! Milestone 5 Integration Test Suite: Dynamic Route Evaluation & Scoring
//! Target: `src-tauri/src/commands/routes.rs` -> `evaluate_optimal_route()`
//!
//! Comprehensive verification matrix:
//! 1. Process Cold-Start & Empty Adapters: verifies empty rankings, zero confidence score, and zero mock data.
//! 2. Dynamic Multi-Objective Scoring: verifies latency, throughput, stability, and balanced goals.
//! 3. Active Adapter Tie-Breaking & Explanations: verifies tie-breaking hysteresis and rationale generation.
//! 4. Absence of Synthetic Mock Data: ensures zero mock candidate arrays (Wi-Fi 96, Ethernet 100) are returned.
//! 5. Concurrency & Contention Hammer: 100 concurrent async evaluations under simultaneous probe ingestion.
//! 6. Input Sanitization & Fallbacks: verifies null, unrecognized, and massive goal payloads.

use nexus_net_lib::commands;
use nexus_net_lib::engine::{RouteOptimizerEngine, TelemetryEngine};
use nexus_net_lib::hal::{set_network_manager_override, MockNetworkManager};
use nexus_net_lib::models::AdapterInfo;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

/// Global test lock to synchronize tests that configure the HAL override or TelemetryEngine
static M5_TEST_LOCK: Mutex<()> = Mutex::const_new(());

// ============================================================================
// 1. Cold Start & Zero Adapters Verification
// ============================================================================

#[tokio::test]
async fn test_m5_cold_start_empty_adapters_handling() {
    let _guard = M5_TEST_LOCK.lock().await;

    // Configure MockNetworkManager with zero adapters
    let mock_mgr = Arc::new(MockNetworkManager::new());
    mock_mgr.adapters.lock().unwrap().clear();
    set_network_manager_override(Some(mock_mgr.clone()));
    if let Some(engine) = TelemetryEngine::global() {
        let _ = engine.refresh_adapters().await;
    }

    let res = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await;
    assert!(res.is_ok(), "evaluate_optimal_route must succeed with empty adapters: {:?}", res.err());
    let opt = res.unwrap();

    // Verify clean zero-state
    assert!(opt.rankings.is_empty(), "Rankings must be empty when zero adapters discovered");
    assert_eq!(opt.confidence_score, 0, "Confidence score must be 0 for zero adapters");
    assert!(!opt.should_switch, "should_switch must be false when no adapters exist");
    assert!(opt.scores.is_empty(), "Score map must be empty");
    assert!(opt.rationales.is_empty(), "Rationales map must be empty");

    // Strictly verify no synthetic mock candidates were returned
    let retired_mocks = ["Wi-Fi", "Ethernet", "USB tethering"];
    for mock_name in &retired_mocks {
        assert!(
            !opt.rankings.iter().any(|r| r.name == *mock_name),
            "Retired mock candidate '{}' was returned during zero-adapter evaluation!",
            mock_name
        );
    }

    set_network_manager_override(None);
}

// ============================================================================
// 2. Dynamic Multi-Objective Scoring Across Goals
// ============================================================================

#[tokio::test]
async fn test_m5_dynamic_multiobjective_scoring_across_goals() {
    let _guard = M5_TEST_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let custom_adapters = vec![
        AdapterInfo {
            id: "eth-lowlat".to_string(),
            name: "Adapter-LowLatency".to_string(),
            display_name: "Low Latency Fiber 100M".to_string(),
            ip_addresses: vec!["10.0.1.1".to_string()],
            gateway: Some("10.0.1.254".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 100, // Throughput score = 10
            current_metric: 20,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("10.0.1.1".to_string()),
            is_active: Some(true),
            is_default: Some(false),
        },
        AdapterInfo {
            id: "eth-gigabit".to_string(),
            name: "Adapter-HighThroughput".to_string(),
            display_name: "Gigabit Cable 1000M".to_string(),
            ip_addresses: vec!["10.0.2.1".to_string()],
            gateway: Some("10.0.2.254".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 1000, // Throughput score = 100
            current_metric: 25,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("10.0.2.1".to_string()),
            is_active: Some(true),
            is_default: Some(false),
        },
        AdapterInfo {
            id: "wlan-stable".to_string(),
            name: "Adapter-HighStability".to_string(),
            display_name: "Zero Jitter Wireless 500M".to_string(),
            ip_addresses: vec!["10.0.3.1".to_string()],
            gateway: Some("10.0.3.254".to_string()),
            is_up: true,
            is_wireless: true,
            link_speed_mbps: 500, // Throughput score = 50
            current_metric: 30,
            adapter_type: Some("Wi-Fi".to_string()),
            ip_address: Some("10.0.3.1".to_string()),
            is_active: Some(true),
            is_default: Some(false),
        },
    ];

    *mock_mgr.adapters.lock().unwrap() = custom_adapters;
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // Ingest targeted probe telemetry:
    // Adapter-LowLatency: 2.0ms and 6.0ms -> RTT=4.0ms, Jitter=2.0ms, Loss=0% -> LatScore = 100 - 8 - 6 = 86
    engine.record_probe_sample("Adapter-LowLatency", Some(2.0), 10_000, 10_000, 100).await;
    engine.record_probe_sample("Adapter-LowLatency", Some(6.0), 20_000, 20_000, 100).await;

    // Adapter-HighThroughput: 35.0ms and 45.0ms -> RTT=40.0ms, Jitter=5.0ms, Loss=0% -> LatScore = 100 - 80 - 15 = 5
    engine.record_probe_sample("Adapter-HighThroughput", Some(35.0), 500_000, 500_000, 1000).await;
    engine.record_probe_sample("Adapter-HighThroughput", Some(45.0), 1_000_000, 1_000_000, 1000).await;

    // Adapter-HighStability: 20.0ms and 20.0ms -> RTT=20.0ms, Jitter=0.0ms, Loss=0% -> StabScore = 100 - 0 = 100
    engine.record_probe_sample("Adapter-HighStability", Some(20.0), 50_000, 50_000, 500).await;
    engine.record_probe_sample("Adapter-HighStability", Some(20.0), 100_000, 100_000, 500).await;

    // 1. Goal: Latency -> Adapter-LowLatency must win
    let opt_lat = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await.unwrap();
    assert_eq!(opt_lat.recommended_adapter, "Adapter-LowLatency");
    assert_eq!(opt_lat.confidence_score, 86);
    assert_eq!(opt_lat.rankings.len(), 3);

    // 2. Goal: Throughput -> Adapter-HighThroughput must win
    let opt_tp = commands::routes::evaluate_optimal_route(Some("throughput".to_string()), None, None).await.unwrap();
    assert_eq!(opt_tp.recommended_adapter, "Adapter-HighThroughput");
    assert_eq!(opt_tp.confidence_score, 100);

    // 3. Goal: Stability -> Adapter-HighStability must win
    let opt_stab = commands::routes::evaluate_optimal_route(Some("stability".to_string()), None, None).await.unwrap();
    assert_eq!(opt_stab.recommended_adapter, "Adapter-HighStability");
    assert_eq!(opt_stab.confidence_score, 100);

    // 4. Goal: Balanced -> Verified dynamic composite calculation
    let opt_bal = commands::routes::evaluate_optimal_route(Some("balanced".to_string()), None, None).await.unwrap();
    assert_eq!(opt_bal.recommended_adapter, "Adapter-LowLatency");
    assert_eq!(opt_bal.confidence_score, 73);

    set_network_manager_override(None);
}

// ============================================================================
// 3. Active Adapter Preference on Tie & Rationale Verification
// ============================================================================

#[tokio::test]
async fn test_m5_winner_selection_tie_breaking_and_explanations() {
    let _guard = M5_TEST_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let tied_adapters = vec![
        AdapterInfo {
            id: "if-alpha".to_string(),
            name: "Interface-Alpha".to_string(),
            display_name: "Alpha Adapter".to_string(),
            ip_addresses: vec!["192.168.10.1".to_string()],
            gateway: Some("192.168.10.254".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 1000,
            current_metric: 10,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("192.168.10.1".to_string()),
            is_active: Some(false),
            is_default: Some(false),
        },
        AdapterInfo {
            id: "if-beta".to_string(),
            name: "Interface-Beta".to_string(),
            display_name: "Beta Adapter".to_string(),
            ip_addresses: vec!["192.168.20.1".to_string()],
            gateway: Some("192.168.20.254".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 1000,
            current_metric: 20,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("192.168.20.1".to_string()),
            is_active: Some(true),
            is_default: Some(true),
        },
    ];

    *mock_mgr.adapters.lock().unwrap() = tied_adapters;
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // Record identical probe samples to trigger tie
    engine.record_probe_sample("Interface-Alpha", Some(15.0), 10_000, 10_000, 1000).await;
    engine.record_probe_sample("Interface-Beta", Some(15.0), 10_000, 10_000, 1000).await;

    // Designate Interface-Beta as currently active in RouteOptimizerEngine
    let opt_engine = RouteOptimizerEngine::get_or_init();
    opt_engine.notify_manual_switch("Interface-Beta", "Test tie break".to_string()).await;

    let res = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await.unwrap();
    // Tie-breaker must favor currently active Interface-Beta
    assert_eq!(res.recommended_adapter, "Interface-Beta", "Tie-breaker must favor currently active adapter");
    assert_eq!(res.should_switch, false, "should_switch must be false when winner matches active adapter");
    assert!(res.explanation.contains("Interface-Beta"), "Explanation must reference winner name");

    // Now switch active adapter to Interface-Alpha
    opt_engine.notify_manual_switch("Interface-Alpha", "Switch to Alpha".to_string()).await;
    let res2 = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await.unwrap();
    assert_eq!(res2.recommended_adapter, "Interface-Alpha", "Tie-breaker must favor currently active adapter Interface-Alpha");
    assert_eq!(res2.should_switch, false);

    set_network_manager_override(None);
}

// ============================================================================
// 4. Strict Absence of Synthetic Mock Candidate Arrays
// ============================================================================

#[tokio::test]
async fn test_m5_absence_of_synthetic_mock_candidates() {
    let _guard = M5_TEST_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    // Create uniquely named custom adapter
    let isolated_adapters = vec![
        AdapterInfo {
            id: "custom-vpn".to_string(),
            name: "WireGuard-Tunnel".to_string(),
            display_name: "WireGuard Interface".to_string(),
            ip_addresses: vec!["10.8.0.2".to_string()],
            gateway: None,
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 300,
            current_metric: 5,
            adapter_type: Some("VPN".to_string()),
            ip_address: Some("10.8.0.2".to_string()),
            is_active: Some(true),
            is_default: Some(true),
        }
    ];

    *mock_mgr.adapters.lock().unwrap() = isolated_adapters;
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    let res = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None).await.unwrap();
    assert_eq!(res.rankings.len(), 1);
    assert_eq!(res.recommended_adapter, "WireGuard-Tunnel");

    // Strictly assert that synthetic candidate array entries are absent
    let forbidden_names = ["Wi-Fi", "Ethernet", "USB tethering"];
    for name in &forbidden_names {
        assert!(
            !res.rankings.iter().any(|r| r.name == *name),
            "Found retired synthetic mock candidate '{}' in evaluation response!",
            name
        );
        assert!(!res.scores.contains_key(*name));
        assert!(!res.rationales.contains_key(*name));
    }

    set_network_manager_override(None);
}

// ============================================================================
// 5. Concurrency Hammer: Parallel Evaluations Under Active Probing
// ============================================================================

#[tokio::test]
async fn test_m5_concurrent_route_evaluations() {
    let _guard = M5_TEST_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    let mut set = JoinSet::new();

    // Spawn 50 probe recording tasks
    for i in 0..50 {
        let eng = engine.clone();
        set.spawn(async move {
            let lat = 10.0 + (i as f64 * 0.2);
            eng.record_probe_sample("Ethernet", Some(lat), 10_000, 10_000, 1000).await;
            eng.record_probe_sample("Wi-Fi", Some(lat * 1.5), 5_000, 5_000, 512).await;
        });
    }

    // Spawn 100 concurrent route evaluation tasks with oscillating goals
    for i in 0..100 {
        let goal = match i % 4 {
            0 => "latency",
            1 => "throughput",
            2 => "stability",
            _ => "balanced",
        };
        set.spawn(async move {
            let res = commands::routes::evaluate_optimal_route(Some(goal.to_string()), None, None).await;
            assert!(res.is_ok(), "Concurrent evaluate_optimal_route failed: {:?}", res.err());
            let opt = res.unwrap();
            assert!(!opt.recommended_adapter.is_empty());
            // Verify rankings order is monotonically descending
            for window in opt.rankings.windows(2) {
                assert!(window[0].score >= window[1].score, "Rankings must be sorted descending");
            }
        });
    }

    while let Some(res) = set.join_next().await {
        res.expect("Concurrent evaluation task panicked");
    }

    set_network_manager_override(None);
}

// ============================================================================
// 6. Input Robustness & Unrecognized Goal Fallbacks
// ============================================================================

#[tokio::test]
async fn test_m5_goal_string_robustness_and_fallbacks() {
    let _guard = M5_TEST_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    set_network_manager_override(Some(mock_mgr.clone()));
    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // 1. None for all parameters -> defaults safely to latency
    let r1 = commands::routes::evaluate_optimal_route(None, None, None).await.unwrap();
    assert!(!r1.recommended_adapter.is_empty());

    // 2. Conflicting goal vs optimization_goal -> goal takes precedence
    let r2 = commands::routes::evaluate_optimal_route(
        Some("throughput".to_string()),
        Some("latency".to_string()),
        None,
    ).await.unwrap();
    assert_eq!(r2.recommended_adapter, "Ethernet");

    // 3. Unrecognized goal string -> defaults safely without error
    let r3 = commands::routes::evaluate_optimal_route(
        Some("quantum-warp-speed".to_string()),
        None,
        None,
    ).await.unwrap();
    assert!(!r3.recommended_adapter.is_empty());

    // 4. Massive string payload (100KB) -> safe handling without crash
    let massive_goal = "X".repeat(100_000);
    let r4 = commands::routes::evaluate_optimal_route(Some(massive_goal), None, None).await.unwrap();
    assert!(!r4.recommended_adapter.is_empty());

    set_network_manager_override(None);
}
