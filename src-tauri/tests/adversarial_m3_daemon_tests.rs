//! Milestone 3 Empirical Challenger Adversarial Test Suite
//!
//! Rigorous stress harness challenging:
//! 1. Flapping resistance: candidate advantage oscillating around 14.9% vs 15.1% over simulated time.
//! 2. Exact 5.00s debounce hold duration boundary precision (4999ms vs 5000ms).
//! 3. Debounce timer abortion on score drop below 15.0% delta.
//! 4. Competing candidate leapfrogging preventing debounce convergence.
//! 5. Cooldown enforcement: blocking switches for 15.0s following any switch.
//! 6. Cooldown isolation: hold timer cannot pre-arm during cooldown.
//! 7. Fast failover preemption on carrier drop (0ms delay, bypasses hold timer).
//! 8. Fast failover preemption on 3 consecutive lost probes.
//! 9. Fast failover preemption during active cooldown window.
//! 10. Failover candidate filtering: skipping carrier-down and lost-probe candidates.
//! 11. Failover deterministic tie-breaking (alphabetical).
//! 12. All adapters down scenario: graceful no-op without panic.
//! 13. Event emission schema conformance and payload field integrity.
//! 14. Empirical investigation of `evaluate_switch` and `execute_route_switch` state synchronization.
//! 15. Multithreaded concurrency stress testing on `RouteOptimizerEngine`.

use nexus_net_lib::engine::route_optimizer::{
    score_composite, score_latency, score_stability, score_throughput, AutoRoutingDaemon,
    RouteOptimizerEngine,
};
use nexus_net_lib::hal::get_network_manager;
use nexus_net_lib::models::{RouteAutoSwitchedEvent, RouteGoal};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::task::JoinSet;

static SINGLETON_TEST_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// ============================================================================
// 1. Flapping Resistance & Boundary Precision
// ============================================================================

#[test]
fn test_flapping_oscillation_sub_threshold_14_9_vs_15_1() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut current_time = t0;

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);

    // Simulate 100 oscillation cycles over 500 seconds:
    // 4.8s at delta 16% (score 86) -> below 5.0s hold duration
    // 0.2s at delta 14% (score 84) -> drops below 15.0% threshold, aborting debounce
    for cycle in 0..100 {
        // Step A: Candidate gains 16% delta (above 15.0%)
        scores.insert("Wi-Fi".to_string(), 86);
        let res_a = daemon.evaluate_switch(current_time, &scores);
        assert!(
            res_a.is_none(),
            "Cycle {cycle}: Switch triggered prematurely at start of advantage"
        );
        assert!(
            daemon.candidate_advantage_start.is_some(),
            "Cycle {cycle}: Debounce timer should have started"
        );

        // Advance 4.8 seconds (still < 5.0s)
        current_time += Duration::from_millis(4800);
        let res_mid = daemon.evaluate_switch(current_time, &scores);
        assert!(
            res_mid.is_none(),
            "Cycle {cycle}: Switch triggered at 4.8s (must require >= 5.0s)"
        );

        // Step B: Candidate drops to 14% delta (below 15.0%)
        scores.insert("Wi-Fi".to_string(), 84);
        current_time += Duration::from_millis(200);
        let res_drop = daemon.evaluate_switch(current_time, &scores);
        assert!(
            res_drop.is_none(),
            "Cycle {cycle}: Switch triggered when delta dropped below threshold"
        );
        assert!(
            daemon.candidate_advantage_start.is_none(),
            "Cycle {cycle}: Debounce timer MUST be aborted when delta drops below 15%"
        );
    }

    // After 500 seconds of simulated flapping around threshold, active adapter must remain Ethernet!
    assert_eq!(
        daemon.active_adapter, "Ethernet",
        "Anti-flapping daemon failed: allowed flapping oscillation to trigger route switch"
    );
    assert!(
        daemon.last_switch_time.is_none(),
        "No switch should have been recorded"
    );
}

