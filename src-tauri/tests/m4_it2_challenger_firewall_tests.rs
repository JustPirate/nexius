//! Empirical Challenger Test Suite for Milestone 4 Iteration 2
//!
//! Author: challenger_m4_it2_1
//! Objectives:
//! 1. Rule count arithmetic verification across edge cases (empty allowlist, duplicates, preferred present/absent).
//! 2. Verification of `active_kernel_rules_count()`, `tracked_app_handles_count()`, and `total_rules_count()`.
//! 3. Device name resolution logic verification:
//!    - Friendly display name matching an existing adapter (e.g., "Ethernet" -> "eth0").
//!    - Adapter already specified as device ID (e.g., "eth0" -> "eth0").
//!    - Unknown / unrecognized adapter graceful fallback.
//! 4. Windows WFP data structure validation, filter tracking, and lifecycle parity.
//! 5. Multi-threaded concurrency stress testing across all managers.

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use nexus_net_lib::hal::linux::LinuxFirewallManager;
use nexus_net_lib::hal::mock::MockFirewallManager;
use nexus_net_lib::hal::windows::WindowsFirewallManager;
use nexus_net_lib::hal::{get_network_manager, FirewallManager};

// Global synchronization lock for test isolation
static SINGLETON_TEST_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// ============================================================================
// 1. Rule Count Arithmetic Across Edge Cases
// ============================================================================

#[tokio::test]
async fn test_empirical_rule_count_empty_allowlist_variants() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let linux = LinuxFirewallManager::new();
    let win = WindowsFirewallManager::new();
    let mock = MockFirewallManager::new();

    // 1.1 Empty allowlist without preferred adapter (None)
    // Formula: 6 base + 0 preferred + 0 apps = 6
    let l_none = linux.apply_lockdown(None, &[]).await.unwrap();
    let w_none = win.apply_lockdown(None, &[]).await.unwrap();
    let m_none = mock.apply_lockdown(None, &[]).await.unwrap();

    assert_eq!(l_none, 6, "Linux rule count for None + [] must be 6");
    assert_eq!(w_none, 6, "Windows rule count for None + [] must be 6");
    assert_eq!(m_none, 6, "Mock rule count for None + [] must be 6");

    // Verify Linux accessors for None + []
    assert_eq!(linux.active_kernel_rules_count(), 6);
    assert_eq!(linux.tracked_app_handles_count(), 0);
    assert_eq!(linux.total_rules_count(), 6);

    // 1.2 Empty allowlist with preferred adapter (Some("eth0"))
    // Formula: 6 base + 1 preferred + 0 apps = 7
    let l_pref = linux.apply_lockdown(Some("eth0"), &[]).await.unwrap();
    let w_pref = win.apply_lockdown(Some("eth0"), &[]).await.unwrap();
    let m_pref = mock.apply_lockdown(Some("eth0"), &[]).await.unwrap();

    assert_eq!(
        l_pref, 7,
        "Linux rule count for Some(\"eth0\") + [] must be 7"
    );
    assert_eq!(
        w_pref, 7,
        "Windows rule count for Some(\"eth0\") + [] must be 7"
    );
    assert_eq!(
        m_pref, 7,
        "Mock rule count for Some(\"eth0\") + [] must be 7"
    );

    // Verify Linux accessors for Some + []
    assert_eq!(linux.active_kernel_rules_count(), 7);
    assert_eq!(linux.tracked_app_handles_count(), 0);
    assert_eq!(linux.total_rules_count(), 7);

    // 1.3 Empty Vec allocation variant
    let empty_vec: Vec<String> = Vec::new();
    let l_vec = linux.apply_lockdown(None, &empty_vec).await.unwrap();
    assert_eq!(l_vec, 6);
    assert_eq!(linux.total_rules_count(), 6);

    // Cleanup
    linux.flush_lockdown().await.unwrap();
    win.flush_lockdown().await.unwrap();
    mock.flush_lockdown().await.unwrap();
}

