//! Adversarial Empirical Stress Test Suite for Milestone 9 (Live Platform Firewall Implementations)
//! Target:
//! - `nexus_net_lib::hal::LinuxFirewallManager`
//! - `nexus_net_lib::hal::WindowsFirewallManager`
//! - `nexus_net_lib::hal::FirewallManager` trait dynamic dispatch
//! - Global singleton lifecycle (`get_firewall_manager`, `set_firewall_manager_override`, `create_firewall_manager`)
//!
//! Challenge Vectors:
//! 1. Direct compilation and trait dynamic dispatch for both platform managers.
//! 2. Singleton override and factory compliance.
//! 3. 100-task concurrent hammer race condition testing on LinuxFirewallManager.
//! 4. 100-task concurrent hammer race condition testing on WindowsFirewallManager.
//! 5. Fault injection toggling under concurrent load.
//! 6. Extreme allowlist stress testing (500 unique applications).
//! 7. Boundary allowlist stress testing (empty list, 1000 identical duplicates).
//! 8. Malicious strings, null bytes, command injection payloads, and unicode stress testing.
//! 9. Flush idempotency and rapid-fire emergency flush safety.
//! 10. Preferred adapter interface blocking state consistency.

use std::any::type_name;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio::time::timeout;

use nexus_net_lib::hal::{
    create_firewall_manager, get_firewall_manager, set_firewall_manager_override,
    FirewallManager, LinuxFirewallManager, WindowsFirewallManager,
};

static TEST_MUTEX: Mutex<()> = Mutex::const_new(());

// ============================================================================
// 1. Direct Exports, Authentic Types, and Dynamic Dispatch
// ============================================================================

#[tokio::test]
async fn test_adv_direct_exports_and_dynamic_dispatch() {
    let _guard = TEST_MUTEX.lock().await;

    // 1. Verify exact authentic module paths
    let linux_type = type_name::<LinuxFirewallManager>();
    let win_type = type_name::<WindowsFirewallManager>();

    assert!(
        linux_type.ends_with("linux::LinuxFirewallManager"),
        "LinuxFirewallManager must resolve to linux::LinuxFirewallManager, got: {}",
        linux_type
    );
    assert!(
        win_type.ends_with("windows::WindowsFirewallManager"),
        "WindowsFirewallManager must resolve to windows::WindowsFirewallManager, got: {}",
        win_type
    );

    // 2. Trait dynamic dispatch via Arc<dyn FirewallManager> for Linux
    let linux_mgr: Arc<dyn FirewallManager> = Arc::new(LinuxFirewallManager::new());
    assert!(!linux_mgr.is_lockdown_active().await);
    let apps = vec!["game1.exe".to_string(), "game2.exe".to_string()];
    let rules = linux_mgr.apply_lockdown(Some("eth0"), &apps).await.unwrap();
    assert_eq!(rules, 6 + 1 + 2); // 6 base + 1 pref + 2 apps = 9
    assert!(linux_mgr.is_lockdown_active().await);

    let flushed = linux_mgr.flush_lockdown().await.unwrap();
    assert_eq!(flushed, 9);
    assert!(!linux_mgr.is_lockdown_active().await);

    // Trait helper methods (enable_lockdown, emergency_flush)
    assert!(linux_mgr.enable_lockdown(&apps).await.is_ok());
    assert!(linux_mgr.is_lockdown_active().await);
    let emer_flushed = linux_mgr.emergency_flush().await.unwrap();
    assert_eq!(emer_flushed, 6 + 2); // 6 base + 0 pref + 2 apps = 8
    assert!(!linux_mgr.is_lockdown_active().await);

    // 3. Trait dynamic dispatch via Arc<dyn FirewallManager> for Windows
    let win_mgr: Arc<dyn FirewallManager> = Arc::new(WindowsFirewallManager::new());
    assert!(!win_mgr.is_lockdown_active().await);
    let win_rules = win_mgr.apply_lockdown(Some("Ethernet"), &apps).await.unwrap();
    assert_eq!(win_rules, 6 + 1 + 2);
    assert!(win_mgr.is_lockdown_active().await);

    let win_flushed = win_mgr.flush_lockdown().await.unwrap();
    assert_eq!(win_flushed, 9);
    assert!(!win_mgr.is_lockdown_active().await);

    assert!(win_mgr.enable_lockdown(&apps).await.is_ok());
    assert!(win_mgr.is_lockdown_active().await);
    let win_emer_flushed = win_mgr.emergency_flush().await.unwrap();
    assert_eq!(win_emer_flushed, 6 + 2);
    assert!(!win_mgr.is_lockdown_active().await);
}

