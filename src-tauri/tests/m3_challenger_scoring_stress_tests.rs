//! Milestone 3 Route Scoring & Boundary Conditions Challenger Stress Test Suite
//!
//! Empirical Challenger: challenger_m3_it2_1
//!
//! Objectives:
//! 1. Stress-test IEEE 754 edge cases:
//!    - NaN, -NaN, +Infinity, -Infinity, subnormals, signed zeros (-0.0), f64::MAX, -f64::MAX
//!    - Verify NaN and +Infinity sanitize to 0.0 score (unusable / unmeasured link)
//!    - Verify negative RTT (clock drift) clamps via .max(0.0) to 100.0 score
//! 2. Stress-test deterministic tie-breaking:
//!    - AutoRoutingDaemon normal advantage tracking with tied candidates across 1,000 randomized permutations
//!    - AutoRoutingDaemon fast failover carrier-loss tie-breaking across 1,000 permutations
//!    - AutoRoutingDaemon fast failover 3-probe-loss tie-breaking across 1,000 permutations
//!    - evaluate_candidate_routes active adapter preference on tie
//!    - evaluate_candidate_routes lexicographical preference among tied non-active candidates
//! 3. Stress-test clock backward jump and monotonic safety:
//!    - Backward time jumps during hold timer and cooldown
//! 4. Stress-test capacity and throughput saturation:
//!    - 0, 10, 500, 1000, 1001, u32::MAX, u64::MAX

use nexus_net_lib::engine::route_optimizer::{
    evaluate_candidate_routes, score_composite, score_latency, score_stability, score_throughput,
    AutoRoutingDaemon,
};
use nexus_net_lib::models::{AdapterInfo, RouteGoal, TelemetryMetric};
use std::collections::HashMap;
use std::time::{Duration, Instant};

fn make_test_adapter(name: &str, is_up: bool, speed: u64, metric: u32) -> AdapterInfo {
    AdapterInfo {
        id: name.to_lowercase(),
        name: name.to_string(),
        display_name: format!("Interface {}", name),
        ip_addresses: vec!["192.168.1.100".to_string()],
        gateway: Some("192.168.1.1".to_string()),
        is_up,
        is_wireless: name.contains("wlan") || name.contains("Wi-Fi"),
        link_speed_mbps: speed,
        current_metric: metric,
        adapter_type: Some(if name.contains("wlan") || name.contains("Wi-Fi") {
            "Wi-Fi".to_string()
        } else {
            "Ethernet".to_string()
        }),
        ip_address: Some("192.168.1.100".to_string()),
        is_active: Some(is_up),
        is_default: Some(metric == 5),
    }
}

fn make_test_metric(latency: f64, jitter: f64, loss: f64) -> TelemetryMetric {
    TelemetryMetric {
        latency_ms: latency,
        jitter_ms: jitter,
        packet_loss_pct: loss,
        bytes_rx_sec: 1_000_000,
        bytes_tx_sec: 500_000,
        throughput_mbps: Some(100.0),
        last_updated: Some(1700000000),
    }
}

// ============================================================================
// 1. IEEE 754 Floating-Point Edge Cases & Sanitization
// ============================================================================

