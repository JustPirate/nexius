//! Empirical Challenger Stress Tests for Milestone 4 (Watchdog & Fail-Safe State Machine)
//!
//! Author: challenger_m4_1
//! Objectives:
//! 1. Verify lease duration 0 represents infinite lease (never trips on deadline).
//! 2. Verify lease duration > 0 trips immediately at or past lease_deadline.
//! 3. Verify exactly 3 missed 5.0s intervals (>= 15.0s) trips the watchdog into emergency flush.
//! 4. Verify heartbeat pulses reset the missed heartbeat counter and prevent trip.
//! 5. Verify idempotent emergency unlock across state machine, coordinator, and HAL.
//! 6. Verify cross-engine side effects: execute_emergency_flush clears firewall rules,
//!    restores route metrics, re-arms auto-routing on RouteOptimizerEngine, and
//!    resets telemetry probing cadence to 2.0s idle on TelemetryEngine.
//! 7. Verify concurrent safety, re-arm after trip, and anti-cheat invariants.

use std::time::{Duration, Instant};

use tokio::sync::Mutex;
use tokio::task::JoinSet;

use nexus_net_lib::commands::firewall::{emergency_unlock, pulse_heartbeat, set_gaming_lockdown};
use nexus_net_lib::engine::route_optimizer::RouteOptimizerEngine;
use nexus_net_lib::engine::telemetry::TelemetryEngine;
use nexus_net_lib::engine::watchdog::{WatchdogEngine, WatchdogStateMachine};
use nexus_net_lib::hal::{get_firewall_manager, get_network_manager};

static GLOBAL_TEST_COORDINATION_LOCK: Mutex<()> = Mutex::const_new(());

// ============================================================================
// 1. Requirement 1: Lease Duration 0 (Infinite Lease)
// ============================================================================

#[test]
fn test_empirical_infinite_lease_endurance() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();

    // Arm with duration 0 (infinite lease)
    wd.arm(t0, 0);
    assert!(wd.is_armed, "Watchdog must be armed");
    assert!(
        wd.lease_deadline.is_none(),
        "Lease deadline must be None for duration 0"
    );
    assert_eq!(wd.missed_heartbeats, 0);
    assert!(!wd.emergency_flushed);

    // Simulate 10,000 heartbeat intervals of 4.0s (total 40,000s = ~11.1 hours)
    let mut current_time = t0;
    for step in 1..=10_000 {
        current_time += Duration::from_secs(4);
        wd.heartbeat_pulse(current_time);

        let tripped = wd.tick_check(current_time);
        assert!(
            !tripped,
            "Infinite lease must never trip while heartbeats are pulsed (failed at step {})",
            step
        );
        assert!(wd.is_armed);
        assert!(!wd.emergency_flushed);
        assert_eq!(wd.missed_heartbeats, 0);
    }

    // Now test safety invariant: infinite lease does NOT disable heartbeat watchdog!
    // Advance 14.99s without pulse -> no trip
    assert!(!wd.tick_check(current_time + Duration::from_millis(14_990)));
    assert_eq!(wd.missed_heartbeats, 2);

    // Advance to >= 15.0s without pulse -> MUST trip!
    let trip = wd.tick_check(current_time + Duration::from_secs(15));
    assert!(
        trip,
        "Watchdog with infinite lease MUST trip when heartbeats stop for 15s"
    );
    assert!(wd.emergency_flushed);
    assert!(!wd.is_armed);
}

// ============================================================================
// 2. Requirement 2: Lease Duration > 0 Expiration Boundary
// ============================================================================

#[test]
fn test_empirical_finite_lease_strict_boundary() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    let lease_duration_secs = 60;

    wd.arm(t0, lease_duration_secs);
    assert!(wd.is_armed);
    assert_eq!(
        wd.lease_deadline,
        Some(t0 + Duration::from_secs(lease_duration_secs))
    );

    // Keep heartbeats fresh at 10s, 20s, 30s, 40s, 50s
    for s in [10, 20, 30, 40, 50] {
        let t = t0 + Duration::from_secs(s);
        wd.heartbeat_pulse(t);
        assert!(!wd.tick_check(t));
        assert!(wd.is_armed);
    }

    // Right before deadline: 59s 999ms -> NOT tripped
    let just_before = t0 + Duration::from_millis(59_999);
    wd.heartbeat_pulse(just_before);
    assert!(
        !wd.tick_check(just_before),
        "Must not trip before deadline is reached"
    );

    // At exact deadline: 60s 0ms -> TRIPPED!
    let at_deadline = t0 + Duration::from_secs(60);
    let tripped = wd.tick_check(at_deadline);
    assert!(
        tripped,
        "Watchdog must trip immediately at exact lease_deadline"
    );
    assert!(!wd.is_armed, "Must disarm after tripping");
    assert!(wd.emergency_flushed, "Must mark emergency_flushed");

    // After trip: subsequent checks return false (single-event trip)
    let after_deadline = t0 + Duration::from_secs(65);
    assert!(
        !wd.tick_check(after_deadline),
        "Subsequent tick checks must return false"
    );
}