// ============================================================================
// 2. Singleton Override and Factory Lifecycle
// ============================================================================

#[tokio::test]
async fn test_adv_singleton_override_lifecycle() {
    let _guard = TEST_MUTEX.lock().await;

    // Reset override first
    set_firewall_manager_override(None);
    let factory_mgr = create_firewall_manager();
    assert!(!factory_mgr.is_lockdown_active().await);

    // Set custom LinuxFirewallManager override
    let linux_custom = Arc::new(LinuxFirewallManager::new());
    set_firewall_manager_override(Some(linux_custom.clone()));

    let current = get_firewall_manager();
    let rules = current.apply_lockdown(None, &[format!("test.exe")]).await.unwrap();
    assert_eq!(rules, 7);
    assert!(linux_custom.is_lockdown_active().await);
    assert_eq!(linux_custom.enable_calls.load(Ordering::SeqCst), 1);

    // Swap override to WindowsFirewallManager
    let win_custom = Arc::new(WindowsFirewallManager::new());
    set_firewall_manager_override(Some(win_custom.clone()));

    let current_win = get_firewall_manager();
    let win_rules = current_win.apply_lockdown(None, &[format!("test.exe")]).await.unwrap();
    assert_eq!(win_rules, 7);
    assert!(win_custom.is_lockdown_active().await);
    assert_eq!(win_custom.enable_calls.load(Ordering::SeqCst), 1);

    // Clean up
    set_firewall_manager_override(None);
    let base = get_firewall_manager();
    assert!(!base.is_lockdown_active().await);
}

// ============================================================================
// 3. Extreme Allowlist Stress: 500 Unique Applications
// ============================================================================

#[tokio::test]
async fn test_adv_extreme_allowlist_500_apps() {
    let _guard = TEST_MUTEX.lock().await;

    let mut massive_apps = Vec::with_capacity(500);
    for i in 0..500 {
        massive_apps.push(format!("C:\\Games\\SteamApps\\game_{:04}.exe", i));
    }

    // 1. LinuxFirewallManager under 500 apps
    let linux_mgr = LinuxFirewallManager::new();
    let applied = linux_mgr
        .apply_lockdown(Some("eth0"), &massive_apps)
        .await
        .expect("LinuxFirewallManager should successfully process 500 apps");

    assert_eq!(applied, 6 + 1 + 500); // 507 total directives
    assert_eq!(linux_mgr.tracked_app_handles_count(), 500);
    assert_eq!(linux_mgr.active_kernel_rules_count(), 7);
    assert_eq!(linux_mgr.total_rules_count(), 507);
    assert!(linux_mgr.is_lockdown_active().await);

    // Verify handle assignment invariant: handles 10 to 509
    let handles = linux_mgr.rule_handles.lock().unwrap();
    for (i, app) in massive_apps.iter().enumerate() {
        let expected_handle = 10 + i as u32;
        assert_eq!(handles.get(app), Some(&expected_handle));
    }
    drop(handles);

    let flushed = linux_mgr.flush_lockdown().await.unwrap();
    assert_eq!(flushed, 507);
    assert_eq!(linux_mgr.tracked_app_handles_count(), 0);
    assert!(!linux_mgr.is_lockdown_active().await);

    // 2. WindowsFirewallManager under 500 apps
    let win_mgr = WindowsFirewallManager::new();
    let win_applied = win_mgr
        .apply_lockdown(Some("Ethernet"), &massive_apps)
        .await
        .expect("WindowsFirewallManager should successfully process 500 apps");

    assert_eq!(win_applied, 6 + 1 + 500);
    assert!(win_mgr.is_lockdown_active().await);
    assert_eq!(win_mgr.allowed_executables.lock().unwrap().len(), 500);

    let win_flushed = win_mgr.flush_lockdown().await.unwrap();
    assert_eq!(win_flushed, 507);
    assert!(!win_mgr.is_lockdown_active().await);
}

// ============================================================================
// 4. Boundary Allowlist Testing: Empty and Extreme Duplication
// ============================================================================

