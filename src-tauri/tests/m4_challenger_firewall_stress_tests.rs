//! Empirical Challenger M4 Stress Test Suite: Firewall HAL & IPC Command Contracts
//!
//! Stress-tests:
//! 1. Rule count calculations inside isolated `unshare -r -n` kernel namespaces (base rules + preferred + apps).
//! 2. Application deduplication & sequential handle allocation (>= 10).
//! 3. Interface blocking & preferred adapter validation (rejects unknown/empty adapters).
//! 4. IPC commands under high concurrency (set_gaming_lockdown, pulse_heartbeat, emergency_unlock).
//! 5. Fault injection (`should_fail`) across LinuxFirewallManager and WindowsFirewallManager.
//! 6. Fail-closed unprivileged privilege enforcement (Err without CAP_NET_ADMIN / non-Windows).

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use nexus_net_lib::commands::firewall::{emergency_unlock, pulse_heartbeat, set_gaming_lockdown};
use nexus_net_lib::engine::watchdog::WatchdogEngine;
use nexus_net_lib::hal::linux::LinuxFirewallManager;
#[cfg(target_os = "linux")]
use nexus_net_lib::hal::linux::LinuxNetworkManager;
use nexus_net_lib::hal::windows::WindowsFirewallManager;
use nexus_net_lib::hal::FirewallManager;

#[cfg(target_os = "linux")]
fn run_in_unshare_with_eth0(test_name: &str) -> bool {
    if LinuxNetworkManager::has_net_admin_capability() {
        return false;
    }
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
    if !unshare_ok || !nft_ok {
        return false;
    }
    let exe = std::env::current_exe().unwrap();
    let setup =
        "mount -t sysfs none /sys && ip link set lo up && ip link add eth0 type dummy && ip link set eth0 up && exec \"$@\"";
    let out = std::process::Command::new("unshare")
        .args(["-r", "-n", "-m", "bash", "-c", setup, "--"])
        .arg(&exe)
        .arg(test_name)
        .arg("--exact")
        .arg("--nocapture")
        .env("NEXUS_IN_UNSHARE", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "unshare subtest '{}' failed:\nstdout: {}\nstderr: {}",
        test_name,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    true
}

// ============================================================================
// 1. Empirical Rule Count Calculations (Real nftables in unshare -r -n)
// ============================================================================

#[tokio::test]
async fn test_empirical_rule_count_calculations_linux_namespace() {
    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let linux_mgr = LinuxFirewallManager::new();
            assert!(linux_mgr.apply_lockdown(None, &[]).await.is_err());
            assert!(linux_mgr.flush_lockdown().await.is_err());
            let _ =
                run_in_unshare_with_eth0("test_empirical_rule_count_calculations_linux_namespace");
            return;
        }

        let linux_mgr = LinuxFirewallManager::new();

        // Case 1: None preferred, 0 executables -> 6 base rules
        let l_c1 = linux_mgr.apply_lockdown(None, &[]).await.unwrap();
        assert_eq!(l_c1, 6, "Linux without preferred adapter must have 6 rules");

        // Case 2: Preferred adapter present ("eth0"), 0 executables -> 7 rules
        let l_c2 = linux_mgr.apply_lockdown(Some("eth0"), &[]).await.unwrap();
        assert_eq!(
            l_c2, 7,
            "Linux with preferred adapter must have 7 rules (6 base + 1)"
        );

        // Case 3: Preferred adapter present ("eth0"), 5 unique executables -> >= 12 rules
        let apps_5 = vec![
            "app1.exe".to_string(),
            "app2.exe".to_string(),
            "app3.exe".to_string(),
            "app4.exe".to_string(),
            "app5.exe".to_string(),
        ];
        let l_c3 = linux_mgr
            .apply_lockdown(Some("eth0"), &apps_5)
            .await
            .unwrap();
        assert!(
            l_c3 >= 12,
            "Linux with preferred + 5 apps must have >= 12 rules"
        );

        // Case 4: None preferred, 10 unique executables -> >= 16 rules
        let apps_10: Vec<String> = (0..10).map(|i| format!("proc_{}.exe", i)).collect();
        let l_c4 = linux_mgr.apply_lockdown(None, &apps_10).await.unwrap();
        assert!(
            l_c4 >= 16,
            "Linux without preferred + 10 apps must have >= 16 rules"
        );

        // Cleanup
        assert_eq!(linux_mgr.flush_lockdown().await.unwrap(), l_c4);
        assert!(!linux_mgr.is_lockdown_active().await);
    }
}

#[test]
fn test_linux_nftables_verbatim_base_rules_synthesized() {
    let script =
        LinuxFirewallManager::build_nftables_script(Some("eth0"), &["game.exe".to_string()]);

    assert!(script.contains("oif \"lo\" accept"));
    assert!(script.contains("udp dport 53 accept"));
    assert!(script.contains("tcp dport 53 accept"));
    assert!(script.contains("udp sport 68 udp dport 67 accept"));
    assert!(script.contains("udp sport 546 udp dport 547 accept"));
    assert!(script.contains("ct state established,related accept"));
    assert!(script.contains("oifname \"eth0\" accept"));
}

// ============================================================================
// 2. Application Deduplication & Handle Allocation >= 10
// ============================================================================

