//! Adversarial & Unit Test Suite for Milestone 4: Gaming Lockdown Firewall & Fail-Safe Watchdog
//!
//! Validates:
//! 1. WatchdogStateMachine formal contract (leases, pulse loss, trips, disarm, emergency unlock).
//! 2. WatchdogEngine coordinator and execute_emergency_flush cross-engine actions.
//! 3. LinuxFirewallManager table script construction, system bypasses, handle tracking, and unprivileged fallback.
//! 4. WindowsFirewallManager non-Windows fail-closed behavior and fault injection.
//! 5. IPC command handlers: set_gaming_lockdown, pulse_heartbeat, emergency_unlock (unprivileged Err + unshare -r -n real nftables).
//! 6. Anti-cheat security invariants (zero code injection, zero VM memory write handles).

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nexus_net_lib::commands::firewall::{emergency_unlock, pulse_heartbeat, set_gaming_lockdown};
use nexus_net_lib::engine::route_optimizer::RouteOptimizerEngine;
use nexus_net_lib::engine::telemetry::TelemetryEngine;
use nexus_net_lib::engine::watchdog::{WatchdogEngine, WatchdogStateMachine};
use nexus_net_lib::hal::linux::LinuxFirewallManager;
#[cfg(target_os = "linux")]
use nexus_net_lib::hal::linux::LinuxNetworkManager;
use nexus_net_lib::hal::windows::WindowsFirewallManager;
use nexus_net_lib::hal::FirewallManager;

static SINGLETON_TEST_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// ============================================================================
// 1. WatchdogStateMachine Formal Contract Tests
// ============================================================================

#[test]
fn test_watchdog_state_machine_initial_state() {
    let wd = WatchdogStateMachine::new();
    assert!(!wd.is_armed, "Watchdog must start disarmed");
    assert!(
        !wd.emergency_flushed,
        "Watchdog must not start in flushed state"
    );
    assert_eq!(wd.missed_heartbeats, 0);
    assert!(wd.lease_deadline.is_none());
}

#[test]
fn test_watchdog_state_machine_arm_infinite_lease() {
    let mut wd = WatchdogStateMachine::new();
    let now = Instant::now();
    wd.arm(now, 0); // 0 = infinite lease
    assert!(wd.is_armed);
    assert!(
        wd.lease_deadline.is_none(),
        "Lease deadline must be None for 0 duration"
    );
    assert_eq!(wd.missed_heartbeats, 0);
    assert!(!wd.emergency_flushed);

    // Far in future: with pulse, lease does not trip
    let future = now + Duration::from_secs(3600);
    wd.heartbeat_pulse(future);
    assert!(
        !wd.tick_check(future),
        "Infinite lease must not trip if heartbeats are pulsed"
    );
}

#[test]
fn test_watchdog_state_machine_arm_finite_lease_and_expiration() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 10); // 10s lease
    assert!(wd.is_armed);
    assert_eq!(wd.lease_deadline, Some(t0 + Duration::from_secs(10)));

    // Pulse at 5s: lease still active
    wd.heartbeat_pulse(t0 + Duration::from_secs(5));
    assert!(!wd.tick_check(t0 + Duration::from_secs(9)));

    // Check at 10s: lease expired -> must trip!
    let tripped = wd.tick_check(t0 + Duration::from_secs(10));
    assert!(tripped, "Watchdog must trip on lease expiration");
    assert!(!wd.is_armed, "Watchdog must disarm after tripping");
    assert!(
        wd.emergency_flushed,
        "Watchdog must mark emergency_flushed after tripping"
    );

    // Subsequent tick checks return false (trip only once)
    assert!(
        !wd.tick_check(t0 + Duration::from_secs(15)),
        "Subsequent tick checks must return false"
    );
}

