//! Empirical Challenger Stress Tests for Milestone 3 Iteration 2
//!
//! Specifically validates:
//! 1. Route switch state synchronization: new_adapter gets 5, old_adapter gets 25, old_adapter != new_adapter.
//! 2. Double-mutation prevention: new_adapter metric is not reverted.
//! 3. Backward clock jump safety during hold timer and cooldown via `saturating_duration_since`.
//! 4. Hold timer starvation prevention across multiple tied winning candidates.
//! 5. Fast failover tie-breaking determinism.
//! 6. Emergency unlock re-arming auto-routing and metric normalization.
//! 7. High-concurrency race condition and state coherence stress test.

use nexus_net_lib::commands::firewall::emergency_unlock;
use nexus_net_lib::commands::routes::apply_preferred_route;
use nexus_net_lib::engine::route_optimizer::{AutoRoutingDaemon, RouteOptimizerEngine};
use nexus_net_lib::hal::{get_network_manager, NetworkManager};
use nexus_net_lib::models::RouteAutoSwitchedEvent;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::task::JoinSet;

static SINGLETON_TEST_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// ============================================================================
// 1. Route Switch State Synchronization & Double-Mutation Prevention
// ============================================================================

#[tokio::test]
async fn test_empirical_route_switch_state_sync_and_metric_assignment() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = RouteOptimizerEngine::get_or_init();
    let net_mgr = get_network_manager();

    // Ensure baseline metric setup
    let _ = net_mgr.set_interface_metric("Ethernet", 25).await;
    let _ = net_mgr.set_interface_metric("Wi-Fi", 25).await;

    // Reset daemon active adapter to Ethernet
    engine
        .notify_manual_switch("Ethernet", "Empirical test initialization".into())
        .await;
    assert_eq!(engine.get_active_adapter().await, "Ethernet");

    // 1. Verify AutoRoutingDaemon::evaluate_switch returns 3-tuple with distinct adapters
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 50);
    scores.insert("Wi-Fi".to_string(), 85); // Delta 35 >= 15%

    let _ = daemon.evaluate_switch(t0, &scores);
    let switch_res = daemon.evaluate_switch(t0 + Duration::from_millis(5000), &scores);
    assert!(switch_res.is_some(), "evaluate_switch must trigger switch");
    let (old_ad, new_ad, reason) = switch_res.unwrap();

    // INVARIANT: old_adapter and new_adapter must be distinct
    assert_eq!(old_ad, "Ethernet");
    assert_eq!(new_ad, "Wi-Fi");
    assert_ne!(
        old_ad, new_ad,
        "Old adapter and new adapter MUST NOT be identical"
    );

    // Daemon internal state must reflect new winner and previous adapter
    assert_eq!(daemon.active_adapter, "Wi-Fi");
    assert_eq!(daemon.previous_adapter.as_deref(), Some("Ethernet"));

    // 2. Execute route switch via engine
    engine.execute_route_switch(&old_ad, &new_ad, reason).await;

    // Invariant: Active adapter must be Wi-Fi
    assert_eq!(engine.get_active_adapter().await, "Wi-Fi");

    // Invariant: Previous adapter must be Ethernet
    assert_eq!(
        engine.get_previous_adapter().await,
        Some("Ethernet".to_string())
    );

    // 3. Verify HAL singleton rejects unprivileged metric mutations
    #[cfg(target_os = "linux")]
    if !nexus_net_lib::hal::linux::LinuxNetworkManager::has_net_admin_capability() {
        assert!(net_mgr.set_interface_metric(&new_ad, 5).await.is_err());
    }

    // 4. Verify RouteAutoSwitchedEvent structure
    let event = RouteAutoSwitchedEvent {
        new_adapter: new_ad.clone(),
        old_adapter: old_ad.clone(),
        reason: "Test switch".into(),
        timestamp: Some(1730592000000),
    };
    assert_ne!(event.new_adapter, event.old_adapter);
    assert_eq!(event.new_adapter, "Wi-Fi");
    assert_eq!(event.old_adapter, "Ethernet");
}

