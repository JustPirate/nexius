//! Empirical Challenger Stress Tests for Milestone 4 Iteration 2
//!
//! Focus: Watchdog emergency flush under rapid pulse and arm/disarm transitions.
//!
//! Objectives:
//! 1. High-frequency pulse and arm/disarm transition cycles (5,000 sequential cycles).
//! 2. Multi-threaded race stress: concurrent pulses, arm/disarm, and emergency flush invocations.
//! 3. Cross-engine emergency flush state normalization during active high-concurrency pulse storms.
//! 4. State machine idempotent recovery and re-arm verification after emergency flush.
//! 5. Verification that rapid pulses never inadvertently trip or deadlock the engine.

use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::task::JoinSet;

use nexus_net_lib::commands::firewall::{emergency_unlock, pulse_heartbeat, set_gaming_lockdown};
use nexus_net_lib::engine::route_optimizer::RouteOptimizerEngine;
use nexus_net_lib::engine::telemetry::TelemetryEngine;
use nexus_net_lib::engine::watchdog::{WatchdogEngine, WatchdogStateMachine};

static SINGLETON_TEST_MUTEX: Mutex<()> = Mutex::const_new(());

// ============================================================================
// 1. High-Frequency Sequential State Machine Transitions
// ============================================================================

#[test]
fn test_rapid_pulse_and_arm_disarm_sequential_cycles() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    let mut current_time = t0;

    // Execute 5,000 rapid state transition sequences
    for i in 0..5000 {
        // Step 1: Arm with 30s lease
        wd.arm(current_time, 30);
        assert!(wd.is_armed, "Failed to arm at cycle {i}");
        assert!(!wd.emergency_flushed);
        assert_eq!(wd.missed_heartbeats, 0);

        // Step 2: Rapid heartbeat pulses
        current_time += Duration::from_millis(50);
        wd.heartbeat_pulse(current_time);
        current_time += Duration::from_millis(50);
        wd.heartbeat_pulse(current_time);
        assert!(!wd.tick_check(current_time));

        // Step 3: Disarm
        wd.disarm();
        assert!(!wd.is_armed, "Failed to disarm at cycle {i}");
        assert!(wd.lease_deadline.is_none());

        // Step 4: Pulse while disarmed should be safe no-op
        wd.heartbeat_pulse(current_time);
        assert!(!wd.is_armed);

        // Step 5: Arm with infinite lease (0)
        wd.arm(current_time, 0);
        assert!(wd.is_armed);
        assert!(wd.lease_deadline.is_none());

        // Step 6: Emergency unlock
        wd.emergency_unlock();
        assert!(!wd.is_armed);
        assert!(wd.emergency_flushed);
        assert!(wd.lease_deadline.is_none());

        // Advance simulated time slightly
        current_time += Duration::from_millis(100);
    }
}

// ============================================================================
// 2. High-Frequency WatchdogEngine Rapid Arm/Disarm/Pulse Cycles
// ============================================================================

#[tokio::test]
async fn test_watchdog_engine_rapid_sequential_transitions() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = WatchdogEngine::get_or_init();

    for i in 0..1000 {
        // Arm
        engine.arm(60);
        assert!(engine.is_armed(), "Cycle {i}: Must be armed");

        // Multiple rapid pulses
        for _ in 0..5 {
            engine.heartbeat_pulse();
        }
        assert!(
            engine.is_armed(),
            "Cycle {i}: Must remain armed after pulses"
        );

        // Disarm
        engine.disarm();
        assert!(!engine.is_armed(), "Cycle {i}: Must be disarmed");

        // Emergency unlock
        engine.emergency_unlock();
        assert!(!engine.is_armed());
        assert!(engine.is_emergency_flushed());
    }
}

// ============================================================================
// 3. Multi-Threaded Concurrent Pulse, Arm, Disarm, and Emergency Flush Stress
// ============================================================================

#[tokio::test]
async fn test_multithreaded_concurrent_pulse_and_emergency_flush_stress() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = WatchdogEngine::get_or_init();

    // Start armed
    engine.arm(600);

    let mut tasks = JoinSet::new();

    // Spawn 4 tasks rapidly sending heartbeat pulses
    for _ in 0..4 {
        let eng = engine.clone();
        tasks.spawn(async move {
            for _ in 0..500 {
                eng.heartbeat_pulse();
                tokio::task::yield_now().await;
            }
        });
    }

    // Spawn 2 tasks toggling arm and disarm
    for _ in 0..2 {
        let eng = engine.clone();
        tasks.spawn(async move {
            for _ in 0..200 {
                eng.arm(300);
                tokio::task::yield_now().await;
                eng.disarm();
                tokio::task::yield_now().await;
            }
        });
    }

    // Spawn 2 tasks invoking emergency_unlock
    for _ in 0..2 {
        let eng = engine.clone();
        tasks.spawn(async move {
            for _ in 0..100 {
                eng.emergency_unlock();
                tokio::task::yield_now().await;
            }
        });
    }

    // Spawn 2 tasks executing full async emergency flush
    for _ in 0..2 {
        let eng = engine.clone();
        tasks.spawn(async move {
            for _ in 0..20 {
                let res = eng.execute_emergency_flush().await;
                assert!(res.is_ok(), "Emergency flush execution failed under race");
                tokio::task::yield_now().await;
            }
        });
    }

    // Await all tasks; ensure 0 panics and 0 deadlocks
    while let Some(res) = tasks.join_next().await {
        assert!(res.is_ok(), "Concurrent watchdog task panicked");
    }

    // Engine must still be functional after massive race stress
    engine.disarm();
    assert!(!engine.is_armed());

    // Clean re-arm must succeed
    engine.arm(120);
    assert!(engine.is_armed());
    engine.emergency_unlock();
    assert!(!engine.is_armed());
    assert!(engine.is_emergency_flushed());
}