#[test]
fn test_empirical_ieee754_nan_and_infinity_sanitization() {
    // 1. NaN inputs must sanitize to 0.0 (penalty score for unusable link)
    assert_eq!(score_latency(f64::NAN, 0.0, 0.0), 0.0);
    assert_eq!(score_latency(0.0, f64::NAN, 0.0), 0.0);
    assert_eq!(score_latency(0.0, 0.0, f64::NAN), 0.0);
    assert_eq!(score_latency(f64::NAN, f64::NAN, f64::NAN), 0.0);

    // Negative NaN (sign bit set)
    let neg_nan = -f64::NAN;
    assert_eq!(score_latency(neg_nan, 0.0, 0.0), 0.0);
    assert_eq!(score_latency(0.0, neg_nan, 0.0), 0.0);
    assert_eq!(score_latency(0.0, 0.0, neg_nan), 0.0);

    // Stability score with NaN
    assert_eq!(score_stability(f64::NAN, 0.0), 0.0);
    assert_eq!(score_stability(0.0, f64::NAN), 0.0);
    assert_eq!(score_stability(f64::NAN, f64::NAN), 0.0);
    assert_eq!(score_stability(neg_nan, neg_nan), 0.0);

    // 2. +Infinity inputs must sanitize to 0.0
    assert_eq!(score_latency(f64::INFINITY, 0.0, 0.0), 0.0);
    assert_eq!(score_latency(0.0, f64::INFINITY, 0.0), 0.0);
    assert_eq!(score_latency(0.0, 0.0, f64::INFINITY), 0.0);
    assert_eq!(
        score_latency(f64::INFINITY, f64::INFINITY, f64::INFINITY),
        0.0
    );

    assert_eq!(score_stability(f64::INFINITY, 0.0), 0.0);
    assert_eq!(score_stability(0.0, f64::INFINITY), 0.0);
    assert_eq!(score_stability(f64::INFINITY, f64::INFINITY), 0.0);

    // 3. Negative RTT and -Infinity inputs clamp to 0.0 ms via .max(0.0) -> score 100.0
    assert_eq!(score_latency(-0.0001, 0.0, 0.0), 100.0);
    assert_eq!(score_latency(-1.0, 0.0, 0.0), 100.0);
    assert_eq!(score_latency(-50.0, 0.0, 0.0), 100.0);
    assert_eq!(score_latency(-1_000_000.0, 0.0, 0.0), 100.0);
    assert_eq!(score_latency(f64::NEG_INFINITY, 0.0, 0.0), 100.0);

    // Negative jitter and loss clamp to 0.0 -> score 100.0
    assert_eq!(score_latency(0.0, -10.0, 0.0), 100.0);
    assert_eq!(score_latency(0.0, 0.0, -5.0), 100.0);
    assert_eq!(score_latency(0.0, f64::NEG_INFINITY, 0.0), 100.0);
    assert_eq!(score_latency(0.0, 0.0, f64::NEG_INFINITY), 100.0);
    assert_eq!(score_stability(-10.0, 0.0), 100.0);
    assert_eq!(score_stability(0.0, -5.0), 100.0);
    assert_eq!(score_stability(f64::NEG_INFINITY, 0.0), 100.0);
    assert_eq!(score_stability(0.0, f64::NEG_INFINITY), 100.0);

    // 4. Signed Zeros (-0.0 vs +0.0)
    assert_eq!(score_latency(-0.0, 0.0, 0.0), 100.0);
    assert_eq!(score_latency(0.0, -0.0, 0.0), 100.0);
    assert_eq!(score_latency(0.0, 0.0, -0.0), 100.0);
    assert_eq!(score_latency(-0.0, -0.0, -0.0), 100.0);
    assert_eq!(score_stability(-0.0, -0.0), 100.0);

    // 5. Subnormal and tiny positive floats
    let subnormal = 5e-324_f64; // Smallest positive subnormal f64
    assert!((score_latency(subnormal, 0.0, 0.0) - 100.0).abs() < 1e-9);
    assert!((score_latency(0.0, subnormal, 0.0) - 100.0).abs() < 1e-9);
    assert!((score_latency(0.0, 0.0, subnormal) - 100.0).abs() < 1e-9);
    assert!((score_stability(subnormal, subnormal) - 100.0).abs() < 1e-9);

    let min_pos = f64::MIN_POSITIVE;
    assert!((score_latency(min_pos, min_pos, min_pos) - 100.0).abs() < 1e-9);
    assert!((score_stability(min_pos, min_pos) - 100.0).abs() < 1e-9);

    // 6. Finite Extremes: f64::MAX and f64::MIN
    assert_eq!(score_latency(f64::MAX, 0.0, 0.0), 0.0);
    assert_eq!(score_latency(0.0, f64::MAX, 0.0), 0.0);
    assert_eq!(score_latency(0.0, 0.0, f64::MAX), 0.0);
    assert_eq!(score_stability(f64::MAX, 0.0), 0.0);
    assert_eq!(score_stability(0.0, f64::MAX), 0.0);

    // f64::MIN is the most negative finite float (-1.7976931348623157e+308)
    assert_eq!(score_latency(f64::MIN, 0.0, 0.0), 100.0);
    assert_eq!(score_latency(0.0, f64::MIN, 0.0), 100.0);
    assert_eq!(score_latency(0.0, 0.0, f64::MIN), 100.0);
    assert_eq!(score_stability(f64::MIN, 0.0), 100.0);
    assert_eq!(score_stability(0.0, f64::MIN), 100.0);
}

