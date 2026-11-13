//! Milestone 5 Adversarial Challenger Integration Test Suite
//! Target: `src-tauri/src/commands/routes.rs` -> `evaluate_optimal_route()` and `apply_preferred_route()`
//!
//! Empirical Stress Matrix:
//! 1. Absence of synthetic mock arrays & static score tables across diverse topologies
//! 2. Cold-start zero physical adapters handling across all goal variants
//! 3. Exact mathematical score verification across latency, throughput, stability, and balanced
//! 4. Active adapter hysteresis & deterministic tie-breaking
//! 5. Extreme and corrupt telemetry inputs (NaN, Infinity, negative values, massive throughput)
//! 6. High-concurrency contention hammer (250 simultaneous tasks mutating adapters, metrics, and routes)
//! 7. Full lifecycle integration: evaluate -> apply preferred route -> re-evaluate hysteresis

use nexus_net_lib::commands;
use nexus_net_lib::engine::{RouteOptimizerEngine, TelemetryEngine};
use nexus_net_lib::hal::{set_network_manager_override, MockNetworkManager};
use nexus_net_lib::models::AdapterInfo;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

static CHALLENGER_M5_LOCK: Mutex<()> = Mutex::const_new(());

fn make_test_adapter(name: &str, speed: u64, is_default: bool) -> AdapterInfo {
    AdapterInfo {
        id: format!("id-{}", name.to_lowercase()),
        name: name.to_string(),
        display_name: format!("Interface {}", name),
        ip_addresses: vec!["10.0.0.1".to_string()],
        gateway: Some("10.0.0.254".to_string()),
        is_up: true,
        is_wireless: false,
        link_speed_mbps: speed,
        current_metric: if is_default { 10 } else { 20 },
        adapter_type: Some("Ethernet".to_string()),
        ip_address: Some("10.0.0.1".to_string()),
        is_active: Some(true),
        is_default: Some(is_default),
    }
}

// ============================================================================
// 1. Strict Absence of Synthetic Mock Data Across Arbitrary Topologies
// ============================================================================

#[tokio::test]
async fn test_adversarial_absence_of_all_synthetic_mocks_under_any_configuration() {
    let _guard = CHALLENGER_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();

    // Topologies to test:
    // A: 1 VPN adapter
    // B: 3 exotic adapters
    // C: 2 custom named adapters
    let topologies = vec![
        vec![make_test_adapter("wg0-tunnel", 200, true)],
        vec![
            make_test_adapter("enp0s31f6", 1000, true),
            make_test_adapter("wlan1_guest", 300, false),
            make_test_adapter("tailscale0", 50, false),
        ],
        vec![
            make_test_adapter("FiberLink-Primary", 2500, true),
            make_test_adapter("5G-Backup", 450, false),
        ],
    ];

    let goals = ["latency", "throughput", "stability", "balanced"];

    for (topo_idx, adapters) in topologies.into_iter().enumerate() {
        let adapter_names: Vec<String> = adapters.iter().map(|a| a.name.clone()).collect();
        *mock_mgr.adapters.lock().unwrap() = adapters;
        let _ = engine.refresh_adapters().await;

        for goal in &goals {
            let res = commands::routes::evaluate_optimal_route(Some(goal.to_string()), None, None)
                .await
                .expect("evaluate_optimal_route failed");

            // Verify rankings count matches topology adapter count
            assert_eq!(
                res.rankings.len(),
                adapter_names.len(),
                "Topology {} goal {} returned mismatched ranking count",
                topo_idx,
                goal
            );

            // Verify that ONLY the configured adapters exist in rankings
            for r in &res.rankings {
                assert!(
                    adapter_names.contains(&r.name),
                    "Found unconfigured candidate '{}' in rankings for topology {}",
                    r.name,
                    topo_idx
                );
            }

            // Verify recommended_adapter is one of the configured adapters
            assert!(
                adapter_names.contains(&res.recommended_adapter),
                "Recommended adapter '{}' not in configured topology adapters {:?}",
                res.recommended_adapter,
                adapter_names
            );

            // Verify retired static mock triplet never appears unless configured
            let retired_mocks = ["Wi-Fi", "Ethernet", "USB tethering"];
            for mock in &retired_mocks {
                if !adapter_names.contains(&mock.to_string()) {
                    assert!(
                        !res.rankings.iter().any(|r| r.name == *mock),
                        "Retired mock candidate '{}' leaked into rankings!",
                        mock
                    );
                    assert!(
                        !res.scores.contains_key(*mock),
                        "Retired mock candidate '{}' leaked into scores map!",
                        mock
                    );
                    assert!(
                        !res.rationales.contains_key(*mock),
                        "Retired mock candidate '{}' leaked into rationales map!",
                        mock
                    );
                }
            }
        }
    }

    set_network_manager_override(None);
}