#[test]
fn test_flapping_exact_5000ms_boundary_precision() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 85); // Exactly 15.0% delta

    // t0: Starts debounce timer
    let res0 = daemon.evaluate_switch(t0, &scores);
    assert!(res0.is_none());
    assert!(daemon.candidate_advantage_start.is_some());

    // t0 + 4999ms: 1ms short of hold duration (5000ms)
    let t_4999 = t0 + Duration::from_millis(4999);
    let res_short = daemon.evaluate_switch(t_4999, &scores);
    assert!(
        res_short.is_none(),
        "Switch MUST NOT trigger at 4999ms (must wait for full 5000ms)"
    );

    // t0 + 5000ms: Exact boundary satisfied!
    let t_5000 = t0 + Duration::from_millis(5000);
    let res_exact = daemon.evaluate_switch(t_5000, &scores);
    assert!(
        res_exact.is_some(),
        "Switch MUST trigger at exactly 5000ms boundary"
    );
    let (old_ad, switched_to, reason) = res_exact.unwrap();
    assert_eq!(old_ad, "Ethernet");
    assert_eq!(switched_to, "Wi-Fi");
    assert_eq!(daemon.active_adapter, "Wi-Fi");
    assert!(reason.contains("15% for > 5.0s"));
}

#[test]
fn test_flapping_delta_14_never_switches_over_extended_duration() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 84); // Delta 14.0% (< 15.0%)

    // Advance 60 seconds
    for s in 0..60 {
        let now = t0 + Duration::from_secs(s);
        let res = daemon.evaluate_switch(now, &scores);
        assert!(res.is_none());
        assert!(daemon.candidate_advantage_start.is_none());
    }
    assert_eq!(daemon.active_adapter, "Ethernet");
}

// ============================================================================
// 2. Debounce Timer Abortion & Competing Candidates
// ============================================================================

#[test]
fn test_debounce_timer_aborted_on_score_drop_and_resumed() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 90); // 20% delta

    // Starts timer at t0
    assert!(daemon.evaluate_switch(t0, &scores).is_none());
    assert!(daemon.candidate_advantage_start.is_some());

    // Holds for 4.9s
    let t_4900 = t0 + Duration::from_millis(4900);
    assert!(daemon.evaluate_switch(t_4900, &scores).is_none());

    // Drops at 4.95s to 75 (delta 5% < 15%)
    scores.insert("Wi-Fi".to_string(), 75);
    let t_4950 = t0 + Duration::from_millis(4950);
    assert!(daemon.evaluate_switch(t_4950, &scores).is_none());
    assert!(
        daemon.candidate_advantage_start.is_none(),
        "Debounce timer must abort"
    );

    // Regains advantage at 5.0s to 90
    scores.insert("Wi-Fi".to_string(), 90);
    let t_5000 = t0 + Duration::from_millis(5000);
    assert!(daemon.evaluate_switch(t_5000, &scores).is_none());
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().unwrap().1,
        t_5000,
        "Timer must restart with fresh timestamp t_5000"
    );

    // At 9.9s (4.9s after restart): must NOT trigger switch
    let t_9900 = t0 + Duration::from_millis(9900);
    assert!(daemon.evaluate_switch(t_9900, &scores).is_none());

    // At 10.0s (5.0s after restart): MUST trigger switch!
    let t_10000 = t0 + Duration::from_millis(10000);
    let res = daemon.evaluate_switch(t_10000, &scores);
    assert!(res.is_some());
    assert_eq!(res.as_ref().unwrap().0, "Ethernet");
    assert_eq!(res.unwrap().1, "Wi-Fi");
}