#[tokio::test]
async fn test_empirical_rule_count_duplicate_allowlist_stress() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let linux = LinuxFirewallManager::new();
    let win = WindowsFirewallManager::new();
    let mock = MockFirewallManager::new();

    // 2.1 Single entry repeated 1,000 times
    let mut thousand_dups = Vec::with_capacity(1000);
    for _ in 0..1000 {
        thousand_dups.push("valorant.exe".to_string());
    }

    let l_count = linux.apply_lockdown(None, &thousand_dups).await.unwrap();
    let w_count = win.apply_lockdown(None, &thousand_dups).await.unwrap();
    let m_count = mock.apply_lockdown(None, &thousand_dups).await.unwrap();

    // 6 base + 0 preferred + 1 unique app = 7 rules
    assert_eq!(
        l_count, 7,
        "1000 duplicates of 1 app must yield exactly 7 rules on Linux"
    );
    assert_eq!(
        w_count, 7,
        "1000 duplicates of 1 app must yield exactly 7 rules on Windows"
    );
    assert_eq!(
        m_count, 7,
        "1000 duplicates of 1 app must yield exactly 7 rules on Mock"
    );

    // Verify handles count
    assert_eq!(linux.tracked_app_handles_count(), 1);
    assert_eq!(linux.active_kernel_rules_count(), 6);
    assert_eq!(linux.total_rules_count(), 7);

    // Verify handle starts at 10
    {
        let handles = linux.rule_handles.lock().unwrap();
        assert_eq!(handles.get("valorant.exe"), Some(&10));
    }

    // 2.2 5 distinct entries repeated 200 times each (1,000 total items) with preferred adapter
    let mut five_x_200 = Vec::with_capacity(1000);
    let games = ["cs2.exe", "dota2.exe", "r6.exe", "apex.exe", "fortnite.exe"];
    for _ in 0..200 {
        for g in &games {
            five_x_200.push(g.to_string());
        }
    }
    assert_eq!(five_x_200.len(), 1000);

    let l_5x200 = linux
        .apply_lockdown(Some("eth0"), &five_x_200)
        .await
        .unwrap();
    let w_5x200 = win.apply_lockdown(Some("eth0"), &five_x_200).await.unwrap();
    let m_5x200 = mock
        .apply_lockdown(Some("eth0"), &five_x_200)
        .await
        .unwrap();

    // 6 base + 1 preferred + 5 unique apps = 12 rules
    assert_eq!(
        l_5x200, 12,
        "5 distinct apps x 200 must yield 12 rules on Linux"
    );
    assert_eq!(
        w_5x200, 12,
        "5 distinct apps x 200 must yield 12 rules on Windows"
    );
    assert_eq!(
        m_5x200, 12,
        "5 distinct apps x 200 must yield 12 rules on Mock"
    );

    assert_eq!(linux.tracked_app_handles_count(), 5);
    assert_eq!(linux.active_kernel_rules_count(), 7);
    assert_eq!(linux.total_rules_count(), 12);

    // Verify sequential handle assignment: 10, 11, 12, 13, 14
    {
        let handles = linux.rule_handles.lock().unwrap();
        assert_eq!(handles.len(), 5);
        for (i, g) in games.iter().enumerate() {
            assert_eq!(
                handles.get(*g),
                Some(&(10 + i as u32)),
                "Handle for '{}' must be {}",
                g,
                10 + i
            );
        }
    }

    // Cleanup
    linux.flush_lockdown().await.unwrap();
    win.flush_lockdown().await.unwrap();
    mock.flush_lockdown().await.unwrap();
}