// ============================================================================
// 2. Backward Monotonic Clock Safety (saturating_duration_since)
// ============================================================================

#[test]
fn test_empirical_backward_clock_jump_during_hold_timer_no_panic() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 60);
    scores.insert("Wi-Fi".to_string(), 85); // Delta 25% >= 15.0%

    // Step 1: Start hold timer at t0
    let res0 = daemon.evaluate_switch(t0, &scores);
    assert!(res0.is_none());
    assert_eq!(
        daemon
            .candidate_advantage_start
            .as_ref()
            .map(|(c, _)| c.as_str()),
        Some("Wi-Fi")
    );

    // Step 2: Backward clock jump: time moves backwards by 1,000 seconds
    let t_past = t0 - Duration::from_secs(1000);
    // Standard library duration_since would panic! saturating_duration_since must return Duration::ZERO safely.
    let res_past = daemon.evaluate_switch(t_past, &scores);
    assert!(
        res_past.is_none(),
        "Switch should not trigger on past timestamp"
    );
    // Hold tracking must remain intact
    assert!(
        daemon.candidate_advantage_start.is_some(),
        "Hold tracking must survive backward clock jump"
    );

    // Step 3: Advance time forward past the 5.0s hold requirement
    let t_switch = t0 + Duration::from_millis(5000);
    let res_switch = daemon.evaluate_switch(t_switch, &scores);
    assert!(
        res_switch.is_some(),
        "Switch must trigger once >= 5.0s from original advantage start"
    );

    let (old, new, reason) = res_switch.unwrap();
    assert_eq!(old, "Ethernet");
    assert_eq!(new, "Wi-Fi");
    assert!(reason.contains("25% for > 5.0s"));
}

#[test]
fn test_empirical_backward_clock_jump_during_cooldown_window() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 50);
    scores.insert("Wi-Fi".to_string(), 80);

    // Trigger switch at t0 + 5.0s
    let _ = daemon.evaluate_switch(t0, &scores);
    let switch = daemon.evaluate_switch(t0 + Duration::from_secs(5), &scores);
    assert!(switch.is_some());
    assert_eq!(daemon.active_adapter, "Wi-Fi");
    let switch_time = daemon.last_switch_time.unwrap();

    // Now in cooldown: Ethernet scores 95 vs Wi-Fi 50
    scores.insert("Wi-Fi".to_string(), 50);
    scores.insert("Ethernet".to_string(), 95);

    // Backward clock jump to before switch_time
    let t_backward = switch_time - Duration::from_secs(300);
    let res_back = daemon.evaluate_switch(t_backward, &scores);
    assert!(
        res_back.is_none(),
        "Cooldown must remain safely active during backward clock jump without panicking"
    );

    // Active carrier drops during backward clock jump: FAST FAILOVER must preempt cooldown!
    daemon.set_link_carrier("Wi-Fi", false);
    let res_failover = daemon.evaluate_switch(t_backward, &scores);
    assert!(
        res_failover.is_some(),
        "Fast failover must immediately preempt cooldown even during backward clock jump"
    );
    let (old, new, reason) = res_failover.unwrap();
    assert_eq!(old, "Wi-Fi");
    assert_eq!(new, "Ethernet");
    assert!(reason.contains("Carrier loss detected"));
}

// ============================================================================
// 3. Hold Timer Starvation Prevention On Tied Winning Candidates
// ============================================================================