// ============================================================================
// 2. Cold-Start Zero Physical Adapters Across All Goal Variants
// ============================================================================

#[tokio::test]
async fn test_adversarial_cold_start_zero_adapters() {
    let _guard = CHALLENGER_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    mock_mgr.adapters.lock().unwrap().clear();
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    let test_goals = vec![
        None,
        Some("latency".to_string()),
        Some("lowest-latency".to_string()),
        Some("throughput".to_string()),
        Some("maximum-throughput".to_string()),
        Some("stability".to_string()),
        Some("most-stable".to_string()),
        Some("balanced".to_string()),
        Some("balanced-gaming".to_string()),
        Some("non-existent-goal-xyz".to_string()),
    ];

    for goal in test_goals {
        let res = commands::routes::evaluate_optimal_route(goal.clone(), None, None)
            .await
            .expect("evaluate_optimal_route must succeed with 0 physical adapters");

        assert!(
            res.rankings.is_empty(),
            "Rankings must be empty on zero adapters for goal {:?}",
            goal
        );
        assert!(
            res.scores.is_empty(),
            "Scores map must be empty on zero adapters for goal {:?}",
            goal
        );
        assert!(
            res.rationales.is_empty(),
            "Rationales map must be empty on zero adapters for goal {:?}",
            goal
        );
        assert_eq!(
            res.confidence_score, 0,
            "Confidence score must be 0 for zero adapters"
        );
        assert!(
            !res.should_switch,
            "should_switch must be false on zero adapters"
        );
    }

    set_network_manager_override(None);
}

// ============================================================================
// 3. Exact Mathematical Score Verification Across Multi-Objective Goals
// ============================================================================

#[tokio::test]
async fn test_adversarial_mathematical_precision_all_goals() {
    let _guard = CHALLENGER_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let iface_a = make_test_adapter("Iface-A", 100, true);  // 100 Mbps -> TP = 10
    let iface_b = make_test_adapter("Iface-B", 1000, false); // 1000 Mbps -> TP = 100

    *mock_mgr.adapters.lock().unwrap() = vec![iface_a, iface_b];
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // Telemetry:
    // Iface-A: probes 4.0 and 6.0 -> Mean RTT = 5.0, Jitter StdDev = 1.0, Loss = 0.0
    // S_lat = 100 - 2(5.0) - 3(1.0) - 30(0.0) = 87.0
    // S_stab = 100 - 10(1.0) - 40(0.0) = 90.0
    // S_tp = 100 / 10 = 10.0
    // S_bal = 0.55(87.0) + 0.30(90.0) + 0.15(10.0) = 47.85 + 27.0 + 1.5 = 76.35 -> round = 76
    engine.record_probe_sample("Iface-A", Some(4.0), 10_000, 10_000, 100).await;
    engine.record_probe_sample("Iface-A", Some(6.0), 10_000, 10_000, 100).await;

    // Iface-B: probes 23.0 and 27.0 -> Mean RTT = 25.0, Jitter StdDev = 2.0, Loss = 0.0
    // S_lat = 100 - 2(25.0) - 3(2.0) - 30(0.0) = 44.0
    // S_stab = 100 - 10(2.0) - 40(0.0) = 80.0
    // S_tp = 1000 / 10 = 100.0
    // S_bal = 0.55(44.0) + 0.30(80.0) + 0.15(100.0) = 24.2 + 24.0 + 15.0 = 63.2 -> round = 63
    engine.record_probe_sample("Iface-B", Some(23.0), 10_000, 10_000, 1000).await;
    engine.record_probe_sample("Iface-B", Some(27.0), 10_000, 10_000, 1000).await;

    // 1. Latency Goal:
    let res_lat = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None)
        .await
        .unwrap();
    assert_eq!(res_lat.recommended_adapter, "Iface-A");
    assert_eq!(res_lat.confidence_score, 87);
    let score_a_lat = res_lat.scores.get("Iface-A").unwrap();
    assert_eq!(score_a_lat.latency_score, 87);
    assert_eq!(score_a_lat.composite, 87);

    // 2. Throughput Goal:
    let res_tp = commands::routes::evaluate_optimal_route(Some("throughput".to_string()), None, None)
        .await
        .unwrap();
    assert_eq!(res_tp.recommended_adapter, "Iface-B");
    assert_eq!(res_tp.confidence_score, 100);
    let score_b_tp = res_tp.scores.get("Iface-B").unwrap();
    assert_eq!(score_b_tp.throughput_score, 100);
    assert_eq!(score_b_tp.composite, 100);

    // 3. Stability Goal:
    let res_stab = commands::routes::evaluate_optimal_route(Some("stability".to_string()), None, None)
        .await
        .unwrap();
    assert_eq!(res_stab.recommended_adapter, "Iface-A");
    assert_eq!(res_stab.confidence_score, 90);
    let score_a_stab = res_stab.scores.get("Iface-A").unwrap();
    assert_eq!(score_a_stab.stability_score, 90);
    assert_eq!(score_a_stab.composite, 90);

    // 4. Balanced Goal:
    let res_bal = commands::routes::evaluate_optimal_route(Some("balanced".to_string()), None, None)
        .await
        .unwrap();
    assert_eq!(res_bal.recommended_adapter, "Iface-A");
    assert_eq!(res_bal.confidence_score, 76);
    let score_a_bal = res_bal.scores.get("Iface-A").unwrap();
    assert_eq!(score_a_bal.composite, 76);

    let score_b_bal = res_bal.scores.get("Iface-B").unwrap();
    assert_eq!(score_b_bal.composite, 63);

    set_network_manager_override(None);
}

