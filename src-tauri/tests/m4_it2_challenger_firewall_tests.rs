//! Empirical Challenger Test Suite for Milestone 4 Iteration 2
//!
//! Objectives:
//! 1. Rule count arithmetic verification inside real `unshare -r -n` kernel namespaces.
//! 2. Verification of `active_kernel_rules_count()`, `tracked_app_handles_count()`, and `total_rules_count()`.
//! 3. Device name resolution and input injection rejection.
//! 4. WindowsFirewallManager non-Windows fail-closed behavior & data structures.
//! 5. Multi-threaded concurrency stress testing.

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use nexus_net_lib::hal::linux::LinuxFirewallManager;
#[cfg(target_os = "linux")]
use nexus_net_lib::hal::linux::LinuxNetworkManager;
use nexus_net_lib::hal::windows::WindowsFirewallManager;
use nexus_net_lib::hal::{get_network_manager, FirewallManager};

static SINGLETON_TEST_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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
// 1. Rule Count Arithmetic Across Edge Cases (unshare -r -n)
// ============================================================================

#[tokio::test]
async fn test_empirical_rule_count_empty_allowlist_variants() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let unpriv = LinuxFirewallManager::new();
            assert!(
                unpriv.apply_lockdown(None, &[]).await.is_err(),
                "Unprivileged apply_lockdown must fail closed"
            );
            assert!(
                unpriv.flush_lockdown().await.is_err(),
                "Unprivileged flush_lockdown must fail closed"
            );
            assert!(!unpriv.is_lockdown_active().await);
            let _ = run_in_unshare_with_eth0("test_empirical_rule_count_empty_allowlist_variants");
            return;
        }

        let linux = LinuxFirewallManager::new();

        let l_none = linux.apply_lockdown(None, &[]).await.unwrap();
        assert_eq!(l_none, 6, "Linux rule count for None + [] must be 6");
        assert_eq!(linux.active_kernel_rules_count(), 6);
        assert_eq!(linux.tracked_app_handles_count(), 0);
        assert_eq!(linux.total_rules_count(), 6);

        let l_pref = linux.apply_lockdown(Some("eth0"), &[]).await.unwrap();
        assert_eq!(
            l_pref, 7,
            "Linux rule count for Some(\"eth0\") + [] must be 7"
        );
        assert_eq!(linux.active_kernel_rules_count(), 7);
        assert_eq!(linux.tracked_app_handles_count(), 0);
        assert_eq!(linux.total_rules_count(), 7);

        let empty_vec: Vec<String> = Vec::new();
        let l_vec = linux.apply_lockdown(None, &empty_vec).await.unwrap();
        assert_eq!(l_vec, 6);
        assert_eq!(linux.total_rules_count(), 6);

        linux.flush_lockdown().await.unwrap();
    }
}

#[tokio::test]
async fn test_empirical_rule_count_duplicate_allowlist_stress() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let unpriv = LinuxFirewallManager::new();
            assert!(
                unpriv
                    .apply_lockdown(None, &["valorant.exe".to_string()])
                    .await
                    .is_err(),
                "Unprivileged apply_lockdown must fail closed"
            );
            assert!(
                unpriv.flush_lockdown().await.is_err(),
                "Unprivileged flush_lockdown must fail closed"
            );
            let _ =
                run_in_unshare_with_eth0("test_empirical_rule_count_duplicate_allowlist_stress");
            return;
        }

        let linux = LinuxFirewallManager::new();

        let thousand_dups = vec!["valorant.exe".to_string(); 1000];
        let l_count = linux.apply_lockdown(None, &thousand_dups).await.unwrap();
        assert_eq!(l_count, 7);
        assert_eq!(linux.tracked_app_handles_count(), 1);
        assert_eq!(linux.active_kernel_rules_count(), 6);
        assert_eq!(linux.total_rules_count(), 7);

        {
            let handles = linux.rule_handles.lock().unwrap();
            assert_eq!(handles.get("valorant.exe"), Some(&10));
        }

        let mut five_x_200 = Vec::with_capacity(1000);
        let games = ["cs2.exe", "dota2.exe", "r6.exe", "apex.exe", "fortnite.exe"];
        for _ in 0..200 {
            for g in &games {
                five_x_200.push(g.to_string());
            }
        }
        let l_5x200 = linux
            .apply_lockdown(Some("eth0"), &five_x_200)
            .await
            .unwrap();
        assert_eq!(l_5x200, 12);
        assert_eq!(linux.tracked_app_handles_count(), 5);
        assert_eq!(linux.active_kernel_rules_count(), 7);
        assert_eq!(linux.total_rules_count(), 12);

        {
            let handles = linux.rule_handles.lock().unwrap();
            for (i, g) in games.iter().enumerate() {
                assert_eq!(handles.get(*g), Some(&(10 + i as u32)));
            }
        }

        linux.flush_lockdown().await.unwrap();
    }
}