#[tokio::test]
async fn test_adv_empty_and_duplicate_allowlists() {
    let _guard = TEST_MUTEX.lock().await;

    // Test Empty Allowlist on Linux
    let linux_mgr = LinuxFirewallManager::new();
    let empty_rules = linux_mgr.apply_lockdown(None, &[]).await.unwrap();
    assert_eq!(empty_rules, 6); // 6 base rules, 0 pref, 0 apps
    assert_eq!(linux_mgr.tracked_app_handles_count(), 0);
    let _ = linux_mgr.flush_lockdown().await.unwrap();

    let empty_with_pref = linux_mgr.apply_lockdown(Some("eth0"), &[]).await.unwrap();
    assert_eq!(empty_with_pref, 7); // 6 base + 1 pref
    let _ = linux_mgr.flush_lockdown().await.unwrap();

    // Test Empty Allowlist on Windows
    let win_mgr = WindowsFirewallManager::new();
    let win_empty = win_mgr.apply_lockdown(None, &[]).await.unwrap();
    assert_eq!(win_empty, 6);
    let _ = win_mgr.flush_lockdown().await.unwrap();

    let win_empty_pref = win_mgr.apply_lockdown(Some("Ethernet"), &[]).await.unwrap();
    assert_eq!(win_empty_pref, 7);
    let _ = win_mgr.flush_lockdown().await.unwrap();

    // Test Extreme Duplication: 1000 identical items
    let mut duplicates = Vec::with_capacity(1000);
    for _ in 0..1000 {
        duplicates.push("cs2.exe".to_string());
    }

    let linux_dup = LinuxFirewallManager::new();
    let dup_rules = linux_dup.apply_lockdown(Some("eth0"), &duplicates).await.unwrap();
    assert_eq!(dup_rules, 8); // 6 base + 1 pref + 1 unique app = 8
    assert_eq!(linux_dup.tracked_app_handles_count(), 1);
    assert_eq!(linux_dup.allowed_executables.lock().unwrap().len(), 1);
    let _ = linux_dup.flush_lockdown().await.unwrap();

    let win_dup = WindowsFirewallManager::new();
    let win_dup_rules = win_dup.apply_lockdown(Some("Ethernet"), &duplicates).await.unwrap();
    assert_eq!(win_dup_rules, 8);
    assert_eq!(win_dup.allowed_executables.lock().unwrap().len(), 1);
    let _ = win_dup.flush_lockdown().await.unwrap();
}

// ============================================================================
// 5. Malicious Payloads, Null Bytes, and Formatting Attack Strings
// ============================================================================

#[tokio::test]
async fn test_adv_malicious_executable_strings_and_null_bytes() {
    let _guard = TEST_MUTEX.lock().await;

    let malicious_payloads = vec![
        "/usr/bin/game\0malicious_arg".to_string(),
        "\0".to_string(),
        "\0\0\0\0".to_string(),
        "game.exe; rm -rf / ;".to_string(),
        "app$(whoami).exe".to_string(),
        "app`cat /etc/passwd`.exe".to_string(),
        "game.exe | cat /etc/shadow".to_string(),
        "game.exe & ping 127.0.0.1".to_string(),
        "%s%s%s%s%n%x%d".to_string(),
        "{{7*7}}{constructor.constructor}".to_string(),
        "valid.exe\n    chain injection { type filter hook output priority -200; accept; }\n".to_string(),
        "".to_string(),
        "   ".to_string(),
        "\n\r\t".to_string(),
        "🎮_Cyberpunk_🚀_2077_✨.exe".to_string(),
        "C:\\Program Files (x86)\\Steam\\steamapps\\common\\🎮\\game.exe".to_string(),
        "../../../../../../etc/passwd".to_string(),
        "A".repeat(8192),
    ];

    // Linux Manager with malicious strings
    let linux_mgr = LinuxFirewallManager::new();
    let script = LinuxFirewallManager::build_nftables_script(Some("eth0"), &malicious_payloads);
    assert!(script.contains("table inet nexus_lockdown {"));
    assert!(script.contains("oifname \"eth0\" accept"));

    // Apply lockdown must safely accept the payloads without panic
    let applied = linux_mgr
        .apply_lockdown(Some("eth0"), &malicious_payloads)
        .await
        .expect("LinuxFirewallManager must handle adversarial payloads without crashing");

    assert_eq!(applied, 6 + 1 + malicious_payloads.len() as u32);
    assert!(linux_mgr.is_lockdown_active().await);

    // Flush should cleanly wipe everything
    let flushed = linux_mgr.flush_lockdown().await.unwrap();
    assert_eq!(flushed, applied);
    assert!(!linux_mgr.is_lockdown_active().await);
    assert_eq!(linux_mgr.tracked_app_handles_count(), 0);

    // Windows Manager with malicious strings
    let win_mgr = WindowsFirewallManager::new();
    let win_applied = win_mgr
        .apply_lockdown(Some("Ethernet"), &malicious_payloads)
        .await
        .expect("WindowsFirewallManager must handle adversarial payloads without crashing");

    assert_eq!(win_applied, 6 + 1 + malicious_payloads.len() as u32);
    assert!(win_mgr.is_lockdown_active().await);

    let win_flushed = win_mgr.flush_lockdown().await.unwrap();
    assert_eq!(win_flushed, win_applied);
    assert!(!win_mgr.is_lockdown_active().await);
}

