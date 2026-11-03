//! Empirical Challenger M4 Stress Test Suite: Firewall HAL & IPC Command Contracts
//!
//! Stress-tests:
//! 1. Rule count calculations: base rules (lo, DNS UDP/TCP, DHCPv4/v6, CT) + preferred adapter / allowed executables.
//! 2. Application deduplication: duplicate entries in allowed_executables must not allocate duplicate rule handles.
//! 3. Handle allocation: handles must start at integer >= 10 and be sequentially assigned.
//! 4. Interface blocking: verify non-preferred interfaces are added to blocked_interfaces, None yields empty.
//! 5. IPC commands: stress-test set_gaming_lockdown, pulse_heartbeat, and emergency_unlock under concurrent invocations.
//! 6. Fault injection: verify MockFirewallManager, LinuxFirewallManager, and WindowsFirewallManager handle should_fail cleanly.
//! 7. Unprivileged simulation mode resilience across HAL implementations.

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use nexus_net_lib::commands::firewall::{emergency_unlock, pulse_heartbeat, set_gaming_lockdown};
use nexus_net_lib::engine::watchdog::WatchdogEngine;
use nexus_net_lib::hal::linux::LinuxFirewallManager;
use nexus_net_lib::hal::mock::MockFirewallManager;
use nexus_net_lib::hal::windows::WindowsFirewallManager;
use nexus_net_lib::hal::FirewallManager;

// ============================================================================
// 1. Empirical Rule Count Calculations (Base Rules + Preferred + Executables)
// ============================================================================

#[tokio::test]
async fn test_empirical_rule_count_calculations_across_all_managers() {
    let linux_mgr = LinuxFirewallManager::new();
    let win_mgr = WindowsFirewallManager::new();
    let mock_mgr = MockFirewallManager::new();

    // Case 1: None preferred, 0 executables
    // Formula: 6 base + 0 preferred + 0 apps = 6
    let l_c1 = linux_mgr.apply_lockdown(None, &[]).await.unwrap();
    let w_c1 = win_mgr.apply_lockdown(None, &[]).await.unwrap();
    let m_c1 = mock_mgr.apply_lockdown(None, &[]).await.unwrap();

    assert_eq!(l_c1, 6, "Linux without preferred adapter must have 6 rules");
    assert_eq!(
        w_c1, 6,
        "Windows without preferred adapter must have 6 rules"
    );
    assert_eq!(m_c1, 6, "Mock without preferred adapter must have 6 rules");

    // Case 2: Preferred adapter present ("eth0"), 0 executables
    // Formula: 6 base + 1 preferred + 0 apps = 7
    let l_c2 = linux_mgr.apply_lockdown(Some("eth0"), &[]).await.unwrap();
    let w_c2 = win_mgr.apply_lockdown(Some("eth0"), &[]).await.unwrap();
    let m_c2 = mock_mgr.apply_lockdown(Some("eth0"), &[]).await.unwrap();

    assert_eq!(
        l_c2, 7,
        "Linux with preferred adapter must have 7 rules (6 base + 1)"
    );
    assert_eq!(
        w_c2, 7,
        "Windows with preferred adapter must have 7 rules (6 base + 1)"
    );
    assert_eq!(
        m_c2, 7,
        "Mock with preferred adapter must have 7 rules (6 base + 1)"
    );

    // Case 3: Preferred adapter present ("Wi-Fi"), 5 unique executables
    // Formula: 6 base + 1 preferred + 5 apps = 12
    let apps_5 = vec![
        "app1.exe".to_string(),
        "app2.exe".to_string(),
        "app3.exe".to_string(),
        "app4.exe".to_string(),
        "app5.exe".to_string(),
    ];
    let l_c3 = linux_mgr
        .apply_lockdown(Some("Wi-Fi"), &apps_5)
        .await
        .unwrap();
    let w_c3 = win_mgr
        .apply_lockdown(Some("Wi-Fi"), &apps_5)
        .await
        .unwrap();
    let m_c3 = mock_mgr
        .apply_lockdown(Some("Wi-Fi"), &apps_5)
        .await
        .unwrap();

    assert_eq!(l_c3, 12, "Linux with preferred + 5 apps must have 12 rules");
    assert_eq!(
        w_c3, 12,
        "Windows with preferred + 5 apps must have 12 rules"
    );
    assert_eq!(m_c3, 12, "Mock with preferred + 5 apps must have 12 rules");

    // Case 4: None preferred, 10 unique executables
    // Formula: 6 base + 0 preferred + 10 apps = 16
    let apps_10: Vec<String> = (0..10).map(|i| format!("proc_{}.exe", i)).collect();
    let l_c4 = linux_mgr.apply_lockdown(None, &apps_10).await.unwrap();
    let w_c4 = win_mgr.apply_lockdown(None, &apps_10).await.unwrap();
    let m_c4 = mock_mgr.apply_lockdown(None, &apps_10).await.unwrap();

    assert_eq!(
        l_c4, 16,
        "Linux without preferred + 10 apps must have 16 rules"
    );
    assert_eq!(
        w_c4, 16,
        "Windows without preferred + 10 apps must have 16 rules"
    );
    assert_eq!(
        m_c4, 16,
        "Mock without preferred + 10 apps must have 16 rules"
    );

    // Cleanup
    assert_eq!(linux_mgr.flush_lockdown().await.unwrap(), 16);
    assert_eq!(win_mgr.flush_lockdown().await.unwrap(), 16);
    assert_eq!(mock_mgr.flush_lockdown().await.unwrap(), 16);
}