#[tokio::test]
async fn test_empirical_rule_count_preferred_adapter_toggle_and_flush_parity() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let linux = LinuxFirewallManager::new();
    let apps = vec!["app1.exe".to_string(), "app2.exe".to_string()];

    // Initial state before apply
    assert!(!linux.is_lockdown_active().await);
    assert_eq!(linux.tracked_app_handles_count(), 0);
    assert_eq!(linux.active_kernel_rules_count(), 6); // base rules definition
    assert_eq!(linux.total_rules_count(), 6);

    // Toggle 1: Preferred adapter Some("eth0") + 2 apps -> 6 + 1 + 2 = 9
    let r1 = linux.apply_lockdown(Some("eth0"), &apps).await.unwrap();
    assert_eq!(r1, 9);
    assert!(linux.is_lockdown_active().await);
    assert_eq!(linux.active_kernel_rules_count(), 7);
    assert_eq!(linux.tracked_app_handles_count(), 2);
    assert_eq!(linux.total_rules_count(), 9);

    // Toggle 2: Preferred adapter None + 2 apps -> 6 + 0 + 2 = 8
    let r2 = linux.apply_lockdown(None, &apps).await.unwrap();
    assert_eq!(r2, 8);
    assert!(linux.is_lockdown_active().await);
    assert_eq!(linux.active_kernel_rules_count(), 6);
    assert_eq!(linux.tracked_app_handles_count(), 2);
    assert_eq!(linux.total_rules_count(), 8);

    // Toggle 3: Preferred adapter Some("wlan0") + 2 apps -> 6 + 1 + 2 = 9
    let r3 = linux.apply_lockdown(Some("wlan0"), &apps).await.unwrap();
    assert_eq!(r3, 9);
    assert_eq!(linux.active_kernel_rules_count(), 7);
    assert_eq!(linux.tracked_app_handles_count(), 2);
    assert_eq!(linux.total_rules_count(), 9);

    // Flush
    let flushed = linux.flush_lockdown().await.unwrap();
    assert_eq!(flushed, 9);
    assert!(!linux.is_lockdown_active().await);
    assert_eq!(linux.tracked_app_handles_count(), 0);
    assert_eq!(linux.active_kernel_rules_count(), 6); // preferred reset to None
    assert_eq!(linux.total_rules_count(), 6);
    assert_eq!(*linux.active_rules_count.lock().unwrap(), 0);
    assert!(linux.rule_handles.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_empirical_rule_count_massive_allowlist_stress() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let linux = LinuxFirewallManager::new();
    let win = WindowsFirewallManager::new();

    // 250 completely distinct application names
    let distinct_apps: Vec<String> = (0..250)
        .map(|i| format!("game_process_{:04}.exe", i))
        .collect();

    let l_rules = linux
        .apply_lockdown(Some("eth0"), &distinct_apps)
        .await
        .unwrap();
    let w_rules = win
        .apply_lockdown(Some("eth0"), &distinct_apps)
        .await
        .unwrap();

    // 6 base + 1 preferred + 250 apps = 257 rules
    assert_eq!(l_rules, 257);
    assert_eq!(w_rules, 257);
    assert_eq!(linux.tracked_app_handles_count(), 250);
    assert_eq!(linux.active_kernel_rules_count(), 7);
    assert_eq!(linux.total_rules_count(), 257);

    // Verify handle IDs range strictly from 10 to 259 with no duplicates
    {
        let handles = linux.rule_handles.lock().unwrap();
        assert_eq!(handles.len(), 250);
        let mut handle_set = HashSet::new();
        for &h in handles.values() {
            assert!(
                (10..=259).contains(&h),
                "Handle {} out of range [10, 259]",
                h
            );
            assert!(handle_set.insert(h), "Duplicate handle {} detected!", h);
        }
        assert_eq!(handle_set.len(), 250);
    }

    linux.flush_lockdown().await.unwrap();
    win.flush_lockdown().await.unwrap();
}

// ============================================================================
// 2. Device Name Resolution Logic
// ============================================================================

#[tokio::test]
async fn test_empirical_device_resolution_friendly_display_name_match() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let net_mgr = get_network_manager();
    let adapters = net_mgr
        .enumerate_adapters()
        .await
        .expect("Must enumerate adapters");
    assert!(
        !adapters.is_empty(),
        "NetworkManager must return at least one adapter"
    );

    let linux = LinuxFirewallManager::new();

    for ad in &adapters {
        // Test with friendly name (ad.name), e.g. "Ethernet" or "Wi-Fi"
        let friendly_name = &ad.name;
        let expected_dev_id = &ad.id;

        let rule_count = linux
            .apply_lockdown(Some(friendly_name), &["game.exe".to_string()])
            .await
            .unwrap();
        assert_eq!(rule_count, 8); // 6 base + 1 pref + 1 app

        // Verify blocked interfaces does NOT contain the preferred adapter's friendly name
        let blocked = linux.get_blocked_interfaces().await;
        assert!(
            !blocked.contains(friendly_name),
            "Blocked interfaces must NOT contain preferred adapter friendly name '{}'",
            friendly_name
        );

        // Verify all other discovered adapters ARE blocked
        for other in &adapters {
            if &other.name != friendly_name && &other.id != friendly_name {
                assert!(
                    blocked.contains(&other.name),
                    "Blocked interfaces must contain other adapter '{}'",
                    other.name
                );
            }
        }

        // Verify script construction: build_nftables_script with resolved device ID
        let script = LinuxFirewallManager::build_nftables_script(
            Some(expected_dev_id),
            &["game.exe".to_string()],
        );
        assert!(
            script.contains(&format!("oifname \"{}\" accept", expected_dev_id)),
            "Script must contain physical device ID '{}'",
            expected_dev_id
        );

        // Flush between iterations
        linux.flush_lockdown().await.unwrap();
    }
}