// ============================================================================
// 4. Emergency Flush Cross-Engine Invariant Verification During Pulse Storm
// ============================================================================

#[tokio::test]
async fn test_emergency_flush_cross_engine_invariants_during_pulse_storm() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = WatchdogEngine::get_or_init();
    let opt = RouteOptimizerEngine::get_or_init();
    let te = TelemetryEngine::get_or_init();

    // 1. Establish gaming lockdown state
    opt.set_auto_routing(false);
    assert!(!opt.is_auto_routing());
    te.set_gaming_session(true);
    assert!(te.is_gaming_session());
    engine.arm(300);
    assert!(engine.is_armed());

    // 2. Launch background storm of concurrent pulses
    let stop_pulse = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut storm_tasks = JoinSet::new();

    for _ in 0..8 {
        let eng = engine.clone();
        let stop = stop_pulse.clone();
        storm_tasks.spawn(async move {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                eng.heartbeat_pulse();
                tokio::task::yield_now().await;
            }
        });
    }

    // 3. Trigger execute_emergency_flush() amidst the storm
    let res = engine
        .execute_emergency_flush()
        .await
        .expect("Emergency flush must succeed amidst pulse storm");

    assert!(res.success, "Flush result must be success");
    assert!(res.cleared, "Firewall rules must be cleared");

    // Stop pulse storm
    stop_pulse.store(true, std::sync::atomic::Ordering::Relaxed);
    while let Some(join_res) = storm_tasks.join_next().await {
        assert!(join_res.is_ok());
    }

    // 4. Invariant checks: All 4 cross-engine actions MUST be intact
    assert!(
        opt.is_auto_routing(),
        "Auto-routing MUST be re-armed after emergency flush"
    );
    assert!(
        !te.is_gaming_session(),
        "Telemetry probing cadence MUST be reset to idle (gaming_session = false)"
    );
    assert!(
        !engine.is_armed(),
        "Watchdog MUST be disarmed after emergency flush"
    );
    assert!(
        engine.is_emergency_flushed(),
        "Watchdog MUST be marked emergency_flushed"
    );
}

// ============================================================================
// 5. IPC Rapid Pulse & Lockdown Arm/Disarm Integration Stress
// ============================================================================

#[tokio::test]
async fn test_ipc_commands_rapid_pulse_and_lockdown_transitions() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let _opt = RouteOptimizerEngine::get_or_init();
    let _te = TelemetryEngine::get_or_init();

    #[cfg(target_os = "linux")]
    if !nexus_net_lib::hal::linux::LinuxNetworkManager::has_net_admin_capability() {
        assert!(set_gaming_lockdown(
            Some(true),
            None,
            Some(vec!["game.exe".to_string(), "launcher.exe".to_string()]),
            Some(10),
            None,
        )
        .await
        .is_err());

        let unshare_ok = std::process::Command::new("unshare")
            .args(["-r", "-n", "true"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        let nft_ok = std::process::Command::new("nft")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if unshare_ok && nft_ok {
            let exe = std::env::current_exe().unwrap();
            let out = std::process::Command::new("unshare")
                .args([
                    "-r",
                    "-n",
                    "bash",
                    "-c",
                    "ip link set lo up && exec \"$@\"",
                    "--",
                ])
                .arg(&exe)
                .arg("test_ipc_commands_rapid_pulse_and_lockdown_transitions")
                .arg("--exact")
                .arg("--nocapture")
                .env("NEXUS_IN_UNSHARE", "1")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "unshare rapid lockdown transition subtest failed:\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        return;
    }

    // Perform 20 sequential IPC lockdown cycles with rapid pulses inside unshare -r -n
    for i in 0..20 {
        let res = set_gaming_lockdown(
            Some(true),
            None,
            Some(vec!["game.exe".to_string(), "launcher.exe".to_string()]),
            Some(10),
            None,
        )
        .await
        .expect("IPC set_gaming_lockdown arm must succeed");

        assert_eq!(res.status, "active", "Cycle {i}: status must be active");
        assert!(res.active);
        assert_eq!(res.watchdog_lease_seconds, 600);
        assert!(res.firewall_rules_count >= 8);

        for _ in 0..5 {
            let p = pulse_heartbeat().await.expect("IPC pulse must succeed");
            assert!(p);
        }

        let unlock = emergency_unlock()
            .await
            .expect("IPC emergency_unlock must succeed");
        assert!(unlock.success);
        assert!(unlock.cleared);

        let disarm = set_gaming_lockdown(Some(false), None, None, None, None)
            .await
            .expect("IPC set_gaming_lockdown disarm must succeed");
        assert_eq!(disarm.status, "inactive");
        assert!(!disarm.active);
        assert_eq!(disarm.firewall_rules_count, 0);
    }
}