#[test]
fn test_linux_nftables_verbatim_base_rules_synthesized() {
    let script =
        LinuxFirewallManager::build_nftables_script(Some("eth0"), &["game.exe".to_string()]);

    // Verify all 6 base system whitelist rules exist verbatim in script:
    // 1. Loopback
    assert!(
        script.contains("oif \"lo\" accept"),
        "Missing loopback rule 'oif \"lo\" accept'"
    );
    // 2. DNS UDP
    assert!(
        script.contains("udp dport 53 accept"),
        "Missing DNS UDP rule 'udp dport 53 accept'"
    );
    // 3. DNS TCP
    assert!(
        script.contains("tcp dport 53 accept"),
        "Missing DNS TCP rule 'tcp dport 53 accept'"
    );
    // 4. DHCPv4
    assert!(
        script.contains("udp sport 68 udp dport 67 accept"),
        "Missing DHCPv4 rule 'udp sport 68 udp dport 67 accept'"
    );
    // 5. DHCPv6
    assert!(
        script.contains("udp sport 546 udp dport 547 accept"),
        "Missing DHCPv6 rule 'udp sport 546 udp dport 547 accept'"
    );
    // 6. Connection Tracking
    assert!(
        script.contains("ct state established,related accept"),
        "Missing CT rule 'ct state established,related accept'"
    );
    // 7. Preferred adapter
    assert!(
        script.contains("oifname \"eth0\" accept"),
        "Missing preferred adapter rule 'oifname \"eth0\" accept'"
    );
}

// ============================================================================
// 2. Application Deduplication & Handle Allocation >= 10
// ============================================================================