#[tokio::test]
async fn test_empirical_rule_count_preferred_adapter_toggle_and_flush_parity() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let unpriv = LinuxFirewallManager::new();
            assert!(
                unpriv
                    .apply_lockdown(Some("eth0"), &["app1.exe".to_string()])
                    .await
                    .is_err(),
                "Unprivileged apply_lockdown must fail closed"
            );
            assert!(
                unpriv.flush_lockdown().await.is_err(),
                "Unprivileged flush_lockdown must fail closed"
            );
            let _ = run_in_unshare_with_eth0(
                "test_empirical_rule_count_preferred_adapter_toggle_and_flush_parity",
            );
            return;
        }

        let linux = LinuxFirewallManager::new();
        let apps = vec!["app1.exe".to_string(), "app2.exe".to_string()];

        assert!(!linux.is_lockdown_active().await);
        assert_eq!(linux.tracked_app_handles_count(), 0);
        assert_eq!(linux.active_kernel_rules_count(), 6);
        assert_eq!(linux.total_rules_count(), 6);

        let r1 = linux.apply_lockdown(Some("eth0"), &apps).await.unwrap();
        assert_eq!(r1, 9);
        assert!(linux.is_lockdown_active().await);
        assert_eq!(linux.active_kernel_rules_count(), 7);
        assert_eq!(linux.tracked_app_handles_count(), 2);
        assert_eq!(linux.total_rules_count(), 9);

        let r2 = linux.apply_lockdown(None, &apps).await.unwrap();
        assert_eq!(r2, 8);
        assert_eq!(linux.active_kernel_rules_count(), 6);
        assert_eq!(linux.tracked_app_handles_count(), 2);
        assert_eq!(linux.total_rules_count(), 8);

        let flushed = linux.flush_lockdown().await.unwrap();
        assert_eq!(flushed, 8);
        assert!(!linux.is_lockdown_active().await);
        assert_eq!(linux.tracked_app_handles_count(), 0);
        assert_eq!(linux.active_kernel_rules_count(), 6);
        assert_eq!(linux.total_rules_count(), 6);
        assert_eq!(*linux.active_rules_count.lock().unwrap(), 0);
        assert!(linux.rule_handles.lock().unwrap().is_empty());

        // Flushing when already empty returns 0 (never fabricated count)
        assert_eq!(linux.flush_lockdown().await.unwrap(), 0);
    }
}

#[tokio::test]
async fn test_empirical_rule_count_massive_allowlist_stress() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let unpriv = LinuxFirewallManager::new();
            assert!(
                unpriv
                    .apply_lockdown(Some("eth0"), &["game_0.exe".to_string()])
                    .await
                    .is_err(),
                "Unprivileged apply_lockdown must fail closed"
            );
            assert!(
                unpriv.flush_lockdown().await.is_err(),
                "Unprivileged flush_lockdown must fail closed"
            );
            let _ = run_in_unshare_with_eth0("test_empirical_rule_count_massive_allowlist_stress");
            return;
        }

        let linux = LinuxFirewallManager::new();
        let distinct_apps: Vec<String> = (0..250)
            .map(|i| format!("game_process_{:04}.exe", i))
            .collect();

        let l_rules = linux
            .apply_lockdown(Some("eth0"), &distinct_apps)
            .await
            .unwrap();
        assert_eq!(l_rules, 257);
        assert_eq!(linux.tracked_app_handles_count(), 250);
        assert_eq!(linux.active_kernel_rules_count(), 7);
        assert_eq!(linux.total_rules_count(), 257);

        {
            let handles = linux.rule_handles.lock().unwrap();
            let mut handle_set = HashSet::new();
            for &h in handles.values() {
                assert!((10..=259).contains(&h));
                assert!(handle_set.insert(h));
            }
            assert_eq!(handle_set.len(), 250);
        }

        linux.flush_lockdown().await.unwrap();
    }
}

// ============================================================================
// 2. Device Name Resolution & Injection Validation
// ============================================================================