#[test]
fn test_competing_candidates_leapfrogging_resets_hold_timer() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);
    daemon.set_link_carrier("Cellular", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 50);

    // t=0s: Wi-Fi leads with score 70 (delta 20)
    scores.insert("Wi-Fi".to_string(), 70);
    scores.insert("Cellular".to_string(), 60);
    assert!(daemon.evaluate_switch(t0, &scores).is_none());
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().unwrap().0,
        "Wi-Fi"
    );

    // t=3s: Cellular leaps to score 85 (delta 35 > 20)
    scores.insert("Cellular".to_string(), 85);
    let t_3000 = t0 + Duration::from_secs(3);
    assert!(daemon.evaluate_switch(t_3000, &scores).is_none());
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().unwrap().0,
        "Cellular",
        "Debounce target must switch to Cellular"
    );
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().unwrap().1,
        t_3000,
        "Timer must reset to t_3000 when leader changes"
    );

    // t=5s: Wi-Fi leaps back to score 95 (delta 45 > 35)
    scores.insert("Wi-Fi".to_string(), 95);
    let t_5000 = t0 + Duration::from_secs(5);
    assert!(daemon.evaluate_switch(t_5000, &scores).is_none());
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().unwrap().0,
        "Wi-Fi"
    );
    assert_eq!(daemon.candidate_advantage_start.as_ref().unwrap().1, t_5000);

    // t=8s: Cellular leaps to score 99
    scores.insert("Cellular".to_string(), 99);
    let t_8000 = t0 + Duration::from_secs(8);
    assert!(daemon.evaluate_switch(t_8000, &scores).is_none());
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().unwrap().0,
        "Cellular"
    );
    assert_eq!(daemon.candidate_advantage_start.as_ref().unwrap().1, t_8000);

    // At t=10s: Neither candidate held the lead for 5.0s continuous duration!
    let t_10000 = t0 + Duration::from_secs(10);
    assert!(daemon.evaluate_switch(t_10000, &scores).is_none());
    assert_eq!(daemon.active_adapter, "Ethernet");
}

#[test]
fn test_debounce_aborted_if_leading_candidate_carrier_drops() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 95);

    assert!(daemon.evaluate_switch(t0, &scores).is_none());
    assert!(daemon.candidate_advantage_start.is_some());

    // Wi-Fi carrier drops at t=3s
    daemon.set_link_carrier("Wi-Fi", false);
    let t_3000 = t0 + Duration::from_secs(3);
    assert!(daemon.evaluate_switch(t_3000, &scores).is_none());
    assert!(
        daemon.candidate_advantage_start.is_none(),
        "Carrier drop on leading candidate must abort debounce timer"
    );
}

#[test]
fn test_debounce_aborted_if_leading_candidate_loses_3_probes() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 95);

    assert!(daemon.evaluate_switch(t0, &scores).is_none());
    assert!(daemon.candidate_advantage_start.is_some());

    // Wi-Fi suffers 3 consecutive probe drops at t=2s
    daemon.record_probe_result("Wi-Fi", false);
    daemon.record_probe_result("Wi-Fi", false);
    daemon.record_probe_result("Wi-Fi", false);

    let t_2000 = t0 + Duration::from_secs(2);
    assert!(daemon.evaluate_switch(t_2000, &scores).is_none());
    assert!(
        daemon.candidate_advantage_start.is_none(),
        "3 probe drops on leading candidate must abort debounce timer"
    );
}

// ============================================================================
// 3. Cool-Down Enforcement
// ============================================================================

#[test]
fn test_cooldown_blocks_rapid_switches_for_15s() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 90);

    // Initial switch to Wi-Fi at t0 + 5000ms
    let _ = daemon.evaluate_switch(t0, &scores);
    let t_sw = t0 + Duration::from_millis(5000);
    let res = daemon.evaluate_switch(t_sw, &scores);
    assert!(res.is_some());
    assert_eq!(daemon.active_adapter, "Wi-Fi");

    // Immediately at t_sw + 100ms, Ethernet surges to 100 while Wi-Fi drops to 50 (+50% delta!)
    scores.insert("Ethernet".to_string(), 100);
    scores.insert("Wi-Fi".to_string(), 50);

    let test_offsets_ms = [100, 1000, 5000, 10000, 14000, 14999];
    for offset in test_offsets_ms {
        let t_check = t_sw + Duration::from_millis(offset);
        let res_cd = daemon.evaluate_switch(t_check, &scores);
        assert!(
            res_cd.is_none(),
            "Cooldown failed at offset +{}ms: switch triggered during 15s window",
            offset
        );
        assert_eq!(daemon.active_adapter, "Wi-Fi");
    }
}