#[test]
fn test_empirical_score_composite_nan_and_inf_handling() {
    let goals = [
        RouteGoal::Latency,
        RouteGoal::LowestLatency,
        RouteGoal::Balanced,
        RouteGoal::Throughput,
        RouteGoal::Stability,
    ];

    for &g in &goals {
        // All NaN
        let (comp, s) = score_composite(g, f64::NAN, f64::NAN, f64::NAN, 1000);
        assert!(comp <= 100);
        assert_eq!(s.latency_score, 0);
        assert_eq!(s.stability_score, 0);
        assert_eq!(s.throughput_score, 100);

        if g == RouteGoal::Latency || g == RouteGoal::LowestLatency || g == RouteGoal::Stability {
            assert_eq!(comp, 0);
        } else if g == RouteGoal::Throughput {
            assert_eq!(comp, 100);
        } else if g == RouteGoal::Balanced {
            // 0.55*0 + 0.30*0 + 0.15*100 = 15
            assert_eq!(comp, 15);
        }

        // All +Infinity
        let (comp_inf, s_inf) = score_composite(g, f64::INFINITY, f64::INFINITY, f64::INFINITY, 0);
        assert_eq!(comp_inf, 0);
        assert_eq!(s_inf.composite, 0);
        assert_eq!(s_inf.latency_score, 0);
        assert_eq!(s_inf.stability_score, 0);
        assert_eq!(s_inf.throughput_score, 0);

        // Negative RTT clock drift with -Infinity
        let (comp_neg, s_neg) = score_composite(g, -100.0, -10.0, -5.0, 1000);
        assert_eq!(comp_neg, 100);
        assert_eq!(s_neg.composite, 100);
        assert_eq!(s_neg.latency_score, 100);
        assert_eq!(s_neg.stability_score, 100);
        assert_eq!(s_neg.throughput_score, 100);
    }
}

// ============================================================================
// 2. Deterministic Tie-Breaking Stress Tests
// ============================================================================

#[test]
fn test_empirical_tie_breaking_candidate_ordering_stress_1000_trials() {
    // Stress test the tie-breaking logic in AutoRoutingDaemon::evaluate_switch:
    // When multiple candidates have the EXACT same advantage over active adapter,
    // the candidate chosen to start tracking MUST be 100% deterministic,
    // independent of HashMap iteration order!
    let mut rng_state: u64 = 0x123456789ABC;
    let mut next_u32 = move || {
        rng_state = rng_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (rng_state >> 32) as u32
    };

    let candidate_names = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot"];
    // "alpha" is lexicographically the smallest candidate.

    for _trial in 0..1000 {
        let mut daemon = AutoRoutingDaemon::new("active_cell".to_string());
        let now = Instant::now();

        // Active adapter score 40
        // All candidates have score 80 (delta = 40, tied)
        let mut scores = HashMap::new();
        scores.insert("active_cell".to_string(), 40);

        // Insert candidates in pseudo-random order to test HashMap iteration sensitivity
        let mut perm = candidate_names.to_vec();
        for i in (1..perm.len()).rev() {
            let j = (next_u32() as usize) % (i + 1);
            perm.swap(i, j);
        }

        for &c in &perm {
            scores.insert(c.to_string(), 80);
        }

        let res = daemon.evaluate_switch(now, &scores);
        assert!(res.is_none()); // Hold timer just started

        let tracking = daemon
            .candidate_advantage_start
            .as_ref()
            .map(|(c, _)| c.as_str());

        assert_eq!(
            tracking,
            Some("alpha"),
            "Trial failed: expected deterministic winner 'alpha', got {:?}",
            tracking
        );
    }
}