#[tokio::test]
async fn test_empirical_device_resolution_and_rejection() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    #[cfg(target_os = "linux")]
    {
        if !LinuxNetworkManager::has_net_admin_capability() {
            let unpriv = LinuxFirewallManager::new();
            assert!(
                unpriv
                    .apply_lockdown(Some("nonexistent_nic_9999"), &["game.exe".to_string()])
                    .await
                    .is_err(),
                "Unprivileged/unknown adapter apply_lockdown must fail closed"
            );
            assert!(LinuxFirewallManager::build_nftables_script_with_uids(
                Some("eth0\"; drop table;"),
                &[],
                &[]
            )
            .is_err());
            let _ = run_in_unshare_with_eth0("test_empirical_device_resolution_and_rejection");
            return;
        }

        let net_mgr = get_network_manager();
        let adapters = net_mgr.enumerate_adapters().await.unwrap();
        let linux = LinuxFirewallManager::new();

        for ad in &adapters {
            let count = linux
                .apply_lockdown(Some(&ad.name), &["game.exe".to_string()])
                .await
                .unwrap();
            assert_eq!(count, 8);
            let blocked = linux.get_blocked_interfaces().await;
            assert!(!blocked.contains(&ad.name));
            linux.flush_lockdown().await.unwrap();
        }

        let adversarial_adapters = [
            "nonexistent_nic_9999",
            "",
            "eth0\"; drop table;",
            "veth_1234567890_abcdefghij_oversized_ifname",
        ];

        for bad in &adversarial_adapters {
            assert!(
                linux
                    .apply_lockdown(Some(bad), &["test_game.exe".to_string()])
                    .await
                    .is_err(),
                "Invalid/unknown adapter '{}' must be rejected",
                bad
            );
            assert!(
                LinuxFirewallManager::build_nftables_script_with_uids(Some(bad), &[], &[]).is_err()
            );
        }
    }
}

// ============================================================================
// 3. Windows WFP Manager State & Non-Windows Fail-Closed Contract
// ============================================================================

#[tokio::test]
async fn test_empirical_windows_wfp_data_structures_and_fail_closed() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let win = WindowsFirewallManager::new();
    assert!(!win.is_lockdown_active().await);
    assert_eq!(*win.active_rules_count.lock().unwrap(), 0);
    assert!(win.installed_filter_ids.lock().unwrap().is_empty());
    assert!(win.rule_handles.lock().unwrap().is_empty());
    assert!(win.blocked_interfaces.lock().unwrap().is_empty());
    assert_eq!(win.enable_calls.load(Ordering::SeqCst), 0);
    assert_eq!(win.disable_calls.load(Ordering::SeqCst), 0);
    assert_eq!(win.emergency_flush_calls.load(Ordering::SeqCst), 0);

    #[cfg(not(target_os = "windows"))]
    {
        let apps = vec!["cs2.exe".to_string()];
        assert!(win.apply_lockdown(Some("Wi-Fi"), &apps).await.is_err());
        assert!(win.flush_lockdown().await.is_err());
        assert!(!win.is_lockdown_active().await);
    }
}

// ============================================================================
// 4. High Concurrency & Multi-Threaded Stress Testing
// ============================================================================

#[tokio::test]
async fn test_empirical_concurrent_lockdown_and_resolution_stress() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let linux = std::sync::Arc::new(LinuxFirewallManager::new());
    let mut tasks = Vec::new();

    for i in 0..80 {
        let l_mgr = linux.clone();
        let task = tokio::spawn(async move {
            let apps = vec![
                format!("game_{}.exe", i % 5),
                format!("game_{}.exe", (i + 1) % 5),
            ];
            if i % 3 == 0 {
                let res = l_mgr.apply_lockdown(None, &apps).await;
                #[cfg(target_os = "linux")]
                if !LinuxNetworkManager::has_net_admin_capability() {
                    assert!(res.is_err(), "Unprivileged apply_lockdown must fail closed");
                }
            } else if i % 3 == 1 {
                let k = l_mgr.active_kernel_rules_count();
                let a = l_mgr.tracked_app_handles_count();
                let t = l_mgr.total_rules_count();
                assert_eq!(t, k + a);
            } else {
                let res = l_mgr.flush_lockdown().await;
                #[cfg(target_os = "linux")]
                if !LinuxNetworkManager::has_net_admin_capability() {
                    assert!(res.is_err(), "Unprivileged flush_lockdown must fail closed");
                }
            }
        });
        tasks.push(task);
    }

    for t in tasks {
        t.await.expect("Concurrent task panicked");
    }

    assert!(!linux.is_lockdown_active().await || LinuxNetworkManager::has_net_admin_capability());
}