#[tokio::test]
async fn test_empirical_device_resolution_raw_device_id() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let net_mgr = get_network_manager();
    let adapters = net_mgr
        .enumerate_adapters()
        .await
        .expect("Must enumerate adapters");
    assert!(!adapters.is_empty());

    let linux = LinuxFirewallManager::new();

    for ad in &adapters {
        // Test with raw device ID (ad.id), e.g. "eth0" or "wlan0"
        let raw_dev_id = &ad.id;

        let rule_count = linux.apply_lockdown(Some(raw_dev_id), &[]).await.unwrap();
        assert_eq!(rule_count, 7); // 6 base + 1 pref + 0 apps

        let blocked = linux.get_blocked_interfaces().await;
        // Verify preferred adapter (by name or id) is NOT in blocked
        assert!(
            !blocked.contains(&ad.name),
            "Blocked interfaces must NOT contain preferred adapter name '{}'",
            ad.name
        );
        assert!(
            !blocked.contains(raw_dev_id),
            "Blocked interfaces must NOT contain preferred device ID '{}'",
            raw_dev_id
        );

        // Verify all other adapters are blocked
        for other in &adapters {
            if &other.id != raw_dev_id && &other.name != raw_dev_id {
                assert!(
                    blocked.contains(&other.name),
                    "Blocked interfaces must contain other adapter '{}'",
                    other.name
                );
            }
        }

        // Script must accept raw device ID
        let script = LinuxFirewallManager::build_nftables_script(Some(raw_dev_id), &[]);
        assert!(script.contains(&format!("oifname \"{}\" accept", raw_dev_id)));

        linux.flush_lockdown().await.unwrap();
    }
}

#[tokio::test]
async fn test_empirical_device_resolution_unknown_and_adversarial_inputs() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let net_mgr = get_network_manager();
    let adapters = net_mgr
        .enumerate_adapters()
        .await
        .expect("Must enumerate adapters");

    let linux = LinuxFirewallManager::new();

    let adversarial_adapters = [
        "nonexistent_nic_9999",
        "tun_fake_vpn_zero",
        "",
        "adapter with spaces and punctuation!@#$",
        "veth_1234567890_abcdefghij_oversized_ifname",
        "Интерфейс_1",
        "🎮_NIC",
    ];

    for unknown_pref in &adversarial_adapters {
        // apply_lockdown must NOT panic, must gracefully fall back to the string
        let res = linux
            .apply_lockdown(Some(unknown_pref), &["test_game.exe".to_string()])
            .await;
        assert!(
            res.is_ok(),
            "apply_lockdown must succeed for input '{}'",
            unknown_pref
        );

        let count = res.unwrap();
        assert_eq!(
            count,
            8, // 6 base + 1 pref + 1 app
            "Rule count for unknown adapter '{}' must be 8",
            unknown_pref
        );

        // Since unknown_pref does not match any real adapter name or id, ALL enumerated adapters must be blocked
        let blocked = linux.get_blocked_interfaces().await;
        for ad in &adapters {
            if ad.name != *unknown_pref && ad.id != *unknown_pref {
                assert!(
                    blocked.contains(&ad.name),
                    "All real adapters must be blocked when preferred adapter is unrecognized '{}'",
                    unknown_pref
                );
            }
        }

        // Script generation must contain the exact fallback string without error
        let script = LinuxFirewallManager::build_nftables_script(
            Some(unknown_pref),
            &["test_game.exe".to_string()],
        );
        assert!(
            script.contains(&format!("oifname \"{}\" accept", unknown_pref)),
            "Script must contain verbatim fallback string '{}'",
            unknown_pref
        );

        linux.flush_lockdown().await.unwrap();
    }
}

// ============================================================================
// 3. Windows WFP Data Structures, Tracking & State Parity
// ============================================================================