#[test]
fn test_watchdog_state_machine_heartbeat_loss_15_seconds() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 900); // 15-minute lease (far away)

    // Pulse at 4s
    wd.heartbeat_pulse(t0 + Duration::from_secs(4));
    assert_eq!(wd.missed_heartbeats, 0);

    // Pulse at 8s
    wd.heartbeat_pulse(t0 + Duration::from_secs(8));
    assert_eq!(wd.missed_heartbeats, 0);

    // At 8s + 14s = 22s: not yet 15s gap -> no trip
    assert!(!wd.tick_check(t0 + Duration::from_secs(22)));

    // At 8s + 15s = 23s: >= 15s gap (3 missed 5s ticks) -> must trip!
    let tripped = wd.tick_check(t0 + Duration::from_secs(23));
    assert!(
        tripped,
        "Watchdog must trip when heartbeats are lost for >= 15 seconds"
    );
    assert!(wd.emergency_flushed);
    assert!(!wd.is_armed);
}

#[test]
fn test_watchdog_state_machine_disarm() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 300);
    assert!(wd.is_armed);

    wd.disarm();
    assert!(!wd.is_armed);
    assert!(wd.lease_deadline.is_none());

    // Time passes: no trip because it's disarmed
    assert!(!wd.tick_check(t0 + Duration::from_secs(500)));
}

#[test]
fn test_watchdog_state_machine_emergency_unlock() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 300);

    wd.emergency_unlock();
    assert!(!wd.is_armed);
    assert!(wd.lease_deadline.is_none());
    assert!(wd.emergency_flushed);

    // Multiple calls to emergency_unlock are idempotent
    wd.emergency_unlock();
    assert!(wd.emergency_flushed);
}

// ============================================================================
// 2. WatchdogEngine Coordinator & Cross-Engine Action Tests
// ============================================================================

#[tokio::test]
async fn test_watchdog_engine_arm_disarm_lifecycle() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = WatchdogEngine::get_or_init();
    let global = WatchdogEngine::global().expect("Global watchdog must be initialized");
    assert!(
        Arc::ptr_eq(&engine, &global),
        "Watchdog singleton must match"
    );

    engine.arm(600);
    assert!(engine.is_armed());

    engine.heartbeat_pulse();
    assert!(engine.is_armed());

    engine.disarm();
    assert!(!engine.is_armed());
}

#[tokio::test]
async fn test_watchdog_engine_execute_emergency_flush_actions() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;
    let engine = WatchdogEngine::get_or_init();
    let opt = RouteOptimizerEngine::get_or_init();
    let te = TelemetryEngine::get_or_init();

    // Setup state
    opt.set_auto_routing(false);
    assert!(!opt.is_auto_routing());
    te.set_gaming_session(true);

    // Trigger emergency flush
    let res = engine
        .execute_emergency_flush()
        .await
        .expect("Emergency flush must succeed");
    assert!(res.success);
    assert!(res.cleared);
    #[cfg(target_os = "linux")]
    if !LinuxNetworkManager::has_net_admin_capability() {
        assert_eq!(res.rules_flushed, 0);
    }

    // Verify auto-routing re-armed
    assert!(
        opt.is_auto_routing(),
        "Auto-routing must be re-armed after emergency flush"
    );
}

// ============================================================================
// 3. LinuxFirewallManager Technical Invariants Tests
// ============================================================================

#[test]
fn test_linux_firewall_script_generation_ruleset() {
    let apps = vec![
        "valorant.exe".to_string(),
        "cs2.exe".to_string(),
        "valorant.exe".to_string(), // duplicate
    ];
    let script = LinuxFirewallManager::build_nftables_script(Some("eth0"), &apps);

    // 1. Table and chain invariants
    assert!(script.contains("table inet nexus_lockdown"));
    assert!(script.contains("delete table inet nexus_lockdown"));
    assert!(script.contains("chain egress_filter"));
    assert!(script.contains("priority -150; policy drop;"));

    // 2. Base system bypasses
    assert!(
        script.contains("oif \"lo\" accept"),
        "Loopback must be accepted"
    );
    assert!(
        script.contains("udp dport 53 accept"),
        "DNS UDP must be accepted"
    );
    assert!(
        script.contains("tcp dport 53 accept"),
        "DNS TCP must be accepted"
    );
    assert!(
        script.contains("udp sport 68 udp dport 67 accept"),
        "DHCPv4 must be accepted"
    );
    assert!(
        script.contains("udp sport 546 udp dport 547 accept"),
        "DHCPv6 must be accepted"
    );
    assert!(
        script.contains("ct state established,related accept"),
        "Connection tracking must be accepted"
    );

    // 3. Preferred adapter
    assert!(
        script.contains("oifname \"eth0\" accept"),
        "Preferred adapter must be accepted"
    );
}