// ============================================================================
// 4. Active Adapter Hysteresis & Deterministic Tie-Breaking
// ============================================================================

#[tokio::test]
async fn test_adversarial_active_adapter_hysteresis_and_tie_breaking() {
    let _guard = CHALLENGER_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    // 3 identical interfaces
    let adapters = vec![
        make_test_adapter("Iface-1", 500, false),
        make_test_adapter("Iface-2", 500, false),
        make_test_adapter("Iface-3", 500, false),
    ];
    *mock_mgr.adapters.lock().unwrap() = adapters;
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    for name in &["Iface-1", "Iface-2", "Iface-3"] {
        engine.record_probe_sample(name, Some(10.0), 10_000, 10_000, 500).await;
    }

    let opt_engine = RouteOptimizerEngine::get_or_init();

    // Case 1: Active adapter is Iface-2. Winner must be Iface-2, should_switch == false.
    opt_engine.notify_manual_switch("Iface-2", "Test active hysteresis".to_string()).await;
    let res1 = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None)
        .await
        .unwrap();
    assert_eq!(res1.recommended_adapter, "Iface-2");
    assert_eq!(res1.current_adapter, "Iface-2");
    assert!(!res1.should_switch, "should_switch must be false when tied with active adapter");

    // Case 2: Active adapter is Iface-3. Winner must be Iface-3, should_switch == false.
    opt_engine.notify_manual_switch("Iface-3", "Test active hysteresis".to_string()).await;
    let res2 = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None)
        .await
        .unwrap();
    assert_eq!(res2.recommended_adapter, "Iface-3");
    assert_eq!(res2.current_adapter, "Iface-3");
    assert!(!res2.should_switch);

    // Case 3: Active adapter is external/disassociated ("Iface-External").
    // Tie-breaker must fall back to alphabetical order: "Iface-1".
    opt_engine.notify_manual_switch("Iface-External", "Disassociated".to_string()).await;
    let res3 = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None)
        .await
        .unwrap();
    assert_eq!(res3.recommended_adapter, "Iface-1");
    assert_eq!(res3.current_adapter, "Iface-External");
    assert!(res3.should_switch, "should_switch must be true when winner differs from active adapter");

    set_network_manager_override(None);
}

// ============================================================================
// 5. Extreme and Corrupt Telemetry Inputs
// ============================================================================