#[tokio::test]
async fn test_empirical_windows_wfp_data_structures_and_filter_tracking() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let win = WindowsFirewallManager::new();

    // 3.1 Initial state assertions
    assert!(!win.is_lockdown_active().await);
    assert_eq!(*win.active_rules_count.lock().unwrap(), 0);
    assert!(win.installed_filter_ids.lock().unwrap().is_empty());
    assert!(win.rule_handles.lock().unwrap().is_empty());
    assert!(win.blocked_interfaces.lock().unwrap().is_empty());
    assert_eq!(win.enable_calls.load(Ordering::SeqCst), 0);
    assert_eq!(win.disable_calls.load(Ordering::SeqCst), 0);
    assert_eq!(win.emergency_flush_calls.load(Ordering::SeqCst), 0);

    // 3.2 Apply lockdown with duplicate applications
    let apps = vec![
        "cs2.exe".to_string(),
        "valorant.exe".to_string(),
        "cs2.exe".to_string(),      // duplicate
        "valorant.exe".to_string(), // duplicate
    ];

    let rules = win.apply_lockdown(Some("Wi-Fi"), &apps).await.unwrap();
    // 6 base + 1 preferred + 2 unique apps = 9 rules
    assert_eq!(rules, 9);
    assert!(win.is_lockdown_active().await);
    assert_eq!(win.enable_calls.load(Ordering::SeqCst), 1);
    assert_eq!(*win.active_rules_count.lock().unwrap(), 9);

    // Verify handle IDs start at 10 and allocate sequentially
    {
        let handles = win.rule_handles.lock().unwrap();
        assert_eq!(handles.len(), 2);
        assert_eq!(handles.get("cs2.exe"), Some(&10));
        assert_eq!(handles.get("valorant.exe"), Some(&11));
    }

    // 3.3 Flush lockdown and verify complete resource deallocation
    let flushed = win.flush_lockdown().await.unwrap();
    assert_eq!(flushed, 9);
    assert!(!win.is_lockdown_active().await);
    assert_eq!(win.disable_calls.load(Ordering::SeqCst), 1);
    assert_eq!(*win.active_rules_count.lock().unwrap(), 0);
    assert!(win.installed_filter_ids.lock().unwrap().is_empty());
    assert!(win.rule_handles.lock().unwrap().is_empty());
    assert!(win.blocked_interfaces.lock().unwrap().is_empty());

    // 3.4 Double-flush idempotency
    let double_flushed = win.flush_lockdown().await.unwrap();
    assert_eq!(double_flushed, 4); // fallback minimum purge count
    assert!(!win.is_lockdown_active().await);
    assert_eq!(win.disable_calls.load(Ordering::SeqCst), 2);

    // 3.5 Emergency flush counter and action
    let emerg = win.emergency_flush().await.unwrap();
    assert_eq!(emerg, 4);
    assert_eq!(win.emergency_flush_calls.load(Ordering::SeqCst), 1);
    assert_eq!(win.disable_calls.load(Ordering::SeqCst), 3);
}

// ============================================================================
// 4. High Concurrency & Multi-Threaded Stress Testing
// ============================================================================

#[tokio::test]
async fn test_empirical_concurrent_lockdown_and_resolution_stress() {
    let _lock = SINGLETON_TEST_MUTEX.lock().await;

    let linux = std::sync::Arc::new(LinuxFirewallManager::new());
    let win = std::sync::Arc::new(WindowsFirewallManager::new());

    let mut tasks = Vec::new();

    // Spawn 80 concurrent operations alternating between apply, accessors, and flush
    for i in 0..80 {
        let l_mgr = linux.clone();
        let w_mgr = win.clone();

        let task = tokio::spawn(async move {
            let pref = match i % 4 {
                0 => Some("Ethernet"),
                1 => Some("Wi-Fi"),
                2 => Some("eth0"),
                _ => None,
            };
            let apps = vec![
                format!("game_{}.exe", i % 5),
                format!("game_{}.exe", (i + 1) % 5),
            ];

            if i % 3 == 0 {
                // Apply lockdown
                let _ = l_mgr.apply_lockdown(pref, &apps).await;
                let _ = w_mgr.apply_lockdown(pref, &apps).await;
            } else if i % 3 == 1 {
                // Accessors check
                let k = l_mgr.active_kernel_rules_count();
                let a = l_mgr.tracked_app_handles_count();
                let t = l_mgr.total_rules_count();
                assert_eq!(t, k + a, "Accessors invariant violated during concurrency!");
            } else {
                // Flush lockdown
                let _ = l_mgr.flush_lockdown().await;
                let _ = w_mgr.flush_lockdown().await;
            }
        });
        tasks.push(task);
    }

    for t in tasks {
        t.await.expect("Concurrent task panicked");
    }

    // Explicit recovery and sanity check after concurrency storm
    linux.flush_lockdown().await.unwrap();
    win.flush_lockdown().await.unwrap();

    assert!(!linux.is_lockdown_active().await);
    assert!(!win.is_lockdown_active().await);
    assert_eq!(linux.tracked_app_handles_count(), 0);
    assert_eq!(linux.active_kernel_rules_count(), 6);
    assert_eq!(linux.total_rules_count(), 6);
}