#[test]
fn test_empirical_pulse_cannot_bypass_lease_deadline() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 30); // 30s lease

    // Continuously pulse every 1 second through 30 seconds
    for s in 1..=30 {
        let now = t0 + Duration::from_secs(s);
        wd.heartbeat_pulse(now);

        if s < 30 {
            assert!(!wd.tick_check(now), "Tick check at {}s should not trip", s);
        } else {
            // At s = 30, lease deadline reached. Even though pulse was just received at s=30!
            let tripped = wd.tick_check(now);
            assert!(
                tripped,
                "Heartbeat pulse must NOT bypass lease deadline expiration"
            );
            assert!(wd.emergency_flushed);
            assert!(!wd.is_armed);
        }
    }
}

// ============================================================================
// 3. Requirement 3: Exactly 3 Missed Heartbeats (>= 15.0s)
// ============================================================================

#[test]
fn test_empirical_missed_heartbeat_counter_and_trip_threshold() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 3600); // 1-hour lease

    // Initial state after arming
    assert_eq!(wd.missed_heartbeats, 0);

    // 0.0s to 4.999s: 0 missed heartbeats
    assert!(!wd.tick_check(t0 + Duration::from_millis(4_999)));
    assert_eq!(wd.missed_heartbeats, 0);

    // 5.000s: exactly 1 missed heartbeat
    assert!(!wd.tick_check(t0 + Duration::from_millis(5_000)));
    assert_eq!(wd.missed_heartbeats, 1);

    // 9.999s: still 1 missed heartbeat
    assert!(!wd.tick_check(t0 + Duration::from_millis(9_999)));
    assert_eq!(wd.missed_heartbeats, 1);

    // 10.000s: exactly 2 missed heartbeats
    assert!(!wd.tick_check(t0 + Duration::from_millis(10_000)));
    assert_eq!(wd.missed_heartbeats, 2);

    // 14.999s: 2 missed heartbeats, sub-threshold
    assert!(!wd.tick_check(t0 + Duration::from_millis(14_999)));
    assert_eq!(wd.missed_heartbeats, 2);

    // 15.000s: 3 missed heartbeats (>= 15s) -> TRIPPED!
    let tripped = wd.tick_check(t0 + Duration::from_millis(15_000));
    assert!(
        tripped,
        "Watchdog must trip at exactly 15.000s (3 missed 5s heartbeats)"
    );
    assert!(wd.emergency_flushed);
    assert!(!wd.is_armed);
}

// ============================================================================
// 4. Requirement 4: Heartbeat Pulse Resets Missed Counter
// ============================================================================

#[test]
fn test_empirical_heartbeat_pulse_resets_and_extends_liveness() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 3600); // 1-hour lease

    let mut t = t0;

    // Run 50 cycles of waiting 14 seconds (almost tripping) then pulsing
    for cycle in 1..=50 {
        t += Duration::from_secs(14);
        assert!(!wd.tick_check(t));
        assert_eq!(
            wd.missed_heartbeats, 2,
            "Cycle {} should have 2 missed heartbeats before pulse",
            cycle
        );

        // Pulse arrives just in time!
        wd.heartbeat_pulse(t);
        assert_eq!(
            wd.missed_heartbeats, 0,
            "Cycle {} pulse must reset missed heartbeats to 0",
            cycle
        );

        // Check tick immediately after pulse
        assert!(!wd.tick_check(t));
        assert_eq!(wd.missed_heartbeats, 0);
    }

    // Now let it genuinely time out: advance 15.0s past last pulse
    t += Duration::from_secs(15);
    let tripped = wd.tick_check(t);
    assert!(
        tripped,
        "Watchdog must trip once heartbeats genuinely stop for 15s"
    );
    assert!(wd.emergency_flushed);
}

#[test]
fn test_empirical_rapid_heartbeat_pulses_stress() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 100);

    // Rapidly send 5,000 pulses with sub-millisecond deltas
    let mut current = t0;
    for _ in 0..5000 {
        current += Duration::from_micros(100);
        wd.heartbeat_pulse(current);
        assert_eq!(wd.missed_heartbeats, 0);
    }

    assert!(wd.is_armed);
    assert!(!wd.emergency_flushed);
    assert!(!wd.tick_check(current));
}