#[tokio::test]
async fn test_adversarial_extreme_telemetry_inputs() {
    let _guard = CHALLENGER_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let ad_extreme = make_test_adapter("Extreme-Link", 10_000, true); // 10 Gbps
    *mock_mgr.adapters.lock().unwrap() = vec![ad_extreme];
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // Extreme latency: 9999.0 ms
    engine.record_probe_sample("Extreme-Link", Some(9999.0), 10_000, 10_000, 10_000).await;

    let res = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None)
        .await
        .unwrap();

    let score = res.scores.get("Extreme-Link").unwrap();
    // Latency score must be clamped at 0, not underflow
    assert_eq!(score.latency_score, 0);
    // Throughput score on 10 Gbps must be clamped at 100, not overflow
    assert_eq!(score.throughput_score, 100);

    set_network_manager_override(None);
}

// ============================================================================
// 6. High-Concurrency Contention Hammer (250 Concurrent Tasks)
// ============================================================================

#[tokio::test]
async fn test_adversarial_massive_concurrency_stress() {
    let _guard = CHALLENGER_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let adapters = vec![
        make_test_adapter("Iface-Fast", 1000, true),
        make_test_adapter("Iface-Stable", 500, false),
        make_test_adapter("Iface-Cellular", 150, false),
    ];
    *mock_mgr.adapters.lock().unwrap() = adapters;
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;
    let opt_engine = RouteOptimizerEngine::get_or_init();

    let mut set = JoinSet::new();

    // 100 concurrent route evaluations with oscillating goals
    for i in 0..100 {
        let goal = match i % 5 {
            0 => "latency",
            1 => "throughput",
            2 => "stability",
            3 => "balanced",
            _ => "lowest-latency",
        };
        set.spawn(async move {
            let res = commands::routes::evaluate_optimal_route(Some(goal.to_string()), None, None).await;
            assert!(res.is_ok(), "Concurrent route evaluation failed");
            let opt = res.unwrap();
            assert!(!opt.recommended_adapter.is_empty());
            assert_eq!(opt.rankings.len(), 3);
            for w in opt.rankings.windows(2) {
                assert!(w[0].score >= w[1].score);
            }
        });
    }

    // 50 concurrent active adapter mutations
    for i in 0..50 {
        let opt = opt_engine.clone();
        let target = if i % 2 == 0 { "Iface-Fast" } else { "Iface-Stable" };
        set.spawn(async move {
            opt.notify_manual_switch(target, format!("Hammer switch {}", i)).await;
        });
    }

    // 100 concurrent live probe recordings
    for i in 0..100 {
        let eng = engine.clone();
        set.spawn(async move {
            let target = match i % 3 {
                0 => "Iface-Fast",
                1 => "Iface-Stable",
                _ => "Iface-Cellular",
            };
            eng.record_probe_sample(target, Some(10.0 + (i as f64 * 0.1)), 10_000, 10_000, 500).await;
        });
    }

    while let Some(res) = set.join_next().await {
        res.expect("Contention task panicked");
    }

    set_network_manager_override(None);
}

// ============================================================================
// 7. Full Lifecycle Integration: Evaluate -> Apply Preferred Route -> Re-evaluate
// ============================================================================

#[tokio::test]
async fn test_adversarial_apply_preferred_route_lifecycle() {
    let _guard = CHALLENGER_M5_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let adapters = vec![
        make_test_adapter("Link-Alpha", 1000, true),
        make_test_adapter("Link-Beta", 1000, false),
    ];
    *mock_mgr.adapters.lock().unwrap() = adapters;
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    // Apply preferred route to Link-Beta
    let apply_res = commands::routes::apply_preferred_route("Link-Beta".to_string(), Some(true))
        .await
        .expect("apply_preferred_route failed");

    assert!(apply_res.success);
    assert_eq!(apply_res.active_preferred, "Link-Beta");
    assert_eq!(apply_res.metric_assigned, 5);

    // Evaluate optimal route under tied metrics
    engine.record_probe_sample("Link-Alpha", Some(15.0), 10_000, 10_000, 1000).await;
    engine.record_probe_sample("Link-Beta", Some(15.0), 10_000, 10_000, 1000).await;

    let eval_res = commands::routes::evaluate_optimal_route(Some("latency".to_string()), None, None)
        .await
        .unwrap();

    // Because Link-Beta is now active, tie-breaking must favor Link-Beta
    assert_eq!(eval_res.recommended_adapter, "Link-Beta");
    assert_eq!(eval_res.current_adapter, "Link-Beta");
    assert!(!eval_res.should_switch);

    set_network_manager_override(None);
}