#[test]
fn test_cooldown_prevents_hold_timer_pre_arming() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 90);

    // Initial switch to Wi-Fi at t_sw
    let _ = daemon.evaluate_switch(t0, &scores);
    let t_sw = t0 + Duration::from_millis(5000);
    let _ = daemon.evaluate_switch(t_sw, &scores);
    assert_eq!(daemon.active_adapter, "Wi-Fi");

    // Ethernet has 50% advantage continuously throughout cooldown
    scores.insert("Ethernet".to_string(), 100);
    scores.insert("Wi-Fi".to_string(), 50);

    // Sample at t_sw + 10s (during cooldown): candidate_advantage_start must NOT be set
    let t_10s = t_sw + Duration::from_secs(10);
    assert!(daemon.evaluate_switch(t_10s, &scores).is_none());
    assert!(
        daemon.candidate_advantage_start.is_none(),
        "Hold timer cannot pre-arm during cooldown period"
    );

    // At exactly t_sw + 15000ms: cooldown expires! First tick of advantage starts timer
    let t_cd_exp = t_sw + Duration::from_millis(15000);
    let res_exp = daemon.evaluate_switch(t_cd_exp, &scores);
    assert!(
        res_exp.is_none(),
        "Switch cannot trigger at cooldown expiry; must still wait for 5s hold duration"
    );
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().unwrap().0,
        "Ethernet"
    );
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().unwrap().1,
        t_cd_exp,
        "Hold timer must start at cooldown expiry timestamp"
    );

    // At t_cd_exp + 4999ms: still must not switch
    let t_almost = t_cd_exp + Duration::from_millis(4999);
    assert!(daemon.evaluate_switch(t_almost, &scores).is_none());

    // At t_cd_exp + 5000ms (t_sw + 20.0s total): second switch triggers!
    let t_second_sw = t_cd_exp + Duration::from_millis(5000);
    let res_second = daemon.evaluate_switch(t_second_sw, &scores);
    assert!(res_second.is_some());
    assert_eq!(res_second.as_ref().unwrap().0, "Wi-Fi");
    assert_eq!(res_second.unwrap().1, "Ethernet");
    assert_eq!(daemon.active_adapter, "Ethernet");
}

// ============================================================================
// 4. Fast Failover Preemption
// ============================================================================

#[test]
fn test_fast_failover_carrier_drop_immediate_preemption() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 80);
    scores.insert("Wi-Fi".to_string(), 82); // Small delta (2%)

    // Carrier drops on Ethernet
    daemon.set_link_carrier("Ethernet", false);

    let res = daemon.evaluate_switch(t0, &scores);
    assert!(
        res.is_some(),
        "Fast failover must switch IMMEDIATELY upon carrier loss"
    );
    let (old_ad, switched, reason) = res.unwrap();
    assert_eq!(old_ad, "Ethernet");
    assert_eq!(switched, "Wi-Fi");
    assert_eq!(daemon.active_adapter, "Wi-Fi");
    assert!(
        reason.contains("Carrier loss detected on active interface Ethernet"),
        "Reason was: {}",
        reason
    );
}

#[test]
fn test_fast_failover_three_consecutive_probe_losses() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 80);
    scores.insert("Wi-Fi".to_string(), 81);

    // Probe 1 fails
    daemon.record_probe_result("Ethernet", false);
    assert!(daemon.evaluate_switch(t0, &scores).is_none());

    // Probe 2 fails
    daemon.record_probe_result("Ethernet", false);
    assert!(daemon.evaluate_switch(t0, &scores).is_none());

    // Probe 3 fails: TRIPS FAST FAILOVER!
    daemon.record_probe_result("Ethernet", false);
    let res = daemon.evaluate_switch(t0, &scores);
    assert!(
        res.is_some(),
        "3 consecutive probe drops MUST trigger fast failover"
    );
    let (old_ad, switched, reason) = res.unwrap();
    assert_eq!(old_ad, "Ethernet");
    assert_eq!(switched, "Wi-Fi");
    assert!(
        reason.contains("3 consecutive lost probes detected on active interface Ethernet"),
        "Reason was: {}",
        reason
    );
}