#[tokio::test]
async fn test_adversarial_application_deduplication_and_handle_integrity() {
    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let _ = run_in_unshare_with_eth0(
                "test_adversarial_application_deduplication_and_handle_integrity",
            );
            return;
        }

        let linux_mgr = LinuxFirewallManager::new();

        // Adversarial input: 150 entries containing only 3 distinct executables
        let mut heavy_duplicates = Vec::new();
        for _ in 0..50 {
            heavy_duplicates.push("cs2.exe".to_string());
            heavy_duplicates.push("valorant.exe".to_string());
            heavy_duplicates.push("steam.exe".to_string());
        }
        assert_eq!(heavy_duplicates.len(), 150);

        let l_rules = linux_mgr
            .apply_lockdown(Some("eth0"), &heavy_duplicates)
            .await
            .unwrap();
        assert!(
            l_rules >= 10,
            "LinuxFirewallManager must deduplicate 150 apps to 3 unique rules"
        );

        {
            let handles = linux_mgr.rule_handles.lock().unwrap();
            assert_eq!(handles.len(), 3, "Must only allocate 3 unique handles");

            let mut handle_set = HashSet::new();
            for (app, &handle) in handles.iter() {
                assert!(
                    handle >= 10,
                    "Handle for '{}' was {} which is < 10",
                    app,
                    handle
                );
                assert!(
                    handle_set.insert(handle),
                    "Duplicate handle {} allocated!",
                    handle
                );
            }
            assert_eq!(handles.get("cs2.exe"), Some(&10));
            assert_eq!(handles.get("valorant.exe"), Some(&11));
            assert_eq!(handles.get("steam.exe"), Some(&12));
        }

        linux_mgr.flush_lockdown().await.unwrap();
        assert!(linux_mgr.rule_handles.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn test_large_scale_handle_allocation_starts_at_10() {
    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let _ = run_in_unshare_with_eth0("test_large_scale_handle_allocation_starts_at_10");
            return;
        }

        let mgr = LinuxFirewallManager::new();
        let apps: Vec<String> = (0..100).map(|i| format!("unique_game_{}.exe", i)).collect();

        let rules = mgr.apply_lockdown(None, &apps).await.unwrap();
        assert_eq!(rules, 106);

        {
            let handles = mgr.rule_handles.lock().unwrap();
            assert_eq!(handles.len(), 100);

            let mut min_handle = u32::MAX;
            let mut max_handle = 0u32;
            let mut handle_set = HashSet::new();

            for &h in handles.values() {
                min_handle = min_handle.min(h);
                max_handle = max_handle.max(h);
                assert!(handle_set.insert(h));
            }

            assert_eq!(min_handle, 10);
            assert_eq!(max_handle, 109);
            assert_eq!(handle_set.len(), 100);
        }

        mgr.flush_lockdown().await.unwrap();
    }
}

// ============================================================================
// 3. Interface Blocking Validation
// ============================================================================

#[tokio::test]
async fn test_interface_blocking_validation_linux() {
    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let _ = run_in_unshare_with_eth0("test_interface_blocking_validation_linux");
            return;
        }

        let linux_mgr = LinuxFirewallManager::new();

        // 1. None preferred adapter -> blocked_interfaces must be empty
        linux_mgr.apply_lockdown(None, &[]).await.unwrap();
        assert!(linux_mgr.get_blocked_interfaces().await.is_empty());
        linux_mgr.flush_lockdown().await.unwrap();

        // 2. Unknown preferred adapter must be rejected explicitly
        assert!(linux_mgr
            .apply_lockdown(Some("nonexistent_nic_xyz"), &[])
            .await
            .is_err());

        // 3. Valid dummy eth0 must succeed and not be in blocked_interfaces
        linux_mgr.apply_lockdown(Some("eth0"), &[]).await.unwrap();
        let blocked = linux_mgr.get_blocked_interfaces().await;
        assert!(!blocked.contains(&"eth0".to_string()));
        linux_mgr.flush_lockdown().await.unwrap();
        assert!(linux_mgr.get_blocked_interfaces().await.is_empty());
    }
}

// ============================================================================
// 4. IPC Commands Under High Concurrency Stress
// ============================================================================

#[tokio::test]
async fn test_ipc_commands_high_concurrency_stress() {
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

    for h in handles {
        h.await.expect("Concurrent IPC task panicked!");
    }

    let unlock = emergency_unlock()
        .await
        .expect("Emergency unlock must succeed after storm");
    assert!(unlock.success);
    assert!(unlock.cleared);

    let wd = WatchdogEngine::get_or_init();
    assert!(!wd.is_armed());
}

// ============================================================================
// 5. Fault Injection (should_fail) Across All Firewall Managers
// ============================================================================

#[tokio::test]
async fn test_fault_injection_clean_error_handling() {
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
// 6. Unprivileged Fail-Closed Privilege Enforcement
// ============================================================================

#[tokio::test]
async fn test_unprivileged_fail_closed_enforcement() {
    #[cfg(target_os = "linux")]
    if !LinuxNetworkManager::has_net_admin_capability() {
        let linux = LinuxFirewallManager::new();
        assert!(linux
            .apply_lockdown(Some("eth0"), &["test_game.exe".to_string()])
            .await
            .is_err());
        assert!(!linux.is_lockdown_active().await);
        assert!(linux.flush_lockdown().await.is_err());
        assert!(linux.emergency_flush().await.is_err());
        assert_eq!(linux.emergency_flush_calls.load(Ordering::SeqCst), 1);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let win = WindowsFirewallManager::new();
        assert!(win
            .apply_lockdown(Some("Wi-Fi"), &["test_game.exe".to_string()])
            .await
            .is_err());
        assert!(!win.is_lockdown_active().await);
        assert!(win.flush_lockdown().await.is_err());
    }
}