#[tokio::test]
async fn test_linux_firewall_manager_handles_deduplication_and_unshare_lifecycle() {
    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let mgr = LinuxFirewallManager::new();
            assert!(!mgr.is_lockdown_active().await);
            assert!(mgr
                .apply_lockdown(None, &["cs2.exe".to_string()])
                .await
                .is_err());
            assert!(mgr.flush_lockdown().await.is_err());

            let unshare_ok = std::process::Command::new("unshare")
                .args(["-r", "-n", "-m", "true"])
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
                let setup = "mount -t sysfs none /sys && ip link set lo up && ip link add eth0 type dummy && ip link set eth0 up && exec \"$@\"";
                let out = std::process::Command::new("unshare")
                    .args(["-r", "-n", "-m", "bash", "-c", setup, "--"])
                    .arg(&exe)
                    .arg("test_linux_firewall_manager_handles_deduplication_and_unshare_lifecycle")
                    .arg("--exact")
                    .arg("--nocapture")
                    .env("NEXUS_IN_UNSHARE", "1")
                    .output()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "unshare firewall subtest failed:\nstdout: {}\nstderr: {}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            return;
        }

        let mgr = LinuxFirewallManager::new();
        assert!(!mgr.is_lockdown_active().await);

        let apps = vec![
            "cs2.exe".to_string(),
            "vgc.exe".to_string(),
            "cs2.exe".to_string(), // duplicate
        ];
        let rules = mgr.apply_lockdown(Some("eth0"), &apps).await.unwrap();

        // 6 base + 1 preferred + 2 unique apps = 9 rules (plus any matched running UIDs)
        assert!(rules >= 9);
        assert!(mgr.is_lockdown_active().await);

        {
            let handles = mgr.rule_handles.lock().unwrap();
            assert_eq!(handles.len(), 2);
            assert_eq!(handles.get("cs2.exe"), Some(&10));
            assert_eq!(handles.get("vgc.exe"), Some(&11));
        }

        let flushed = mgr.flush_lockdown().await.unwrap();
        assert_eq!(flushed, rules);
        assert!(!mgr.is_lockdown_active().await);
        {
            let handles = mgr.rule_handles.lock().unwrap();
            assert!(handles.is_empty());
        }
    }
}

#[tokio::test]
async fn test_linux_firewall_manager_fault_injection() {
    let mgr = LinuxFirewallManager::new();
    mgr.should_fail.store(true, Ordering::SeqCst);

    let err = mgr.apply_lockdown(None, &[]).await;
    assert!(err.is_err(), "Must fail when should_fail is true");

    let flush_err = mgr.flush_lockdown().await;
    assert!(
        flush_err.is_err(),
        "Flush must fail when should_fail is true"
    );
}

// ============================================================================
// 4. WindowsFirewallManager Fail-Closed & Fault Injection Tests
// ============================================================================

#[tokio::test]
async fn test_windows_firewall_manager_non_windows_fails_closed() {
    let mgr = WindowsFirewallManager::new();
    assert!(!mgr.is_lockdown_active().await);

    #[cfg(not(target_os = "windows"))]
    {
        let apps = vec!["Dota2.exe".to_string(), "Steam.exe".to_string()];
        assert!(mgr.apply_lockdown(Some("Wi-Fi"), &apps).await.is_err());
        assert!(mgr.flush_lockdown().await.is_err());
        assert!(!mgr.is_lockdown_active().await);
    }
}