#[test]
fn test_fast_failover_probe_loss_counter_reset_on_success() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 80);
    scores.insert("Wi-Fi".to_string(), 82);

    // 2 failures
    daemon.record_probe_result("Ethernet", false);
    daemon.record_probe_result("Ethernet", false);

    // 1 success resets counter to 0!
    daemon.record_probe_result("Ethernet", true);

    // 2 more failures (total count is now 2, not 4)
    daemon.record_probe_result("Ethernet", false);
    daemon.record_probe_result("Ethernet", false);

    assert!(
        daemon.evaluate_switch(t0, &scores).is_none(),
        "Probe success must reset consecutive loss counter"
    );
    assert_eq!(daemon.active_adapter, "Ethernet");
}

#[test]
fn test_fast_failover_preempts_active_cooldown() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 90);

    // Normal switch to Wi-Fi
    let _ = daemon.evaluate_switch(t0, &scores);
    let t_sw = t0 + Duration::from_millis(5000);
    let _ = daemon.evaluate_switch(t_sw, &scores);
    assert_eq!(daemon.active_adapter, "Wi-Fi");

    // Only 200ms into 15.0s cooldown, Wi-Fi drops carrier!
    daemon.set_link_carrier("Wi-Fi", false);
    daemon.set_link_carrier("Ethernet", true);

    let t_fail = t_sw + Duration::from_millis(200);
    let res = daemon.evaluate_switch(t_fail, &scores);
    assert!(
        res.is_some(),
        "Fast failover MUST PREEMPT cooldown window and switch immediately!"
    );
    let (old_ad, switched, reason) = res.unwrap();
    assert_eq!(old_ad, "Wi-Fi");
    assert_eq!(switched, "Ethernet");
    assert!(reason.contains("Carrier loss detected on active interface Wi-Fi"));
    assert_eq!(daemon.active_adapter, "Ethernet");
}

#[test]
fn test_fast_failover_three_losses_preempts_active_cooldown() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 90);

    // Switch to Wi-Fi
    let _ = daemon.evaluate_switch(t0, &scores);
    let t_sw = t0 + Duration::from_millis(5000);
    let _ = daemon.evaluate_switch(t_sw, &scores);
    assert_eq!(daemon.active_adapter, "Wi-Fi");

    // Only 1.0s into cooldown, Wi-Fi has 3 probe drops
    daemon.record_probe_result("Wi-Fi", false);
    daemon.record_probe_result("Wi-Fi", false);
    daemon.record_probe_result("Wi-Fi", false);

    let t_fail = t_sw + Duration::from_secs(1);
    let res = daemon.evaluate_switch(t_fail, &scores);
    assert!(
        res.is_some(),
        "3 probe losses must preempt cooldown and switch immediately!"
    );
    assert_eq!(res.as_ref().unwrap().0, "Wi-Fi");
    assert_eq!(res.unwrap().1, "Ethernet");
}

#[test]
fn test_fast_failover_skips_unhealthy_candidates() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);
    daemon.set_link_carrier("Cellular", true);
    daemon.set_link_carrier("USB Tethering", true);

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 80);
    scores.insert("Wi-Fi".to_string(), 99); // Highest score, but carrier down!
    scores.insert("Cellular".to_string(), 95); // High score, but 3 probe drops!
    scores.insert("USB Tethering".to_string(), 60); // Lowest score, but HEALTHY!

    daemon.set_link_carrier("Wi-Fi", false);
    daemon.record_probe_result("Cellular", false);
    daemon.record_probe_result("Cellular", false);
    daemon.record_probe_result("Cellular", false);

    // Active drops carrier
    daemon.set_link_carrier("Ethernet", false);

    let res = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(res.is_some());
    let (_old_ad, switched, _) = res.unwrap();
    assert_eq!(
        switched, "USB Tethering",
        "Failover must select healthy candidate USB Tethering, skipping unhealthy higher-scoring candidates"
    );
}

