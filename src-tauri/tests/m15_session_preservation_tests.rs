//! Milestone 15-C Integration Tests: Mid-Match Session Preservation & Emergency Failover
//!
//! Verifies:
//! - Feature 9: Mid-Match Connection Hysteresis (5.0s hold, 15% score delta, session lock deferral, soft handover)
//! - Feature 10: Emergency Carrier Loss Failover (immediate link-down / 3x probe loss failover overriding session lock)

use std::collections::HashMap;
use std::time::{Duration, Instant};

use nexus_net_lib::engine::route_optimizer::{
    AutoRoutingDaemon, DeferredSwitch, RouteOptimizerEngine, ScoreSample,
};

// ============================================================================
// FEATURE 9: Mid-Match Connection Hysteresis Tests
// ============================================================================

#[test]
fn test_f9_session_flag_toggling_and_defaults() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    assert_eq!(daemon.active_adapter, "Ethernet");
    assert!(!daemon.is_gaming_session(), "Session must default to inactive");
    assert!(daemon.pending_deferred_switch.is_none());
    assert!(daemon.candidate_advantage_start.is_none());

    // Enable gaming session
    daemon.set_gaming_session(true);
    assert!(daemon.is_gaming_session());

    // Disable gaming session
    daemon.set_gaming_session(false);
    assert!(!daemon.is_gaming_session());
}

#[test]
fn test_f9_advantage_detection_and_5s_hold_requirement() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Ethernet".to_string(), 60);
    scores.insert("Wi-Fi".to_string(), 85); // delta = +25 >= 15

    // t0: Advantage first observed, 5.0s hold timer initiated
    let switch_t0 = daemon.evaluate_switch(t0, &scores);
    assert!(switch_t0.is_none(), "Must hold switch at initial detection");
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().map(|(c, _)| c.as_str()),
        Some("Wi-Fi")
    );
    assert!(daemon.pending_deferred_switch.is_none());

    // t0 + 2.5s: Hold duration not yet satisfied (< 5.0s)
    let t_mid = t0 + Duration::from_millis(2500);
    let switch_mid = daemon.evaluate_switch(t_mid, &scores);
    assert!(switch_mid.is_none(), "Must hold switch while hold duration < 5.0s");
    assert_eq!(daemon.active_adapter, "Ethernet");

    // t0 + 5.1s (normal mode, no match): Hold duration satisfied -> executes switch!
    let t_done = t0 + Duration::from_millis(5100);
    let switch_done = daemon.evaluate_switch(t_done, &scores);
    assert!(switch_done.is_some(), "Must execute switch when hold duration satisfied");
    let (old, new_ad, reason) = switch_done.unwrap();
    assert_eq!(old, "Ethernet");
    assert_eq!(new_ad, "Wi-Fi");
    assert_eq!(daemon.active_adapter, "Wi-Fi");
    assert!(reason.contains("exceeded"));
}

#[test]
fn test_f9_session_active_defers_switch_at_5s_threshold() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_gaming_session(true); // Active gaming match in progress!

    let t0 = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Ethernet".to_string(), 60);
    scores.insert("Wi-Fi".to_string(), 85); // delta = +25 >= 15

    // t0: Hold timer starts
    assert!(daemon.evaluate_switch(t0, &scores).is_none());
    assert!(daemon.pending_deferred_switch.is_none());

    // t0 + 5.1s: Hold duration satisfied, but match is active -> DEFER!
    let t1 = t0 + Duration::from_millis(5100);
    let switch_result = daemon.evaluate_switch(t1, &scores);
    assert!(
        switch_result.is_none(),
        "Default route switch must be deferred during active gaming session to prevent mid-game IP dropouts"
    );

    // Verify deferred switch metadata
    assert_eq!(daemon.active_adapter, "Ethernet", "Active adapter must remain unchanged");
    assert!(daemon.pending_deferred_switch.is_some());
    let deferred = daemon.pending_deferred_switch.as_ref().unwrap();
    assert_eq!(deferred.candidate_adapter, "Wi-Fi");
    assert_eq!(deferred.score_delta, 25.0);
    assert!(deferred.reason.contains("holding mid-match"));
}