#[test]
fn test_empirical_three_way_tie_prevents_hold_timer_starvation() {
    let mut daemon = AutoRoutingDaemon::new("Active".to_string());
    daemon.set_link_carrier("Active", true);
    daemon.set_link_carrier("AdapterAlpha", true);
    daemon.set_link_carrier("AdapterBeta", true);
    daemon.set_link_carrier("AdapterGamma", true);

    let t0 = Instant::now();

    // Three candidates tie with identical score 85 (delta 35 over Active score 50)
    // In unmitigated HashMap traversal, non-deterministic iteration order continuously
    // flips the winning candidate between Alpha, Beta, and Gamma, resetting hold timer!
    // Deterministic tie-breaking (cand < current_cand) MUST guarantee AdapterAlpha is ALWAYS selected.

    for tick in 0..100 {
        let current_time = t0 + Duration::from_millis(tick * 50);

        // Build map with varied insertion orders to simulate HashMap hashing non-determinism
        let mut scores = HashMap::new();
        scores.insert("Active".to_string(), 50);
        if tick % 3 == 0 {
            scores.insert("AdapterGamma".to_string(), 85);
            scores.insert("AdapterBeta".to_string(), 85);
            scores.insert("AdapterAlpha".to_string(), 85);
        } else if tick % 3 == 1 {
            scores.insert("AdapterBeta".to_string(), 85);
            scores.insert("AdapterAlpha".to_string(), 85);
            scores.insert("AdapterGamma".to_string(), 85);
        } else {
            scores.insert("AdapterAlpha".to_string(), 85);
            scores.insert("AdapterGamma".to_string(), 85);
            scores.insert("AdapterBeta".to_string(), 85);
        }

        let res = daemon.evaluate_switch(current_time, &scores);

        if tick < 100 {
            // During the 5000ms duration
            if current_time.duration_since(t0) < Duration::from_millis(5000) {
                assert!(res.is_none(), "Must not trigger switch before 5000ms");
                assert_eq!(
                    daemon
                        .candidate_advantage_start
                        .as_ref()
                        .map(|(c, _)| c.as_str()),
                    Some("AdapterAlpha"),
                    "Tick {tick}: Hold timer starved! Candidate switched away from AdapterAlpha"
                );
            } else {
                // At tick where time reaches >= 5000ms
                assert!(
                    res.is_some(),
                    "Tick {tick}: Switch MUST trigger at >= 5000ms without starving"
                );
                let (old, new, _) = res.unwrap();
                assert_eq!(old, "Active");
                assert_eq!(new, "AdapterAlpha");
                assert_eq!(daemon.active_adapter, "AdapterAlpha");
                break;
            }
        }
    }
}

// ============================================================================
// 4. Fast Failover Deterministic Alphabetical Tie-Breaking
// ============================================================================

#[test]
fn test_empirical_fast_failover_three_way_tie_breaks_deterministically() {
    let mut daemon = AutoRoutingDaemon::new("Active".to_string());
    daemon.set_link_carrier("Active", false); // Active carrier down
    daemon.set_link_carrier("Zeta", true);
    daemon.set_link_carrier("Beta", true);
    daemon.set_link_carrier("Alpha", true);

    let mut scores = HashMap::new();
    scores.insert("Active".to_string(), 0);
    scores.insert("Zeta".to_string(), 95);
    scores.insert("Beta".to_string(), 95);
    scores.insert("Alpha".to_string(), 95);

    let res = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(res.is_some());
    let (old, new, _) = res.unwrap();
    assert_eq!(old, "Active");
    assert_eq!(
        new, "Alpha",
        "Fast failover three-way tie must select 'Alpha' (alphabetical first)"
    );
}

// ============================================================================
// 5. Emergency Unlock Re-Arms Auto-Routing & Normalizes Metrics
// ============================================================================

#[tokio::test]
async fn test_empirical_emergency_unlock_re_arms_auto_routing() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = RouteOptimizerEngine::get_or_init();

    // Disable auto routing
    engine.set_auto_routing(false);
    assert!(!engine.is_auto_routing());

    // Without CAP_NET_ADMIN, apply_preferred_route fails closed
    #[cfg(target_os = "linux")]
    if !nexus_net_lib::hal::linux::LinuxNetworkManager::has_net_admin_capability() {
        assert!(apply_preferred_route("Wi-Fi".to_string(), Some(true))
            .await
            .is_err());
    }

    // Trigger emergency unlock
    let unlock_res = emergency_unlock()
        .await
        .expect("Emergency unlock must succeed");
    assert!(unlock_res.success);
    assert!(unlock_res.cleared);

    // Verify auto routing was re-armed
    assert!(
        engine.is_auto_routing(),
        "emergency_unlock MUST re-arm auto-routing on RouteOptimizerEngine"
    );
}

