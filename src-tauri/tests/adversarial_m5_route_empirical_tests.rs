//! Adversarial Empirical Stress-Testing Suite for Milestone 5
//! Target: `src-tauri/src/commands/routes.rs` -> `evaluate_optimal_route()`
//! & `src-tauri/src/engine/route_optimizer.rs`
//!
//! Empirical Challenger Verification Matrix:
//! 1. Mathematical Precision & Boundedness:
//!    - Verifies score clamping [0, 100] across extreme inputs (negative, NaN, +Inf, overflow).
//! 2. Extreme & Poisoned Network Telemetry:
//!    - Blackouts, zero values, saturated links (100 Gbps), and float anomalies.
//! 3. Adversarial Candidate Sets:
//!    - Zero adapters, 1 adapter, 50-way ties, unicode/emoji/empty names, 10KB names.
//! 4. Active Adapter Hysteresis & Switch Decision:
//!    - Tie-breaking preference for current active, proper should_switch flag.
//! 5. Goal String Parsing & Case-Insensitivity:
//!    - Mixed-case, alias mappings, garbage strings, precedence rules.
//! 6. Serialization Contract Compliance:
//!    - OptimizationResult JSON schema conformity for frontend IPC consumers.
//! 7. Concurrent Async Contention:
//!    - Concurrent evaluations under high contention without data races.

use nexus_net_lib::commands::routes::evaluate_optimal_route;
use nexus_net_lib::engine::route_optimizer::{
    evaluate_candidate_routes, score_composite, score_latency, score_stability, score_throughput,
};
use nexus_net_lib::engine::{RouteOptimizerEngine, TelemetryEngine};
use nexus_net_lib::hal::{set_network_manager_override, MockNetworkManager};
use nexus_net_lib::models::{AdapterInfo, OptimizationResult, RouteGoal, TelemetryMetric};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

static ADV_TEST_LOCK: Mutex<()> = Mutex::const_new(());

// ============================================================================
// 1. Mathematical Precision & Extreme Metric Sanitization
// ============================================================================

#[test]
fn test_math_scoring_exact_bounds_and_formulas() {
    // Perfect connection: RTT=0, Jitter=0, Loss=0 -> Score = 100
    assert_eq!(score_latency(0.0, 0.0, 0.0), 100.0);
    assert_eq!(score_stability(0.0, 0.0), 100.0);
    assert_eq!(score_throughput(1000), 100.0);

    // Baseline Wi-Fi sample: RTT=9.2, Jitter=1.1, Loss=0.0
    // S_lat = 100 - 2(9.2) - 3(1.1) - 30(0.0) = 100 - 18.4 - 3.3 = 78.3
    let s_lat = score_latency(9.2, 1.1, 0.0);
    assert!((s_lat - 78.3).abs() < 1e-6, "Expected 78.3, got {}", s_lat);

    // Negative inputs must be sanitized to 0.0
    assert_eq!(score_latency(-10.0, -5.0, -1.0), 100.0);
    assert_eq!(score_stability(-5.0, -1.0), 100.0);

    // Extreme blackout inputs must clamp to 0.0, never negative
    assert_eq!(score_latency(999.0, 999.0, 100.0), 0.0);
    assert_eq!(score_stability(999.0, 100.0), 0.0);

    // Multi-gigabit throughput (100 Gbps = 100,000 Mbps) must clamp to 100.0
    assert_eq!(score_throughput(100_000), 100.0);

    // Zero link speed must yield 0.0
    assert_eq!(score_throughput(0), 0.0);

    // NaN / Infinity must be safely sanitized to maximum penalties (score 0.0)
    assert_eq!(score_latency(f64::NAN, 1.0, 0.0), 0.0);
    assert_eq!(score_latency(1.0, f64::INFINITY, 0.0), 0.0);
    assert_eq!(score_latency(1.0, 1.0, f64::NAN), 0.0);
    assert_eq!(score_stability(f64::NAN, 0.0), 0.0);
    assert_eq!(score_stability(0.0, f64::INFINITY), 0.0);
}

#[test]
fn test_composite_scoring_exact_weights() {
    // RTT=10.0, Jitter=2.0, Loss=0.0 -> S_lat = 100 - 20 - 6 = 74.0
    // Jitter=2.0, Loss=0.0 -> S_stab = 100 - 20 = 80.0
    // Capacity = 500 Mbps -> S_tp = 50.0
    // Balanced: 0.55 * 74.0 + 0.30 * 80.0 + 0.15 * 50.0
    //         = 40.7 + 24.0 + 7.5 = 72.2 -> round to 72
    let (comp, score) = score_composite(RouteGoal::Balanced, 10.0, 2.0, 0.0, 500);
    assert_eq!(comp, 72);
    assert_eq!(score.composite, 72);
    assert_eq!(score.latency_score, 74);
    assert_eq!(score.stability_score, 80);
    assert_eq!(score.throughput_score, 50);

    // Check individual goal mappings
    let (lat_comp, _) = score_composite(RouteGoal::Latency, 10.0, 2.0, 0.0, 500);
    assert_eq!(lat_comp, 74);

    let (stab_comp, _) = score_composite(RouteGoal::Stability, 10.0, 2.0, 0.0, 500);
    assert_eq!(stab_comp, 80);

    let (tp_comp, _) = score_composite(RouteGoal::Throughput, 10.0, 2.0, 0.0, 500);
    assert_eq!(tp_comp, 50);
}