#[test]
fn test_empirical_pulse_when_disarmed_or_flushed_is_noop() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();

    // Pulse when not armed -> no-op
    wd.heartbeat_pulse(t0);
    assert!(!wd.is_armed);
    assert_eq!(wd.missed_heartbeats, 0);

    // Arm and trip
    wd.arm(t0, 10);
    wd.emergency_unlock();
    assert!(wd.emergency_flushed);
    assert!(!wd.is_armed);

    // Pulse when emergency flushed -> remains flushed and disarmed
    wd.heartbeat_pulse(t0 + Duration::from_secs(1));
    assert!(wd.emergency_flushed);
    assert!(!wd.is_armed);
}

// ============================================================================
// 5. Requirement 5: Idempotent Emergency Unlock
// ============================================================================

#[test]
fn test_empirical_idempotent_emergency_unlock_state_machine() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();

    // Unlock on uninitialized state machine
    wd.emergency_unlock();
    assert!(!wd.is_armed);
    assert!(wd.lease_deadline.is_none());
    assert!(wd.emergency_flushed);

    // Arm it
    wd.arm(t0, 300);
    assert!(wd.is_armed);

    // Unlock 50 times in a row
    for _ in 0..50 {
        wd.emergency_unlock();
        assert!(!wd.is_armed);
        assert!(wd.lease_deadline.is_none());
        assert!(wd.emergency_flushed);
    }

    // Subsequent tick check must return false and not panic
    assert!(!wd.tick_check(t0 + Duration::from_secs(400)));
}

#[tokio::test]
async fn test_empirical_concurrent_emergency_unlock_and_flush_stress() {
    let _lock = GLOBAL_TEST_COORDINATION_LOCK.lock().await;
    let engine = WatchdogEngine::get_or_init();

    // Arm engine
    engine.arm(300);
    assert!(engine.is_armed());

    // Spawn 20 tasks calling emergency_unlock and execute_emergency_flush concurrently
    let mut tasks = JoinSet::new();
    for _ in 0..20 {
        let eng = engine.clone();
        tasks.spawn(async move {
            eng.emergency_unlock();
            eng.execute_emergency_flush().await
        });
    }

    let mut successful_flushes = 0;
    while let Some(res) = tasks.join_next().await {
        let flush_res = res
            .expect("Task join should not panic")
            .expect("execute_emergency_flush should return Ok");
        assert!(flush_res.success);
        assert!(flush_res.cleared);
        successful_flushes += 1;
    }

    assert_eq!(successful_flushes, 20);
    assert!(!engine.is_armed());
    assert!(engine.is_emergency_flushed());
}

// ============================================================================
// 6. Requirement 6: Cross-Engine Side Effects
// ============================================================================

#[tokio::test]
async fn test_empirical_cross_engine_emergency_flush_all_four_side_effects() {
    let _lock = GLOBAL_TEST_COORDINATION_LOCK.lock().await;
    let engine = WatchdogEngine::get_or_init();
    let opt = RouteOptimizerEngine::get_or_init();
    let te = TelemetryEngine::get_or_init();
    let fw = get_firewall_manager();
    let net = get_network_manager();

    // STEP 1: Put all four systems into "Active Lockdown / Non-Default" states
    // A. RouteOptimizer: disable auto-routing
    opt.set_auto_routing(false);
    assert!(
        !opt.is_auto_routing(),
        "Setup failed: auto-routing must be disabled"
    );

    // B. TelemetryEngine: activate high-cadence gaming session (1.0s)
    te.set_gaming_session(true);
    assert!(
        te.is_gaming_session(),
        "Setup failed: gaming session must be active"
    );

    // C. FirewallManager: apply lockdown rules
    let apps = vec!["Overwatch.exe".to_string(), "Discord.exe".to_string()];
    let rules_installed = fw
        .apply_lockdown(Some("eth0"), &apps)
        .await
        .expect("Lockdown application must succeed");
    assert!(rules_installed >= 6);
    assert!(
        fw.is_lockdown_active().await,
        "Setup failed: lockdown must be active"
    );

    // D. NetworkManager: mutate a metric to test restoration
    let _ = net.set_interface_metric("eth0", 99).await;

    // STEP 2: Trigger execute_emergency_flush
    let result = engine
        .execute_emergency_flush()
        .await
        .expect("Emergency flush must succeed");

    // STEP 3: Verify ALL FOUR subsystems were restored
    // 1. Firewall rules cleared
    assert!(
        !fw.is_lockdown_active().await,
        "Side effect 1 failed: Firewall lockdown must be deactivated"
    );

    // 2. Route metrics restored
    assert!(
        result.metrics_restored,
        "Side effect 2 failed: NetworkManager default metrics must be restored"
    );

    // 3. RouteOptimizerEngine auto-routing re-armed
    assert!(
        opt.is_auto_routing(),
        "Side effect 3 failed: RouteOptimizer auto-routing must be re-armed to true"
    );

    // 4. TelemetryEngine probing cadence reset to idle (2.0s)
    assert!(
        !te.is_gaming_session(),
        "Side effect 4 failed: TelemetryEngine gaming session must be false (reset to idle)"
    );

    // Overall contract guarantees
    assert!(result.success, "Result success must be true");
    assert!(result.cleared, "Result cleared must be true");
    assert!(result.rules_flushed >= 4, "Must report flushed rules count");
}