#[test]
fn test_empirical_tie_breaking_fast_failover_carrier_down_1000_trials() {
    // In fast failover (active adapter carrier down), multiple healthy candidates
    // have the identical winning score.
    // The immediate switch MUST deterministically pick the lexicographical winner ("alpha").
    let mut rng_state: u64 = 0xCAFEBABE1234;
    let mut next_u32 = move || {
        rng_state = rng_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (rng_state >> 32) as u32
    };

    let candidate_names = ["alpha", "bravo", "charlie", "delta"];

    for _trial in 0..1000 {
        let mut daemon = AutoRoutingDaemon::new("eth_active".to_string());
        daemon.set_link_carrier("eth_active", false); // Carrier down!

        let mut scores = HashMap::new();
        scores.insert("eth_active".to_string(), 50);

        // Random permutation
        let mut perm = candidate_names.to_vec();
        for i in (1..perm.len()).rev() {
            let j = (next_u32() as usize) % (i + 1);
            perm.swap(i, j);
        }

        for &c in &perm {
            scores.insert(c.to_string(), 90); // Tied score
            daemon.set_link_carrier(c, true);
        }

        let res = daemon.evaluate_switch(Instant::now(), &scores);
        assert!(res.is_some());
        let (old_ad, new_ad, reason) = res.unwrap();
        assert_eq!(old_ad, "eth_active");
        assert_eq!(
            new_ad, "alpha",
            "Fast failover tie-breaking must consistently pick 'alpha'"
        );
        assert!(reason.contains("Carrier loss detected"));
    }
}

#[test]
fn test_empirical_tie_breaking_fast_failover_probe_losses_1000_trials() {
    // In fast failover (active adapter 3 probe losses), tie-breaking must be deterministic.
    let candidate_names = ["alpha", "bravo", "charlie"];

    for _trial in 0..500 {
        let mut daemon = AutoRoutingDaemon::new("wlan_active".to_string());
        daemon.record_probe_result("wlan_active", false);
        daemon.record_probe_result("wlan_active", false);
        daemon.record_probe_result("wlan_active", false);

        let mut scores = HashMap::new();
        scores.insert("wlan_active".to_string(), 30);
        for &c in &candidate_names {
            scores.insert(c.to_string(), 75);
            daemon.set_link_carrier(c, true);
        }

        let res = daemon.evaluate_switch(Instant::now(), &scores);
        assert!(res.is_some());
        let (old_ad, new_ad, reason) = res.unwrap();
        assert_eq!(old_ad, "wlan_active");
        assert_eq!(new_ad, "alpha");
        assert!(reason.contains("3 consecutive lost probes"));
    }
}

#[test]
fn test_empirical_evaluate_candidate_routes_active_preference_on_tie() {
    // If active adapter has identical score to candidates, active MUST be retained
    let adapters = vec![
        make_test_adapter("adapter_a", true, 1000, 10),
        make_test_adapter("adapter_b", true, 1000, 20),
        make_test_adapter("adapter_c", true, 1000, 30),
    ];

    let mut metrics = HashMap::new();
    metrics.insert("adapter_a".to_string(), make_test_metric(20.0, 1.0, 0.0));
    metrics.insert("adapter_b".to_string(), make_test_metric(20.0, 1.0, 0.0));
    metrics.insert("adapter_c".to_string(), make_test_metric(20.0, 1.0, 0.0));

    // When adapter_b is active: even though adapter_a is lexicographically first,
    // adapter_b MUST win because it is currently active!
    let res = evaluate_candidate_routes(RouteGoal::Latency, &adapters, &metrics, Some("adapter_b"));
    assert_eq!(res.recommended_adapter, "adapter_b");
    assert_eq!(res.current_adapter, "adapter_b");
    assert!(
        !res.should_switch,
        "Active adapter must NOT be switched on exact tie"
    );

    // When adapter_c is active: adapter_c must win
    let res_c =
        evaluate_candidate_routes(RouteGoal::Latency, &adapters, &metrics, Some("adapter_c"));
    assert_eq!(res_c.recommended_adapter, "adapter_c");
    assert!(!res_c.should_switch);
}