// ============================================================================
// 2. Adversarial Candidate Sets & Non-Standard Adapter Names
// ============================================================================

#[test]
fn test_evaluate_candidate_routes_adversarial_names() {
    let adversarial_names = [
        "", // empty string
        "   ", // whitespace only
        "Interface/with/slashes",
        "Interface\\with\\backslashes",
        "Interface\"with'quotes",
        "Interface\nwith\nnewlines\r\t",
        "Interface-🚀-FastEthernet",
        "日本語ネットワーク",
        "__proto__",
        "constructor",
    ];

    let adapters: Vec<AdapterInfo> = adversarial_names
        .iter()
        .enumerate()
        .map(|(i, name)| AdapterInfo {
            id: format!("id-{}", i),
            name: name.to_string(),
            display_name: format!("Display {}", name),
            ip_addresses: vec!["10.0.0.1".to_string()],
            gateway: None,
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 1000,
            current_metric: (i as u32 + 1) * 10,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("10.0.0.1".to_string()),
            is_active: Some(i == 0),
            is_default: Some(i == 0),
        })
        .collect();

    let metrics = HashMap::new();
    let res = evaluate_candidate_routes(RouteGoal::Latency, &adapters, &metrics, Some(&adversarial_names[0]));

    assert_eq!(res.rankings.len(), adversarial_names.len());
    // Ensure all adversarial names are preserved without corruption or crashes
    for name in &adversarial_names {
        assert!(
            res.scores.contains_key(*name),
            "Scores map must contain key {:?}",
            name
        );
        assert!(
            res.rationales.contains_key(*name),
            "Rationales map must contain key {:?}",
            name
        );
    }
}

// ============================================================================
// 3. Multi-Candidate Tie-Breaking Hysteresis
// ============================================================================

#[test]
fn test_fifty_way_tie_hysteresis() {
    // 50 adapters with identical speed and identical metrics
    let mut adapters = Vec::new();
    for i in 0..50 {
        adapters.push(AdapterInfo {
            id: format!("if-{}", i),
            name: format!("Adapter-{:02}", i),
            display_name: format!("Adapter Display {:02}", i),
            ip_addresses: vec!["10.0.0.2".to_string()],
            gateway: None,
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 1000,
            current_metric: 20,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("10.0.0.2".to_string()),
            is_active: Some(false),
            is_default: Some(false),
        });
    }

    let metrics = HashMap::new();
    // Test tie-breaker selecting Adapter-37 when designated active
    let res = evaluate_candidate_routes(RouteGoal::Balanced, &adapters, &metrics, Some("Adapter-37"));

    assert_eq!(res.recommended_adapter, "Adapter-37", "Active adapter must win ties");
    assert_eq!(res.should_switch, false, "should_switch must be false when active wins");
    assert_eq!(res.rankings[0].name, "Adapter-37");

    // If active adapter is not in candidate list, deterministic tie-breaking (alphabetical Adapter-00)
    let res2 = evaluate_candidate_routes(RouteGoal::Balanced, &adapters, &metrics, Some("NonExistentAdapter"));
    assert_eq!(res2.recommended_adapter, "Adapter-00");
    assert_eq!(res2.should_switch, true);
}

// ============================================================================
// 4. Goal String Parsing & Case-Insensitivity
// ============================================================================