#[tokio::test]
async fn test_adversarial_application_deduplication_and_handle_integrity() {
    let linux_mgr = LinuxFirewallManager::new();
    let win_mgr = WindowsFirewallManager::new();
    let mock_mgr = MockFirewallManager::new();

    // Adversarial input: 150 entries containing only 3 distinct executables
    let mut heavy_duplicates = Vec::new();
    for _ in 0..50 {
        heavy_duplicates.push("cs2.exe".to_string());
        heavy_duplicates.push("valorant.exe".to_string());
        heavy_duplicates.push("steam.exe".to_string());
    }
    assert_eq!(heavy_duplicates.len(), 150);

    // Test LinuxFirewallManager
    let l_rules = linux_mgr
        .apply_lockdown(Some("eth0"), &heavy_duplicates)
        .await
        .unwrap();
    // 6 base + 1 preferred + 3 unique apps = 10 rules (NOT 157 rules!)
    assert_eq!(
        l_rules, 10,
        "LinuxFirewallManager must deduplicate 150 apps to 3 unique rules"
    );

    {
        let handles = linux_mgr.rule_handles.lock().unwrap();
        assert_eq!(handles.len(), 3, "Must only allocate 3 unique handles");

        let mut handle_set = HashSet::new();
        for (app, &handle) in handles.iter() {
            assert!(
                handle >= 10,
                "Handle for '{}' was {} which is < 10 (VIOLATION: handles must start >= 10)",
                app,
                handle
            );
            assert!(
                handle_set.insert(handle),
                "Duplicate handle {} allocated for multiple applications!",
                handle
            );
        }
        assert_eq!(handles.get("cs2.exe"), Some(&10));
        assert_eq!(handles.get("valorant.exe"), Some(&11));
        assert_eq!(handles.get("steam.exe"), Some(&12));
    }

    // Test WindowsFirewallManager
    let w_rules = win_mgr
        .apply_lockdown(Some("eth0"), &heavy_duplicates)
        .await
        .unwrap();
    assert_eq!(
        w_rules, 10,
        "WindowsFirewallManager must deduplicate 150 apps to 3 unique rules"
    );

    {
        let handles = win_mgr.rule_handles.lock().unwrap();
        assert_eq!(handles.len(), 3);
        for (app, &handle) in handles.iter() {
            assert!(
                handle >= 10,
                "Windows handle for '{}' was {} which is < 10",
                app,
                handle
            );
        }
        assert_eq!(handles.get("cs2.exe"), Some(&10));
        assert_eq!(handles.get("valorant.exe"), Some(&11));
        assert_eq!(handles.get("steam.exe"), Some(&12));
    }

    // Test MockFirewallManager
    let m_rules = mock_mgr
        .apply_lockdown(Some("eth0"), &heavy_duplicates)
        .await
        .unwrap();
    assert_eq!(
        m_rules, 10,
        "MockFirewallManager must deduplicate 150 apps to 3 unique rules"
    );

    {
        let handles = mock_mgr.rule_handles.lock().unwrap();
        assert_eq!(handles.len(), 3);
        for (app, &handle) in handles.iter() {
            assert!(
                handle >= 10,
                "Mock handle for '{}' was {} which is < 10",
                app,
                handle
            );
        }
        assert_eq!(handles.get("cs2.exe"), Some(&10));
        assert_eq!(handles.get("valorant.exe"), Some(&11));
        assert_eq!(handles.get("steam.exe"), Some(&12));
    }

    // Verify handle cleanup on flush
    linux_mgr.flush_lockdown().await.unwrap();
    win_mgr.flush_lockdown().await.unwrap();
    mock_mgr.flush_lockdown().await.unwrap();

    assert!(linux_mgr.rule_handles.lock().unwrap().is_empty());
    assert!(win_mgr.rule_handles.lock().unwrap().is_empty());
    assert!(mock_mgr.rule_handles.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_large_scale_handle_allocation_starts_at_10() {
    let mgr = LinuxFirewallManager::new();
    let apps: Vec<String> = (0..100).map(|i| format!("unique_game_{}.exe", i)).collect();

    let rules = mgr.apply_lockdown(None, &apps).await.unwrap();
    // 6 base + 0 preferred + 100 apps = 106 rules
    assert_eq!(rules, 106);

    let handles = mgr.rule_handles.lock().unwrap();
    assert_eq!(handles.len(), 100);

    let mut min_handle = u32::MAX;
    let mut max_handle = 0u32;
    let mut handle_set = HashSet::new();

    for &h in handles.values() {
        if h < min_handle {
            min_handle = h;
        }
        if h > max_handle {
            max_handle = h;
        }
        assert!(
            handle_set.insert(h),
            "Handle uniqueness violated for handle {}",
            h
        );
    }

    assert_eq!(min_handle, 10, "Minimum handle ID must be exactly 10");
    assert_eq!(
        max_handle, 109,
        "Maximum handle ID for 100 items must be 109"
    );
    assert_eq!(handle_set.len(), 100, "All 100 handles must be unique");
}

// ============================================================================
// 3. Interface Blocking Verification
// ============================================================================

#[tokio::test]
async fn test_interface_blocking_resolution() {
    let mock_mgr = MockFirewallManager::new();

    // 1. None preferred adapter -> blocked_interfaces must be empty
    mock_mgr.apply_lockdown(None, &[]).await.unwrap();
    let blocked_none = mock_mgr.get_blocked_interfaces().await;
    assert!(
        blocked_none.is_empty(),
        "When preferred_adapter is None, blocked_interfaces must be empty"
    );
    mock_mgr.flush_lockdown().await.unwrap();

    // 2. Preferred adapter = "Wi-Fi" -> "Ethernet" and "USB tethering" must be blocked
    mock_mgr.apply_lockdown(Some("Wi-Fi"), &[]).await.unwrap();
    let blocked_wifi = mock_mgr.get_blocked_interfaces().await;
    assert!(
        blocked_wifi.contains(&"Ethernet".to_string()),
        "Ethernet must be blocked when Wi-Fi is preferred"
    );
    assert!(
        blocked_wifi.contains(&"USB tethering".to_string()),
        "USB tethering must be blocked when Wi-Fi is preferred"
    );
    assert!(
        !blocked_wifi.contains(&"Wi-Fi".to_string()),
        "Preferred interface itself must NOT be blocked"
    );
    mock_mgr.flush_lockdown().await.unwrap();

    // 3. Preferred adapter = "Ethernet" -> "Wi-Fi" and "USB tethering" must be blocked
    mock_mgr
        .apply_lockdown(Some("Ethernet"), &[])
        .await
        .unwrap();
    let blocked_eth = mock_mgr.get_blocked_interfaces().await;
    assert!(blocked_eth.contains(&"Wi-Fi".to_string()));
    assert!(blocked_eth.contains(&"USB tethering".to_string()));
    assert!(!blocked_eth.contains(&"Ethernet".to_string()));
    mock_mgr.flush_lockdown().await.unwrap();

    // 4. Verify blocked interfaces are cleared on flush
    assert!(
        mock_mgr.get_blocked_interfaces().await.is_empty(),
        "Blocked interfaces must be empty after flush"
    );
}

// ============================================================================
// 4. IPC Commands Under High Concurrency Stress
// ============================================================================

#[tokio::test]
async fn test_ipc_commands_high_concurrency_stress() {
    // Stress test 60 concurrent tasks interleaving:
    // - set_gaming_lockdown(true)
    // - pulse_heartbeat()
    // - emergency_unlock()
    // - set_gaming_lockdown(false)
    let num_tasks = 60;
    let mut handles = Vec::new();

    for i in 0..num_tasks {
        let task = tokio::spawn(async move {
            match i % 4 {
                0 => {
                    let _ = set_gaming_lockdown(
                        Some(true),
                        None,
                        Some(vec![format!("stress_game_{}.exe", i)]),
                        Some(15),
                        None,
                    )
                    .await;
                }
                1 => {
                    let _ = pulse_heartbeat().await;
                }
                2 => {
                    let _ = emergency_unlock().await;
                }
                3 => {
                    let _ = set_gaming_lockdown(Some(false), None, None, None, None).await;
                }
                _ => unreachable!(),
            }
        });
        handles.push(task);
    }

    // Await all tasks; NONE should panic or crash
    for h in handles {
        h.await.expect("Concurrent IPC task panicked!");
    }

    // Clean up state explicitly and verify recovery
    let unlock = emergency_unlock()
        .await
        .expect("Emergency unlock must succeed after storm");
    assert!(unlock.success);
    assert!(unlock.cleared);

    let wd = WatchdogEngine::get_or_init();
    assert!(
        !wd.is_armed(),
        "Watchdog must be disarmed after emergency unlock"
    );
}

// ============================================================================
// 5. Fault Injection (should_fail) Across All Firewall Managers
// ============================================================================

#[tokio::test]
async fn test_fault_injection_clean_error_handling() {
    // 1. MockFirewallManager
    let mock = MockFirewallManager::new();
    mock.should_fail.store(true, Ordering::SeqCst);

    let err_apply = mock.apply_lockdown(None, &[]).await;
    assert!(
        err_apply.is_err(),
        "MockFirewallManager apply_lockdown must fail cleanly when should_fail=true"
    );
    assert_eq!(
        err_apply.unwrap_err(),
        "Firewall engine error: Insufficient privilege"
    );

    let err_flush = mock.flush_lockdown().await;
    assert!(
        err_flush.is_err(),
        "MockFirewallManager flush_lockdown must fail cleanly when should_fail=true"
    );
    assert_eq!(
        err_flush.unwrap_err(),
        "Firewall engine error: Failed to purge rules"
    );

    let err_emerg = mock.emergency_flush().await;
    assert!(err_emerg.is_err());

    // Restore should_fail = false
    mock.should_fail.store(false, Ordering::SeqCst);
    assert!(mock.apply_lockdown(None, &[]).await.is_ok());
    assert!(mock.flush_lockdown().await.is_ok());

    // 2. LinuxFirewallManager
    let linux = LinuxFirewallManager::new();
    linux.should_fail.store(true, Ordering::SeqCst);

    let l_err = linux.apply_lockdown(None, &[]).await;
    assert!(l_err.is_err());
    assert_eq!(
        l_err.unwrap_err(),
        "Firewall engine error: Insufficient privilege"
    );

    let l_flush_err = linux.flush_lockdown().await;
    assert!(l_flush_err.is_err());
    assert_eq!(
        l_flush_err.unwrap_err(),
        "Firewall engine error: Failed to purge rules"
    );

    // 3. WindowsFirewallManager
    let win = WindowsFirewallManager::new();
    win.should_fail.store(true, Ordering::SeqCst);

    let w_err = win.apply_lockdown(None, &[]).await;
    assert!(w_err.is_err());
    assert_eq!(
        w_err.unwrap_err(),
        "Firewall engine error: Insufficient privilege"
    );

    let w_flush_err = win.flush_lockdown().await;
    assert!(w_flush_err.is_err());
    assert_eq!(
        w_flush_err.unwrap_err(),
        "Firewall engine error: Failed to purge rules"
    );
}

// ============================================================================
// 6. Unprivileged Simulation Mode Resilience
// ============================================================================

#[tokio::test]
async fn test_unprivileged_simulation_mode_resilience() {
    let linux = LinuxFirewallManager::new();

    // Even if unprivileged (no CAP_NET_ADMIN / not root in test runner),
    // apply_lockdown must succeed in simulation mode, accurately record rule count,
    // maintain active state, and flush cleanly without panic.
    let count = linux
        .apply_lockdown(Some("eth0"), &["test_game.exe".to_string()])
        .await
        .expect("Simulation mode apply_lockdown must succeed without root");

    assert_eq!(count, 8); // 6 base + 1 preferred + 1 app
    assert!(linux.is_lockdown_active().await);

    // Emergency flush must succeed in simulation mode
    let flushed = linux
        .emergency_flush()
        .await
        .expect("Simulation mode emergency_flush must succeed");

    assert_eq!(flushed, 8);
    assert!(!linux.is_lockdown_active().await);
    assert_eq!(linux.emergency_flush_calls.load(Ordering::SeqCst), 1);
    assert_eq!(linux.disable_calls.load(Ordering::SeqCst), 1);
}