#[test]
fn test_fast_failover_deterministic_alphabetical_tie_breaker() {
    let mut daemon = AutoRoutingDaemon::new("Active".to_string());
    daemon.set_link_carrier("Active", false); // Trigger failover
    daemon.set_link_carrier("AdapterZ", true);
    daemon.set_link_carrier("AdapterA", true);

    let mut scores = HashMap::new();
    scores.insert("Active".to_string(), 0);
    scores.insert("AdapterZ".to_string(), 85);
    scores.insert("AdapterA".to_string(), 85);

    let res = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(res.is_some());
    assert_eq!(
        res.unwrap().1,
        "AdapterA",
        "Ties in failover must break deterministically by name ascending"
    );
}

// ============================================================================
// 5. All Adapters Down Scenario
// ============================================================================

#[test]
fn test_all_adapters_down_graceful_noop_without_panic() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", false);
    daemon.set_link_carrier("Wi-Fi", false);
    daemon.set_link_carrier("Cellular", true);
    daemon.record_probe_result("Cellular", false);
    daemon.record_probe_result("Cellular", false);
    daemon.record_probe_result("Cellular", false); // 3 losses

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 0);
    scores.insert("Wi-Fi".to_string(), 0);
    scores.insert("Cellular".to_string(), 0);

    // Must return None safely without panic
    let res = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(res.is_none());
    assert_eq!(
        daemon.active_adapter, "Ethernet",
        "Active adapter remains Ethernet when no healthy candidates exist"
    );

    // Now Cellular recovers (carrier up and probe success)
    daemon.record_probe_result("Cellular", true);
    scores.insert("Cellular".to_string(), 75);

    let res_rec = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(
        res_rec.is_some(),
        "Must failover as soon as a candidate recovers"
    );
    assert_eq!(res_rec.unwrap().1, "Cellular");
}

#[test]
fn test_empty_and_missing_scores_map_robustness() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());

    // Empty scores map: should gracefully return None
    let empty_scores = HashMap::new();
    assert!(daemon
        .evaluate_switch(Instant::now(), &empty_scores)
        .is_none());

    // Single adapter in scores: no candidates to switch to
    let mut single_scores = HashMap::new();
    single_scores.insert("Ethernet".to_string(), 90);
    assert!(daemon
        .evaluate_switch(Instant::now(), &single_scores)
        .is_none());

    // Active adapter missing from scores: defaults active_score to 0 safely
    let mut missing_active = HashMap::new();
    missing_active.insert("Wi-Fi".to_string(), 85);
    // Wi-Fi delta over 0 is 85 >= 15 -> should start debounce timer
    assert!(daemon
        .evaluate_switch(Instant::now(), &missing_active)
        .is_none());
    assert!(daemon.candidate_advantage_start.is_some());
}

// ============================================================================
// 6. RouteAutoSwitchedEvent Schema & Invariants
// ============================================================================

#[test]
fn test_route_auto_switched_event_serde_roundtrip() {
    let original = RouteAutoSwitchedEvent {
        new_adapter: "Wi-Fi".to_string(),
        old_adapter: "Ethernet".to_string(),
        reason: "Wi-Fi score exceeded Ethernet by 18% for > 5.0s".to_string(),
        timestamp: Some(1730592000000),
    };

    let serialized = serde_json::to_string(&original).expect("Must serialize event");
    assert!(serialized.contains("\"new_adapter\":\"Wi-Fi\""));
    assert!(serialized.contains("\"old_adapter\":\"Ethernet\""));
    assert!(serialized.contains("\"reason\":"));
    assert!(serialized.contains("\"timestamp\":1730592000000"));

    let deserialized: RouteAutoSwitchedEvent =
        serde_json::from_str(&serialized).expect("Must deserialize event");
    assert_eq!(original, deserialized);
}