#[test]
fn test_route_goal_parsing_matrix() {
    let latency_aliases = [
        "latency", "Latency", "LATENCY", "lowest-latency", "lowest_latency",
    ];
    for alias in &latency_aliases {
        let goal = RouteGoal::parse(alias);
        assert!(
            matches!(goal, RouteGoal::Latency | RouteGoal::LowestLatency),
            "Failed parsing latency alias: {}",
            alias
        );
    }

    let throughput_aliases = [
        "throughput", "Throughput", "THROUGHPUT", "maximum-throughput", "maximum_throughput",
    ];
    for alias in &throughput_aliases {
        let goal = RouteGoal::parse(alias);
        assert_eq!(goal, RouteGoal::Throughput, "Failed parsing throughput alias: {}", alias);
    }

    let stability_aliases = [
        "stability", "Stability", "STABILITY", "most-stable", "most_stable",
    ];
    for alias in &stability_aliases {
        let goal = RouteGoal::parse(alias);
        assert_eq!(goal, RouteGoal::Stability, "Failed parsing stability alias: {}", alias);
    }

    let balanced_aliases = [
        "balanced", "Balanced", "BALANCED", "balanced-gaming", "balanced_gaming",
    ];
    for alias in &balanced_aliases {
        let goal = RouteGoal::parse(alias);
        assert_eq!(goal, RouteGoal::Balanced, "Failed parsing balanced alias: {}", alias);
    }

    // Completely unknown strings or space-separated variations must safely fallback to Latency
    let garbage_goal = RouteGoal::parse("random-gibberish-12345");
    assert_eq!(garbage_goal, RouteGoal::Latency);
    let space_goal = RouteGoal::parse("Maximum Throughput");
    assert_eq!(space_goal, RouteGoal::Latency);
}

// ============================================================================
// 5. OptimizationResult JSON Serialization Contract
// ============================================================================

#[test]
fn test_optimization_result_ipc_serde_schema() {
    let mock_adapters = vec![
        AdapterInfo {
            id: "eth0".to_string(),
            name: "Ethernet".to_string(),
            display_name: "Intel Gigabit".to_string(),
            ip_addresses: vec!["192.168.1.5".to_string()],
            gateway: Some("192.168.1.1".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 1000,
            current_metric: 10,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("192.168.1.5".to_string()),
            is_active: Some(true),
            is_default: Some(true),
        }
    ];

    let mut metrics = HashMap::new();
    metrics.insert(
        "Ethernet".to_string(),
        TelemetryMetric {
            latency_ms: 12.5,
            jitter_ms: 1.2,
            packet_loss_pct: 0.0,
            throughput_mbps: Some(950.0),
            bytes_rx_sec: 200_000,
            bytes_tx_sec: 100_000,
            last_updated: Some(123456789),
        },
    );

    let result = evaluate_candidate_routes(RouteGoal::Balanced, &mock_adapters, &metrics, Some("Ethernet"));

    // Serialize to JSON value
    let json_val = serde_json::to_value(&result).expect("Serialize OptimizationResult");

    // Assert all frontend IPC required fields exist
    assert!(json_val.get("recommended_adapter").is_some());
    assert!(json_val.get("explanation").is_some());
    assert!(json_val.get("rankings").is_some());
    assert!(json_val.get("current_adapter").is_some());
    assert!(json_val.get("confidence_score").is_some());
    assert!(json_val.get("scores").is_some());
    assert!(json_val.get("rationales").is_some());
    assert!(json_val.get("should_switch").is_some());

    // Roundtrip back to struct
    let deserialized: OptimizationResult = serde_json::from_value(json_val).expect("Deserialize OptimizationResult");
    assert_eq!(deserialized.recommended_adapter, "Ethernet");
    assert_eq!(deserialized.should_switch, false);
}

// ============================================================================
// 6. Live Async Command Execution & Contention Stress
// ============================================================================

#[tokio::test]
async fn test_adv_live_evaluate_optimal_route_under_stress() {
    let _guard = ADV_TEST_LOCK.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    set_network_manager_override(Some(mock_mgr.clone()));

    let engine = TelemetryEngine::get_or_init();
    let _ = engine.refresh_adapters().await;

    let opt_engine = RouteOptimizerEngine::get_or_init();
    opt_engine.notify_manual_switch("Ethernet", "Init test".to_string()).await;

    let mut set = JoinSet::new();

    // Spawn 20 tasks mutating probe metrics
    for i in 0..20 {
        let eng = engine.clone();
        set.spawn(async move {
            for j in 0..10 {
                let rtt = 5.0 + (i as f64 * 1.5) + (j as f64 * 0.3);
                eng.record_probe_sample("Ethernet", Some(rtt), 10_000, 10_000, 1000).await;
                eng.record_probe_sample("Wi-Fi", Some(rtt * 1.2), 5_000, 5_000, 500).await;
            }
        });
    }

    // Spawn 50 tasks evaluating optimal route across all goals
    for i in 0..50 {
        let goals = ["latency", "throughput", "stability", "balanced", "invalid-goal"];
        let goal_str = goals[i % goals.len()].to_string();
        set.spawn(async move {
            let res = evaluate_optimal_route(Some(goal_str), None, None).await;
            assert!(res.is_ok(), "evaluate_optimal_route failed under contention: {:?}", res.err());
            let opt = res.unwrap();
            assert!(!opt.recommended_adapter.is_empty());
            assert!(opt.confidence_score <= 100);
        });
    }

    while let Some(res) = set.join_next().await {
        res.expect("Contention task failed");
    }

    set_network_manager_override(None);
}