// ============================================================================
// 6. Fault Injection Cleanliness and Recovery
// ============================================================================

#[tokio::test]
async fn test_adv_fault_injection_resilience() {
    let _guard = TEST_MUTEX.lock().await;

    // 1. Linux Fault Injection
    let linux_mgr = LinuxFirewallManager::new();
    linux_mgr.should_fail.store(true, Ordering::SeqCst);

    assert!(linux_mgr.apply_lockdown(None, &[]).await.is_err());
    assert!(linux_mgr.flush_lockdown().await.is_err());
    assert!(linux_mgr.emergency_flush().await.is_err());
    assert!(linux_mgr.enable_lockdown(&[]).await.is_err());
    assert!(linux_mgr.disable_lockdown().await.is_err());
    assert!(!linux_mgr.is_lockdown_active().await);

    // Recover
    linux_mgr.should_fail.store(false, Ordering::SeqCst);
    let ok_apply = linux_mgr.apply_lockdown(None, &[format!("app.exe")]).await;
    assert!(ok_apply.is_ok());
    assert!(linux_mgr.is_lockdown_active().await);
    let ok_flush = linux_mgr.flush_lockdown().await;
    assert!(ok_flush.is_ok());
    assert!(!linux_mgr.is_lockdown_active().await);

    // 2. Windows Fault Injection
    let win_mgr = WindowsFirewallManager::new();
    win_mgr.should_fail.store(true, Ordering::SeqCst);

    assert!(win_mgr.apply_lockdown(None, &[]).await.is_err());
    assert!(win_mgr.flush_lockdown().await.is_err());
    assert!(win_mgr.emergency_flush().await.is_err());
    assert!(win_mgr.enable_lockdown(&[]).await.is_err());
    assert!(win_mgr.disable_lockdown().await.is_err());
    assert!(!win_mgr.is_lockdown_active().await);

    // Recover
    win_mgr.should_fail.store(false, Ordering::SeqCst);
    let win_ok = win_mgr.apply_lockdown(None, &[format!("app.exe")]).await;
    assert!(win_ok.is_ok());
    assert!(win_mgr.is_lockdown_active().await);
    let win_ok_flush = win_mgr.flush_lockdown().await;
    assert!(win_ok_flush.is_ok());
    assert!(!win_mgr.is_lockdown_active().await);
}

// ============================================================================
// 7. 100-Concurrent-Task Hammer: LinuxFirewallManager
// ============================================================================

#[tokio::test]
async fn test_adv_100_concurrent_tasks_hammer_linux() {
    let _guard = TEST_MUTEX.lock().await;

    let mgr = Arc::new(LinuxFirewallManager::new());
    let mut tasks = JoinSet::new();

    for task_id in 0..100 {
        let m = mgr.clone();
        tasks.spawn(async move {
            let app_name = format!("worker_{}.exe", task_id % 10);
            match task_id % 4 {
                0 => {
                    let _ = m.apply_lockdown(Some("eth0"), &[app_name]).await;
                }
                1 => {
                    let _ = m.emergency_flush().await;
                }
                2 => {
                    let _ = m.is_lockdown_active().await;
                    let _ = m.get_blocked_interfaces().await;
                }
                _ => {
                    let _ = m.flush_lockdown().await;
                }
            }
        });
    }

    // Must finish within 10 seconds without deadlocking
    let join_res = timeout(Duration::from_secs(10), async {
        while let Some(res) = tasks.join_next().await {
            res.expect("Task must not panic");
        }
    })
    .await;

    assert!(join_res.is_ok(), "100 concurrent tasks must not deadlock or hang");

    // Final state normalization: emergency flush restores clean zero state
    let final_flush = mgr.emergency_flush().await;
    assert!(final_flush.is_ok());
    assert!(!mgr.is_lockdown_active().await);
    assert_eq!(*mgr.active_rules_count.lock().unwrap(), 0);
    assert!(mgr.allowed_executables.lock().unwrap().is_empty());
    assert_eq!(mgr.tracked_app_handles_count(), 0);
}

// ============================================================================
// 8. 100-Concurrent-Task Hammer: WindowsFirewallManager
// ============================================================================