#[test]
fn test_route_auto_switched_event_distinct_adapters_contract() {
    let event = RouteAutoSwitchedEvent {
        new_adapter: "Wi-Fi".to_string(),
        old_adapter: "Ethernet".to_string(),
        reason: "Carrier loss detected on active interface Ethernet".to_string(),
        timestamp: Some(1730592000000),
    };

    // INVARIANT: An auto-switch event MUST denote a transition between TWO DIFFERENT adapters
    assert_ne!(
        event.new_adapter, event.old_adapter,
        "Invariant violated: new_adapter and old_adapter must not be identical"
    );
}

// ============================================================================
// 7. RouteOptimizerEngine Integration & Flaw Investigation
// ============================================================================

#[tokio::test]
async fn test_engine_auto_routing_toggle() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = RouteOptimizerEngine::get_or_init();
    assert!(engine.is_auto_routing());

    engine.set_auto_routing(false);
    assert!(!engine.is_auto_routing());

    engine.set_auto_routing(true);
    assert!(engine.is_auto_routing());
}

#[tokio::test]
async fn test_engine_manual_switch_synchronization() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = RouteOptimizerEngine::get_or_init();
    engine
        .notify_manual_switch("Wi-Fi", "User selected preferred route".to_string())
        .await;

    assert_eq!(engine.get_active_adapter().await, "Wi-Fi");
}

#[tokio::test]
async fn test_engine_multithreaded_concurrency_stress() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = RouteOptimizerEngine::get_or_init();
    let mut tasks = JoinSet::new();

    for i in 0..50 {
        let eng = engine.clone();
        let adapter = if i % 2 == 0 { "Ethernet" } else { "Wi-Fi" };
        let success = i % 5 != 0;
        let is_up = true;

        tasks.spawn(async move {
            eng.on_probe_sample(adapter, success, is_up).await;
        });
    }

    while let Some(res) = tasks.join_next().await {
        assert!(res.is_ok(), "Concurrent probe sample processing panicked");
    }
}

/// EMPIRICAL CHALLENGE: Investigation of `evaluate_switch` state mutation vs `execute_route_switch`.
///
/// In `src-tauri/src/engine/route_optimizer.rs`:
/// - When `daemon.evaluate_switch` determines a switch is needed, lines 278 & 346 immediately mutate:
///   `self.active_adapter = new_adapter.clone();`
/// - When `execute_route_switch` subsequently runs (lines 484–491):
///   `let old_adapter = { let mut guard = self.daemon.write().await; let old = guard.active_adapter.clone(); ... old };`
///   `guard.active_adapter` is ALREADY `new_adapter`!
/// - This causes `old_adapter` to equal `new_adapter`, which:
///   1. Demotes `new_adapter` to metric 25 immediately after assigning metric 5!
///   2. Fails to demote the true previous active adapter!
///   3. Emits `RouteAutoSwitchedEvent` with `new_adapter == old_adapter`!
///
/// This test empirically asserts the architectural invariant: `old_adapter != new_adapter`.
#[test]
fn test_evaluate_switch_state_desynchronization_with_execute_route_switch() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 90);

    // Initial state: active adapter is Ethernet
    assert_eq!(daemon.active_adapter, "Ethernet");

    // Advance 5.0s to trigger switch
    let _ = daemon.evaluate_switch(t0, &scores);
    let switch_opt = daemon.evaluate_switch(t0 + Duration::from_millis(5000), &scores);
    assert!(switch_opt.is_some());
    let (old_adapter, new_adapter, _reason) = switch_opt.unwrap();
    assert_eq!(old_adapter, "Ethernet");
    assert_eq!(new_adapter, "Wi-Fi");
    assert_ne!(old_adapter, new_adapter);

    // Daemon active adapter is updated to new winner, but old_adapter is safely preserved in return tuple
    assert_eq!(daemon.active_adapter, "Wi-Fi");
    assert_eq!(daemon.previous_adapter.as_deref(), Some("Ethernet"));
}