#[test]
fn test_f9_notify_session_ended_commits_soft_handover() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_gaming_session(true);

    let t0 = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Ethernet".to_string(), 55);
    scores.insert("Wi-Fi".to_string(), 85);

    // Reach 5.0s hold and defer switch
    let _ = daemon.evaluate_switch(t0, &scores);
    let t1 = t0 + Duration::from_millis(5100);
    let _ = daemon.evaluate_switch(t1, &scores);
    assert!(daemon.pending_deferred_switch.is_some());

    // Match concludes: trigger soft handover
    let handover = daemon.notify_session_ended();
    assert!(handover.is_some(), "Match conclusion must commit deferred switch");
    let (old_ad, new_ad, reason) = handover.unwrap();
    assert_eq!(old_ad, "Ethernet");
    assert_eq!(new_ad, "Wi-Fi");
    assert!(reason.contains("Post-match handover"));

    // Verify internal state update
    assert_eq!(daemon.active_adapter, "Wi-Fi");
    assert_eq!(daemon.previous_adapter, Some("Ethernet".to_string()));
    assert!(!daemon.is_gaming_session());
    assert!(daemon.pending_deferred_switch.is_none());
    assert!(daemon.last_switch_time.is_some());
}

#[test]
fn test_f9_notify_session_ended_without_pending_returns_none() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_gaming_session(true);

    // No switch pending
    let handover = daemon.notify_session_ended();
    assert!(handover.is_none());
    assert_eq!(daemon.active_adapter, "Ethernet");
    assert!(!daemon.is_gaming_session());
}

#[test]
fn test_f9_delta_threshold_boundary_15_percent() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();

    // 14% delta (< 15.0 threshold) -> ignored
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 84); // delta = 14
    let _ = daemon.evaluate_switch(t0, &scores);
    assert!(daemon.candidate_advantage_start.is_none(), "Delta < 15 must not start hold timer");

    // Exactly 15% delta (>= 15.0 threshold) -> tracked
    scores.insert("Wi-Fi".to_string(), 85); // delta = 15
    let _ = daemon.evaluate_switch(t0, &scores);
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().map(|(c, _)| c.as_str()),
        Some("Wi-Fi")
    );
}

#[test]
fn test_f9_candidate_advantage_reset_when_score_drops() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Ethernet".to_string(), 60);
    scores.insert("Wi-Fi".to_string(), 85);

    // Advantage start
    let _ = daemon.evaluate_switch(t0, &scores);
    assert!(daemon.candidate_advantage_start.is_some());

    // Score drops before 5.0s elapsed (delta = 5 < 15)
    let t_drop = t0 + Duration::from_millis(2000);
    scores.insert("Wi-Fi".to_string(), 65);
    let switch_drop = daemon.evaluate_switch(t_drop, &scores);
    assert!(switch_drop.is_none());
    assert!(daemon.candidate_advantage_start.is_none(), "Hold timer must reset when delta collapses");
    assert!(daemon.pending_deferred_switch.is_none());
}

#[test]
fn test_f9_top_contender_change_resets_hold_timer() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Ethernet".to_string(), 50);
    scores.insert("Wi-Fi".to_string(), 75); // delta 25
    scores.insert("Cellular".to_string(), 70);

    // Start tracking Wi-Fi
    let _ = daemon.evaluate_switch(t0, &scores);
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().map(|(c, _)| c.as_str()),
        Some("Wi-Fi")
    );

    // At t0 + 2s, Cellular surges ahead with delta 40
    let t1 = t0 + Duration::from_millis(2000);
    scores.insert("Cellular".to_string(), 90);
    let _ = daemon.evaluate_switch(t1, &scores);

    // Must reset hold timer to track Cellular starting at t1
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().map(|(c, _)| c.as_str()),
        Some("Cellular")
    );
    assert_eq!(
        daemon.candidate_advantage_start.as_ref().map(|(_, start)| *start),
        Some(t1)
    );
}

#[test]
fn test_f9_anti_flapping_15s_cooldown_window() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Ethernet".to_string(), 50);
    scores.insert("Wi-Fi".to_string(), 85);

    // Hold and switch to Wi-Fi at t0 + 5.1s
    let _ = daemon.evaluate_switch(t0, &scores);
    let t1 = t0 + Duration::from_millis(5100);
    let switch1 = daemon.evaluate_switch(t1, &scores);
    assert!(switch1.is_some());
    assert_eq!(daemon.active_adapter, "Wi-Fi");

    // Immediately at t1 + 1.0s, Ethernet scores 95 (delta 10 over Wi-Fi 85, say Wi-Fi drops to 60)
    let t_cool = t1 + Duration::from_millis(1000);
    scores.insert("Wi-Fi".to_string(), 60);
    scores.insert("Ethernet".to_string(), 90); // delta +30
    let switch_flapping = daemon.evaluate_switch(t_cool, &scores);
    assert!(
        switch_flapping.is_none(),
        "Must suppress switches during 15.0s cooldown window to prevent flapping"
    );

    // After 15.1s cooldown window elapsed (t1 + 15.1s)
    let t_after_cool = t1 + Duration::from_millis(15100);
    let _ = daemon.evaluate_switch(t_after_cool, &scores);
    assert!(
        daemon.candidate_advantage_start.is_some(),
        "Evaluation should resume once cooldown expires"
    );
}