#[tokio::test]
async fn test_adv_100_concurrent_tasks_hammer_windows() {
    let _guard = TEST_MUTEX.lock().await;

    let mgr = Arc::new(WindowsFirewallManager::new());
    let mut tasks = JoinSet::new();

    for task_id in 0..100 {
        let m = mgr.clone();
        tasks.spawn(async move {
            let app_name = format!("win_worker_{}.exe", task_id % 10);
            match task_id % 4 {
                0 => {
                    let _ = m.apply_lockdown(Some("Ethernet"), &[app_name]).await;
                }
                1 => {
                    let _ = m.emergency_flush().await;
                }
                2 => {
                    let _ = m.is_lockdown_active().await;
                    let _ = m.get_blocked_interfaces().await;
                }
                _ => {
                    let _ = m.flush_lockdown().await;
                }
            }
        });
    }

    let join_res = timeout(Duration::from_secs(10), async {
        while let Some(res) = tasks.join_next().await {
            res.expect("Task must not panic");
        }
    })
    .await;

    assert!(join_res.is_ok(), "100 concurrent tasks on WindowsFirewallManager must not deadlock");

    let final_flush = mgr.emergency_flush().await;
    assert!(final_flush.is_ok());
    assert!(!mgr.is_lockdown_active().await);
    assert_eq!(*mgr.active_rules_count.lock().unwrap(), 0);
    assert!(mgr.allowed_executables.lock().unwrap().is_empty());
    assert!(mgr.rule_handles.lock().unwrap().is_empty());
}

// ============================================================================
// 9. Concurrent Hammer with Active Fault-Injection Toggling
// ============================================================================

#[tokio::test]
async fn test_adv_concurrent_contention_with_fault_injection() {
    let _guard = TEST_MUTEX.lock().await;

    let mgr = Arc::new(LinuxFirewallManager::new());
    let mut tasks = JoinSet::new();

    // Spawn 50 worker tasks
    for task_id in 0..50 {
        let m = mgr.clone();
        tasks.spawn(async move {
            for i in 0..5 {
                let app = format!("app_{}_{}.exe", task_id, i);
                let _ = m.apply_lockdown(None, &[app]).await;
                let _ = m.flush_lockdown().await;
            }
        });
    }

    // Spawn fault injection flipper
    let flipper_mgr = mgr.clone();
    let flipper = tokio::spawn(async move {
        for _ in 0..15 {
            tokio::time::sleep(Duration::from_millis(5)).await;
            let current = flipper_mgr.should_fail.load(Ordering::SeqCst);
            flipper_mgr.should_fail.store(!current, Ordering::SeqCst);
        }
    });

    let join_res = timeout(Duration::from_secs(10), async {
        while let Some(res) = tasks.join_next().await {
            res.expect("Task must not panic even with fault injection active");
        }
        let _ = flipper.await;
    })
    .await;

    assert!(join_res.is_ok(), "Concurrent tasks under fault injection must finish cleanly");

    // Clear fault injection and verify normalization
    mgr.should_fail.store(false, Ordering::SeqCst);
    let cleanup = mgr.flush_lockdown().await;
    assert!(cleanup.is_ok());
    assert!(!mgr.is_lockdown_active().await);
}

// ============================================================================
// 10. Flush Idempotency and Rapid Emergency Flush Safety
// ============================================================================

#[tokio::test]
async fn test_adv_flush_idempotency_and_emergency_release_rapid_fire() {
    let _guard = TEST_MUTEX.lock().await;

    let linux_mgr = LinuxFirewallManager::new();
    let win_mgr = WindowsFirewallManager::new();

    // 1. Initial flushes when 0 rules were applied return 4 (fallback rule count)
    for _ in 0..20 {
        let flushed = linux_mgr.flush_lockdown().await.unwrap();
        assert_eq!(flushed, 4);
        assert!(!linux_mgr.is_lockdown_active().await);

        let emer_flushed = linux_mgr.emergency_flush().await.unwrap();
        assert_eq!(emer_flushed, 4);
        assert!(!linux_mgr.is_lockdown_active().await);

        let win_flushed = win_mgr.flush_lockdown().await.unwrap();
        assert_eq!(win_flushed, 4);
        assert!(!win_mgr.is_lockdown_active().await);

        let win_emer = win_mgr.emergency_flush().await.unwrap();
        assert_eq!(win_emer, 4);
        assert!(!win_mgr.is_lockdown_active().await);
    }

    // Call counters must accurately reflect all 40 calls
    assert_eq!(linux_mgr.disable_calls.load(Ordering::SeqCst), 40);
    assert_eq!(win_mgr.disable_calls.load(Ordering::SeqCst), 40);
}