#[tokio::test]
async fn test_windows_firewall_manager_fault_injection() {
    let mgr = WindowsFirewallManager::new();
    mgr.should_fail.store(true, Ordering::SeqCst);

    assert!(mgr.apply_lockdown(None, &[]).await.is_err());
    assert!(mgr.flush_lockdown().await.is_err());
}

// ============================================================================
// 5. IPC Commands Integration Tests (Unprivileged Rejection + unshare -r -n)
// ============================================================================

#[tokio::test]
async fn test_ipc_commands_lockdown_and_heartbeat_pulse() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    #[cfg(target_os = "linux")]
    if !LinuxNetworkManager::has_net_admin_capability() {
        assert!(set_gaming_lockdown(
            Some(true),
            None,
            Some(vec!["game.exe".to_string()]),
            Some(20),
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
            let setup = "ip link set lo up && exec \"$@\"";
            let out = std::process::Command::new("unshare")
                .args(["-r", "-n", "bash", "-c", setup, "--"])
                .arg(&exe)
                .arg("test_ipc_commands_lockdown_and_heartbeat_pulse")
                .arg("--exact")
                .arg("--nocapture")
                .env("NEXUS_IN_UNSHARE", "1")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "unshare ipc lockdown subtest failed:\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        return;
    }

    // 1. Arm lockdown via IPC (inside unshare -r -n or privileged host)
    let res = set_gaming_lockdown(
        Some(true),
        None,
        Some(vec!["game.exe".to_string()]),
        Some(20),
        None,
    )
    .await
    .expect("set_gaming_lockdown must succeed");
    assert_eq!(res.status, "active");
    assert!(res.active);
    assert_eq!(res.watchdog_lease_seconds, 1200);
    assert!(res.firewall_rules_count >= 6);

    let wd = WatchdogEngine::get_or_init();
    assert!(wd.is_armed());

    // 2. Send heartbeat pulse via IPC
    let pulse_res = pulse_heartbeat().await.expect("Pulse must succeed");
    assert!(pulse_res);
    assert!(wd.is_armed());

    // 3. Emergency unlock via IPC
    let unlock_res = emergency_unlock().await.expect("Unlock must succeed");
    assert!(unlock_res.success);
    assert!(unlock_res.cleared);
    assert!(!wd.is_armed());
    assert!(wd.is_emergency_flushed());

    // 4. Disable explicitly
    let disarm_res = set_gaming_lockdown(Some(false), None, None, None, None)
        .await
        .expect("Disarm must succeed");
    assert_eq!(disarm_res.status, "inactive");
    assert!(!disarm_res.active);
    assert_eq!(disarm_res.firewall_rules_count, 0);
}

// ============================================================================
// 7. Anti-Cheat Security Invariants Tests (F4.8)
// ============================================================================

#[test]
fn test_anti_cheat_invariants_no_process_memory_modification() {
    // Feature F4.8 asserts:
    // - Zero DLL injection / Detours / SetWindowsHookEx
    // - Zero OpenProcess with PROCESS_VM_WRITE / PROCESS_VM_READ
    // - Kernel packet filtering runs purely through standard Netfilter / WFP ALE connect hooks
    fn collect_rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    collect_rs_files(&p, out);
                } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                    out.push(p);
                }
            }
        }
    }

    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut rs_files = Vec::new();
    collect_rs_files(&src_dir, &mut rs_files);
    assert!(
        !rs_files.is_empty(),
        "Expected Rust source files in {}",
        src_dir.display()
    );

    let forbidden_apis = [
        "PROCESS_VM_WRITE",
        "PROCESS_VM_READ",
        "VirtualAllocEx",
        "WriteProcessMemory",
        "CreateRemoteThread",
        "SetWindowsHookEx",
    ];

    for path in &rs_files {
        let content = std::fs::read_to_string(path).expect("read src-tauri/src/*.rs");
        for api in &forbidden_apis {
            assert!(
                !content.contains(api),
                "Forbidden memory-injection/hook API `{}` found in {}",
                api,
                path.display()
            );
        }
    }
}