#[test]
fn test_f9_clock_backward_jump_safety() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Ethernet".to_string(), 60);
    scores.insert("Wi-Fi".to_string(), 85);

    // t0: hold timer starts
    let _ = daemon.evaluate_switch(t0, &scores);
    assert!(daemon.candidate_advantage_start.is_some());

    // Sudden backward clock jump: now < start_time
    let t_past = t0 - Duration::from_secs(60);
    let res = daemon.evaluate_switch(t_past, &scores);
    assert!(res.is_none());
    assert!(daemon.candidate_advantage_start.is_some(), "Timer state preserved safely");
}

#[test]
fn test_f9_deterministic_tie_breaking_lexicographic() {
    let mut daemon = AutoRoutingDaemon::new("Cellular".to_string());
    let now = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Cellular".to_string(), 40);
    scores.insert("Wi-Fi".to_string(), 80); // delta 40
    scores.insert("Ethernet".to_string(), 80); // delta 40

    // Repeat 20 times: Ethernet must always win deterministically because "Ethernet" < "Wi-Fi"
    for _ in 0..20 {
        let _ = daemon.evaluate_switch(now, &scores);
        assert_eq!(
            daemon.candidate_advantage_start.as_ref().map(|(c, _)| c.as_str()),
            Some("Ethernet"),
            "Tie breaking must deterministically select candidate alphabetically without oscillation"
        );
    }
}

// ============================================================================
// FEATURE 10: Emergency Carrier Loss Failover Tests
// ============================================================================

#[test]
fn test_f10_emergency_carrier_loss_overrides_session_lock() {
    let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
    daemon.set_gaming_session(true); // Active gaming match!
    let t0 = Instant::now();

    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Wi-Fi".to_string(), 80);
    scores.insert("Ethernet".to_string(), 75);

    // Active interface Wi-Fi loses physical carrier (operstate down)
    daemon.set_link_carrier("Wi-Fi", false);
    daemon.set_link_carrier("Ethernet", true);

    let failover = daemon.evaluate_switch(t0, &scores);
    assert!(
        failover.is_some(),
        "Physical carrier loss must trigger immediate failover even during active match"
    );

    let (old_ad, new_ad, reason) = failover.unwrap();
    assert_eq!(old_ad, "Wi-Fi");
    assert_eq!(new_ad, "Ethernet");
    assert!(reason.contains("Carrier loss detected on active interface Wi-Fi"));
    assert_eq!(daemon.active_adapter, "Ethernet");
}

#[test]
fn test_f10_emergency_3_consecutive_probe_losses_overrides_session() {
    let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
    daemon.set_gaming_session(true);
    let t0 = Instant::now();

    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Wi-Fi".to_string(), 80);
    scores.insert("Ethernet".to_string(), 75);

    daemon.set_link_carrier("Wi-Fi", true);
    daemon.set_link_carrier("Ethernet", true);

    // 1st probe loss: no failover
    daemon.record_probe_result("Wi-Fi", false);
    assert!(daemon.evaluate_switch(t0, &scores).is_none());

    // 2nd probe loss: no failover
    daemon.record_probe_result("Wi-Fi", false);
    assert!(daemon.evaluate_switch(t0, &scores).is_none());

    // 3rd consecutive probe loss: immediate failover!
    daemon.record_probe_result("Wi-Fi", false);
    let failover = daemon.evaluate_switch(t0, &scores);
    assert!(
        failover.is_some(),
        "3 consecutive probe losses must trigger immediate failover even during active match"
    );

    let (old_ad, new_ad, reason) = failover.unwrap();
    assert_eq!(old_ad, "Wi-Fi");
    assert_eq!(new_ad, "Ethernet");
    assert!(reason.contains("3 consecutive lost probes detected on active interface Wi-Fi"));
    assert_eq!(daemon.active_adapter, "Ethernet");
}