// ============================================================================
// 7. Re-Arm After Trip & IPC Integration
// ============================================================================

#[test]
fn test_empirical_rearm_after_trip() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();

    // 1. Arm and trip via timeout
    wd.arm(t0, 10);
    assert!(wd.tick_check(t0 + Duration::from_secs(10)));
    assert!(wd.emergency_flushed);
    assert!(!wd.is_armed);

    // 2. Re-arm with new lease
    let t1 = t0 + Duration::from_secs(20);
    wd.arm(t1, 60);

    // 3. Verify complete reset of state
    assert!(wd.is_armed, "Must be armed after re-arm");
    assert!(
        !wd.emergency_flushed,
        "emergency_flushed must reset to false upon re-arm"
    );
    assert_eq!(
        wd.missed_heartbeats, 0,
        "missed_heartbeats must reset to 0 upon re-arm"
    );
    assert_eq!(wd.lease_deadline, Some(t1 + Duration::from_secs(60)));

    // 4. Verify normal pulse and tick behavior in new session
    wd.heartbeat_pulse(t1 + Duration::from_secs(5));
    assert!(!wd.tick_check(t1 + Duration::from_secs(5)));
    assert_eq!(wd.missed_heartbeats, 0);
}

#[tokio::test]
async fn test_empirical_ipc_infinite_lease_and_lifecycle() {
    let _lock = GLOBAL_TEST_COORDINATION_LOCK.lock().await;

    // 1. Activate lockdown via IPC with lease_minutes = 0 (infinite lease)
    let res = set_gaming_lockdown(
        Some(true),
        None,
        Some(vec!["game.exe".to_string()]),
        Some(0), // timeout_minutes = 0 -> infinite lease
        None,
    )
    .await
    .expect("set_gaming_lockdown with lease 0 must succeed");

    assert!(res.active);
    assert_eq!(
        res.watchdog_lease_seconds, 0,
        "Watchdog lease seconds must be 0"
    );
    let wd = WatchdogEngine::get_or_init();
    assert!(wd.is_armed(), "Watchdog must be armed");

    // 2. Pulse heartbeat multiple times
    for _ in 0..5 {
        let pulse_ok = pulse_heartbeat().await.expect("Pulse must succeed");
        assert!(pulse_ok);
    }
    assert!(wd.is_armed());

    // 3. Emergency unlock via IPC
    let unlock_res = emergency_unlock().await.expect("Unlock must succeed");
    assert!(unlock_res.success);
    assert!(unlock_res.cleared);
    assert!(unlock_res.metrics_restored);
    assert!(!wd.is_armed());
    assert!(wd.is_emergency_flushed());
}

// ============================================================================
// 8. Security Invariants (Anti-Cheat Compliance)
// ============================================================================

#[test]
fn test_empirical_anti_cheat_static_analysis_invariants() {
    // Read source code of src-tauri/src to ensure no unauthorized process injection APIs exist
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");

    // Helper to recursively collect rs files
    fn check_dir(dir: &std::path::Path) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    check_dir(&path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let content = std::fs::read_to_string(&path)
                        .unwrap_or_else(|_| panic!("Failed to read {:?}", path));
                    // Check forbidden Anti-Cheat violation tokens
                    assert!(
                        !content.contains("PROCESS_VM_WRITE"),
                        "Forbidden API PROCESS_VM_WRITE found in {:?}",
                        path
                    );
                    assert!(
                        !content.contains("VirtualAllocEx"),
                        "Forbidden API VirtualAllocEx found in {:?}",
                        path
                    );
                    assert!(
                        !content.contains("CreateRemoteThread"),
                        "Forbidden API CreateRemoteThread found in {:?}",
                        path
                    );
                    assert!(
                        !content.contains("SetWindowsHookEx"),
                        "Forbidden API SetWindowsHookEx found in {:?}",
                        path
                    );
                }
            }
        }
    }

    check_dir(&src_dir);
}