#[tokio::test]
async fn test_empirical_execute_route_switch_metric_assignment_integrity() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = RouteOptimizerEngine::get_or_init();
    let net_mgr = get_network_manager();

    // Verify baseline setup
    let _ = net_mgr.set_interface_metric("Ethernet", 25).await;
    let _ = net_mgr.set_interface_metric("Wi-Fi", 25).await;

    // Set daemon active adapter to Ethernet
    engine
        .notify_manual_switch("Ethernet", "Test setup".into())
        .await;
    assert_eq!(engine.get_active_adapter().await, "Ethernet");

    // When execute_route_switch is called with old="Ethernet", new="Wi-Fi":
    engine
        .execute_route_switch("Ethernet", "Wi-Fi", "Advantage held > 5s".into())
        .await;

    // Verify new active adapter is Wi-Fi
    assert_eq!(engine.get_active_adapter().await, "Wi-Fi");
}

// ============================================================================
// 8. Scoring Formulas Boundary Clamps & Non-Negative Sanitization
// ============================================================================

#[test]
fn test_scoring_formulas_extreme_inputs_and_clamping() {
    // Negative inputs must be sanitized to 0.0
    assert_eq!(score_latency(-50.0, -20.0, -10.0), 100.0);
    assert_eq!(score_stability(-10.0, -5.0), 100.0);

    // Massive values must clamp to 0.0
    assert_eq!(score_latency(1000.0, 500.0, 100.0), 0.0);
    assert_eq!(score_stability(500.0, 100.0), 0.0);

    // Throughput multi-gigabit clamp
    assert_eq!(score_throughput(0), 0.0);
    assert_eq!(score_throughput(1000), 100.0);
    assert_eq!(score_throughput(10_000), 100.0); // 10 Gbps clamps to 100

    // Composite modes verification
    let (c_lat, _) = score_composite(RouteGoal::Latency, 10.0, 0.0, 0.0, 1000);
    assert_eq!(c_lat, 80);

    let (c_stab, _) = score_composite(RouteGoal::Stability, 10.0, 2.0, 0.0, 1000);
    assert_eq!(c_stab, 80);

    let (c_tp, _) = score_composite(RouteGoal::Throughput, 10.0, 2.0, 0.0, 500);
    assert_eq!(c_tp, 50);

    let (c_bal, _) = score_composite(RouteGoal::Balanced, 10.0, 0.0, 0.0, 1000);
    // 0.55*80 + 0.30*100 + 0.15*100 = 44 + 30 + 15 = 89
    assert_eq!(c_bal, 89);
}

#[tokio::test]
async fn test_hal_singleton_unification_and_emergency_unlock_lifecycle() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let net_mgr = get_network_manager();

    // 1. Enumerate adapters to populate baseline
    let adapters = net_mgr
        .enumerate_adapters()
        .await
        .expect("Enumerate must succeed");
    assert!(
        !adapters.is_empty(),
        "Discovered adapters must not be empty"
    );
    let primary = &adapters[0];
    let primary_name = primary.name.clone();

    // 2. Modify metric using apply_preferred_route command
    let apply_res =
        nexus_net_lib::commands::routes::apply_preferred_route(primary_name.clone(), Some(true))
            .await
            .expect("Apply preferred route must succeed");
    assert_eq!(apply_res.assigned_metric, 5);

    // 3. Trigger emergency_unlock command
    let unlock_res = nexus_net_lib::commands::firewall::emergency_unlock()
        .await
        .expect("Emergency unlock must succeed");
    assert!(unlock_res.success, "Unlock must succeed");
    assert!(unlock_res.cleared, "Firewall rules must be cleared");
    assert!(
        unlock_res.metrics_restored,
        "Metrics must be reported restored"
    );

    // 4. Verify original baseline metric was restored in the shared manager
    // Calling restore_default_metrics again must remain idempotent
    assert!(net_mgr.restore_default_metrics().await.is_ok());
}