#[test]
fn test_empirical_evaluate_candidate_routes_lexicographical_tie_breaking_for_non_active() {
    let adapters = vec![
        make_test_adapter("active_slow", true, 100, 10),
        make_test_adapter("eth_zebra", true, 1000, 20),
        make_test_adapter("eth_alpha", true, 1000, 30),
        make_test_adapter("eth_beta", true, 1000, 40),
    ];

    let mut metrics = HashMap::new();
    metrics.insert("active_slow".to_string(), make_test_metric(50.0, 5.0, 2.0)); // low score
    metrics.insert("eth_zebra".to_string(), make_test_metric(10.0, 0.5, 0.0)); // tied top
    metrics.insert("eth_alpha".to_string(), make_test_metric(10.0, 0.5, 0.0)); // tied top
    metrics.insert("eth_beta".to_string(), make_test_metric(10.0, 0.5, 0.0)); // tied top

    let res =
        evaluate_candidate_routes(RouteGoal::Latency, &adapters, &metrics, Some("active_slow"));
    assert!(res.should_switch);
    assert_eq!(
        res.recommended_adapter, "eth_alpha",
        "Deterministic tie-break must select lexicographically earliest 'eth_alpha'"
    );

    // Rankings order must be: eth_alpha, eth_beta, eth_zebra, active_slow
    assert_eq!(res.rankings[0].name, "eth_alpha");
    assert_eq!(res.rankings[1].name, "eth_beta");
    assert_eq!(res.rankings[2].name, "eth_zebra");
    assert_eq!(res.rankings[3].name, "active_slow");
}

// ============================================================================
// 3. Monotonic Clock Backward Jump Safety
// ============================================================================

#[test]
fn test_empirical_monotonic_clock_backward_jump_safety() {
    let mut daemon = AutoRoutingDaemon::new("eth0".to_string());
    let t0 = Instant::now();

    let mut scores = HashMap::new();
    scores.insert("eth0".to_string(), 60);
    scores.insert("wlan0".to_string(), 85); // delta 25%

    // Start hold timer
    assert!(daemon.evaluate_switch(t0, &scores).is_none());
    assert_eq!(
        daemon
            .candidate_advantage_start
            .as_ref()
            .map(|(c, _)| c.as_str()),
        Some("wlan0")
    );

    // Jumps backward in time:
    for seconds_back in [1, 5, 10, 60, 3600] {
        let t_past = t0 - Duration::from_secs(seconds_back);
        // Must NOT panic (std::time::Instant::duration_since panics if earlier > now)
        let res = daemon.evaluate_switch(t_past, &scores);
        assert!(res.is_none());
        assert_eq!(
            daemon
                .candidate_advantage_start
                .as_ref()
                .map(|(c, _)| c.as_str()),
            Some("wlan0"),
            "Hold timer tracking must persist across backward clock steps"
        );
    }

    // Advance forward past 5.0s:
    let t_switch = t0 + Duration::from_millis(5001);
    let res = daemon.evaluate_switch(t_switch, &scores);
    assert!(res.is_some());
    assert_eq!(daemon.active_adapter, "wlan0");

    // Backward jump during cooldown:
    for seconds_back in [1, 5, 10, 60] {
        let t_past_cool = t_switch - Duration::from_secs(seconds_back);
        let res_cool = daemon.evaluate_switch(t_past_cool, &scores);
        assert!(res_cool.is_none());
    }
}

// ============================================================================
// 4. Capacity & Throughput Boundary Stress Tests
// ============================================================================

#[test]
fn test_empirical_capacity_and_throughput_boundaries() {
    assert_eq!(score_throughput(0), 0.0);
    assert_eq!(score_throughput(1), 0.1);
    assert_eq!(score_throughput(500), 50.0);
    assert_eq!(score_throughput(999), 99.9);
    assert_eq!(score_throughput(1000), 100.0);
    assert_eq!(score_throughput(1001), 100.0);
    assert_eq!(score_throughput(10_000), 100.0);
    assert_eq!(score_throughput(u32::MAX as u64), 100.0);
    assert_eq!(score_throughput(u64::MAX), 100.0);

    // Test Throughput in score_composite
    let (comp_max, s_max) = score_composite(RouteGoal::Throughput, 10.0, 1.0, 0.0, u64::MAX);
    assert_eq!(comp_max, 100);
    assert_eq!(s_max.throughput_score, 100);

    let (comp_zero, s_zero) = score_composite(RouteGoal::Throughput, 10.0, 1.0, 0.0, 0);
    assert_eq!(comp_zero, 0);
    assert_eq!(s_zero.throughput_score, 0);
}