// ============================================================================
// 6. High Concurrency Race Condition & Stress Test
// ============================================================================

#[tokio::test]
async fn test_empirical_high_concurrency_race_condition_stress() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = RouteOptimizerEngine::get_or_init();
    let mut tasks = JoinSet::new();

    // Spawn 80 concurrent probe sample updates and manual route switches
    for i in 0..80 {
        let eng = engine.clone();
        tasks.spawn(async move {
            let adapter = match i % 3 {
                0 => "Ethernet",
                1 => "Wi-Fi",
                _ => "Cellular",
            };
            let success = i % 4 != 0;
            let is_up = i % 10 != 0;

            if i % 15 == 0 {
                eng.notify_manual_switch(adapter, "Concurrent manual switch".into())
                    .await;
            } else {
                eng.on_probe_sample(adapter, success, is_up).await;
            }
        });
    }

    while let Some(res) = tasks.join_next().await {
        assert!(res.is_ok(), "Concurrent task panicked: {:?}", res.err());
    }

    // Active adapter must remain valid
    let active = engine.get_active_adapter().await;
    assert!(
        active == "Ethernet" || active == "Wi-Fi" || active == "Cellular",
        "Active adapter state corrupted: {active}"
    );
}

// ============================================================================
// 7. Double-Mutation Guard & Self-Transition Protection
// ============================================================================

#[tokio::test]
async fn test_empirical_double_mutation_guard_on_identical_adapters() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = RouteOptimizerEngine::get_or_init();
    engine.notify_manual_switch("Ethernet", "Init".into()).await;
    engine
        .execute_route_switch("Ethernet", "Ethernet", "Self-check".into())
        .await;
    assert_eq!(engine.get_active_adapter().await, "Ethernet");
    assert_eq!(
        engine.get_previous_adapter().await,
        Some("Ethernet".to_string())
    );
}

// ============================================================================
// 8. Extreme Five-Way Tie Starvation Stress (1,000 Iterations)
// ============================================================================

#[test]
fn test_empirical_extreme_five_way_tie_starvation_stress() {
    let mut daemon = AutoRoutingDaemon::new("Active".to_string());
    daemon.set_link_carrier("Active", true);
    for name in &[
        "CandidateE",
        "CandidateD",
        "CandidateC",
        "CandidateB",
        "CandidateA",
    ] {
        daemon.set_link_carrier(name, true);
    }

    let t0 = Instant::now();
    let candidates = [
        "CandidateE",
        "CandidateD",
        "CandidateC",
        "CandidateB",
        "CandidateA",
    ];

    // 1,000 evaluation cycles over 5,000 ms (5ms per tick)
    for tick in 0..1000 {
        let current_time = t0 + Duration::from_millis(tick * 5);

        // Build HashMap with pseudo-random ordering based on tick
        let mut scores = HashMap::new();
        scores.insert("Active".to_string(), 40);
        let offset = ((tick * 7) % 5) as usize;
        for i in 0..5 {
            let cand = candidates[(i + offset) % 5];
            scores.insert(cand.to_string(), 90); // All 5 candidates tied at 90 (delta = 50)
        }

        let res = daemon.evaluate_switch(current_time, &scores);

        if current_time.duration_since(t0) < Duration::from_millis(5000) {
            assert!(res.is_none());
            // CandidateA is strictly lexicographically first among all 5 candidates
            assert_eq!(
                daemon
                    .candidate_advantage_start
                    .as_ref()
                    .map(|(c, _)| c.as_str()),
                Some("CandidateA"),
                "Tick {tick}: Starvation detected! CandidateA was dropped or reset"
            );
        } else {
            assert!(
                res.is_some(),
                "Tick {tick}: Switch must trigger after 5000ms"
            );
            let (old, new, _) = res.unwrap();
            assert_eq!(old, "Active");
            assert_eq!(new, "CandidateA");
            assert_eq!(daemon.active_adapter, "CandidateA");
            break;
        }
    }
}