#[test]
fn test_f10_probe_success_resets_loss_counter() {
    let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
    let t0 = Instant::now();
    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Wi-Fi".to_string(), 80);
    scores.insert("Ethernet".to_string(), 75);

    // 2 losses
    daemon.record_probe_result("Wi-Fi", false);
    daemon.record_probe_result("Wi-Fi", false);
    assert_eq!(daemon.consecutive_probe_losses.get("Wi-Fi"), Some(&2));

    // 1 success resets counter to 0
    daemon.record_probe_result("Wi-Fi", true);
    assert_eq!(daemon.consecutive_probe_losses.get("Wi-Fi"), Some(&0));

    // Next failure only increments to 1, no failover triggered
    daemon.record_probe_result("Wi-Fi", false);
    assert!(daemon.evaluate_switch(t0, &scores).is_none());
}

#[test]
fn test_f10_failover_chooses_best_healthy_backup() {
    let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
    daemon.set_link_carrier("Wi-Fi", false); // Active down!

    // Candidate 1: Cellular (carrier down)
    daemon.set_link_carrier("Cellular", false);

    // Candidate 2: Ethernet (healthy, score 60)
    daemon.set_link_carrier("Ethernet", true);

    // Candidate 3: Secondary LAN (healthy, score 85)
    daemon.set_link_carrier("LAN2", true);

    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Wi-Fi".to_string(), 0);
    scores.insert("Cellular".to_string(), 99); // Dead carrier, should not be picked!
    scores.insert("Ethernet".to_string(), 60);
    scores.insert("LAN2".to_string(), 85);

    let failover = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(failover.is_some());
    let (_, target, _) = failover.unwrap();
    assert_eq!(
        target, "LAN2",
        "Failover must select the highest-scoring healthy backup adapter"
    );
}

#[test]
fn test_f10_failover_all_backups_down_graceful_no_panic() {
    let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
    daemon.set_link_carrier("Wi-Fi", false); // Active down

    // All backup candidates also down
    daemon.set_link_carrier("Ethernet", false);
    daemon.set_link_carrier("Cellular", false);

    let mut scores: HashMap<String, ScoreSample> = HashMap::new();
    scores.insert("Wi-Fi".to_string(), 0);
    scores.insert("Ethernet".to_string(), 50);
    scores.insert("Cellular".to_string(), 40);

    let res = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(res.is_none(), "When all candidates are down, failover must return None without panicking");
    assert_eq!(daemon.active_adapter, "Wi-Fi");
}

#[test]
fn test_f10_failover_clears_pending_deferred_switch() {
    let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
    daemon.set_gaming_session(true);

    // Manually plant a pending deferred switch
    daemon.pending_deferred_switch = Some(DeferredSwitch {
        candidate_adapter: "Cellular".to_string(),
        score_delta: 20.0,
        hold_duration_reached: Instant::now(),
        reason: "Holding mid-match".to_string(),
    });

    // Sudden carrier drop on active Wi-Fi
    daemon.set_link_carrier("Wi-Fi", false);
    daemon.set_link_carrier("Ethernet", true);

    let mut scores = HashMap::new();
    scores.insert("Wi-Fi".to_string(), 0);
    scores.insert("Ethernet".to_string(), 80);

    let failover = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(failover.is_some());
    assert!(daemon.pending_deferred_switch.is_none(), "Emergency failover must clear stale deferred switches");
}

// ============================================================================
// Engine Coordinator Async Integration Tests
// ============================================================================

#[tokio::test]
async fn test_f9_f10_route_optimizer_engine_threadsafe_integration() {
    let engine = RouteOptimizerEngine::get_or_init();

    // Verify session state toggles
    engine.set_gaming_session(true).await;
    assert!(engine.is_gaming_session_active().await);

    engine.set_gaming_session(false).await;
    assert!(!engine.is_gaming_session_active().await);

    // Active adapter query (starts empty until discovered or switched; updates on manual switch)
    let _initial = engine.get_active_adapter().await;
    engine
        .notify_manual_switch("Ethernet", "Integration test switch".to_string())
        .await;
    assert_eq!(engine.get_active_adapter().await, "Ethernet");

    // Pending deferred switch query when idle
    let deferred = engine.get_pending_deferred_switch().await;
    assert!(deferred.is_none());

    // Session ended notification when idle returns None safely
    let ended = engine.notify_session_ended().await;
    assert!(ended.is_none());
}