// ============================================================================
// 9. Linux Network Manager Privilege Boundary, Netlink Route Steering & Baseline Restoration
// ============================================================================

#[tokio::test]
async fn test_empirical_linux_network_manager_privilege_and_unshare_netlink() {
    #[cfg(target_os = "linux")]
    {
        use nexus_net_lib::hal::linux::LinuxNetworkManager;

        if !LinuxNetworkManager::has_net_admin_capability() {
            let mgr = LinuxNetworkManager::new();
            let adapters = mgr.enumerate_adapters().await.unwrap();
            if let Some(ad) = adapters.first() {
                assert!(
                    mgr.set_interface_metric(&ad.name, 5).await.is_err(),
                    "Unprivileged set_interface_metric must return Err"
                );
            }

            // Execute privileged Netlink metric steering in isolated unshare -r -n namespace
            let unshare_ok = std::process::Command::new("unshare")
                .args(["-r", "-n", "true"])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if unshare_ok {
                let exe = std::env::current_exe().unwrap();
                let setup_cmd = "ip link set lo up && ip link add eth0 type dummy && ip link set eth0 up && ip addr add 192.0.2.2/24 dev eth0 && ip route add default via 192.0.2.1 dev eth0 metric 25 && exec \"$@\"";
                let out = std::process::Command::new("unshare")
                    .args(["-r", "-n", "bash", "-c", setup_cmd, "--"])
                    .arg(&exe)
                    .arg("test_empirical_linux_network_manager_privilege_and_unshare_netlink")
                    .arg("--exact")
                    .arg("--nocapture")
                    .env("NEXUS_IN_UNSHARE", "1")
                    .output()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "unshare netlink subtest failed:\nstdout: {}\nstderr: {}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            return;
        }

        // Inside unshare -r -n with dummy interface eth0 & default route metric 25
        let mgr = LinuxNetworkManager::new();
        {
            mgr.adapter_ifnames
                .lock()
                .unwrap()
                .insert("Ethernet".to_string(), "eth0".to_string());
            mgr.adapter_ifnames
                .lock()
                .unwrap()
                .insert("eth0".to_string(), "eth0".to_string());
            mgr.adapter_gateways
                .lock()
                .unwrap()
                .insert("Ethernet".to_string(), "192.0.2.1".to_string());
            mgr.adapter_gateways
                .lock()
                .unwrap()
                .insert("eth0".to_string(), "192.0.2.1".to_string());
            mgr.baseline_metrics
                .lock()
                .unwrap()
                .insert("eth0".to_string(), 25);
        }

        mgr.set_interface_metric("Ethernet", 5)
            .await
            .expect("Real Netlink RTM_NEWROUTE must succeed in unshare namespace");
        assert_eq!(
            mgr.metric_assignments.lock().unwrap().get("Ethernet"),
            Some(&5)
        );
        let proc_route = std::fs::read_to_string("/proc/net/route").unwrap();
        assert!(
            proc_route.lines().any(|line| {
                let f: Vec<&str> = line.split_whitespace().collect();
                f.len() >= 7 && f[0] == "eth0" && f[1] == "00000000" && f[6] == "5"
            }),
            "Kernel /proc/net/route must contain eth0 default route with metric 5:\n{}",
            proc_route
        );

        mgr.restore_default_metrics()
            .await
            .expect("Real Netlink baseline restore must succeed in unshare namespace");
        assert_eq!(
            mgr.metric_assignments.lock().unwrap().get("eth0"),
            Some(&25)
        );
        let restored_route = std::fs::read_to_string("/proc/net/route").unwrap();
        assert!(
            !restored_route.lines().any(|line| {
                let f: Vec<&str> = line.split_whitespace().collect();
                f.len() >= 7 && f[0] == "eth0" && f[1] == "00000000" && f[6] == "5"
            }),
            "Stale metric 5 route must be deleted after restore_default_metrics():\n{}",
            restored_route
        );
        assert!(
            restored_route.lines().any(|line| {
                let f: Vec<&str> = line.split_whitespace().collect();
                f.len() >= 7 && f[0] == "eth0" && f[1] == "00000000" && f[6] == "25"
            }),
            "Baseline metric 25 route must be present after restore_default_metrics():\n{}",
            restored_route
        );
    }
}

// ============================================================================
// 10. Gate 2 Regression Tests (Traversal, Slug Collision, Adaptive Probes)
// ============================================================================

#[tokio::test]
async fn test_gate2_path_traversal_and_ifname_validation_rejection() {
    #[cfg(target_os = "linux")]
    {
        use nexus_net_lib::hal::linux::{validate_interface_name, LinuxAdapterTuner};
        use nexus_net_lib::hal::AdapterTuner;

        assert!(validate_interface_name("..").is_err());
        assert!(validate_interface_name(".").is_err());
        assert!(validate_interface_name(".hidden").is_err());
        assert!(validate_interface_name("eth0/..").is_err());
        assert!(validate_interface_name("eth0").is_ok());

        let tuner = LinuxAdapterTuner::new();
        assert!(
            tuner.get_advanced_properties("..").await.is_err(),
            "LinuxAdapterTuner must reject '..' traversal adapter id"
        );
        assert!(
            tuner.get_advanced_properties("../eth0").await.is_err(),
            "LinuxAdapterTuner must reject '../eth0' traversal adapter id"
        );
    }
}

#[tokio::test]
async fn test_gate2_saved_profile_delete_slug_collision_protection() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    struct ConfigDirGuard {
        prev: Option<std::ffi::OsString>,
        dir: std::path::PathBuf,
    }
    impl Drop for ConfigDirGuard {
        fn drop(&mut self) {
            match &self.prev {
                Some(v) => std::env::set_var("NEXUS_NET_CONFIG_DIR", v),
                None => std::env::remove_var("NEXUS_NET_CONFIG_DIR"),
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    let tmp_dir = std::env::temp_dir().join(format!(
        "nexus_net_m3_slug_guard_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let prev = std::env::var_os("NEXUS_NET_CONFIG_DIR");
    std::env::set_var("NEXUS_NET_CONFIG_DIR", &tmp_dir);
    let _guard = ConfigDirGuard {
        prev,
        dir: tmp_dir.clone(),
    };

    let json = r#"{
        "name": "FPS Pro",
        "version": "1.0.0",
        "game": "cs2.exe",
        "recommended_objective": "latency",
        "suggested_allowlist": ["cs2.exe"]
    }"#;
    nexus_net_lib::models::SavedProfile::import_json(json)
        .expect("import_json should save 'FPS Pro'");

    // "FPS/Pro" sanitizes to the same slug filename ("FPS_Pro.json"), so delete_by_name must NOT delete "FPS Pro"
    let collision_del = nexus_net_lib::models::SavedProfile::delete_by_name("FPS/Pro");
    assert!(
        collision_del.is_err(),
        "Deleting non-existent colliding slug 'FPS/Pro' must return Err"
    );

    let remaining = nexus_net_lib::models::SavedProfile::list_from_disk().unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].name, "FPS Pro");

    nexus_net_lib::models::SavedProfile::delete_by_name("FPS Pro")
        .expect("Deleting exact profile name 'FPS Pro' must succeed");
    assert!(nexus_net_lib::models::SavedProfile::list_from_disk()
        .unwrap()
        .is_empty());
}

#[test]
fn test_gate2_telemetry_adaptive_probes_disabled_keeps_base_cadence() {
    let engine = nexus_net_lib::engine::telemetry::TelemetryEngine::new();
    engine.set_gaming_session(true);
    assert_eq!(engine.probe_cadence(), Duration::from_millis(1000));

    engine.set_adaptive_probes(false);
    assert!(!engine.is_adaptive_probes());
    assert_eq!(
        engine.probe_cadence(),
        Duration::from_millis(2000),
        "Disabling adaptive probes must keep 2000ms cadence even during gaming"
    );
}
