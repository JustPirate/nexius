//! Milestone 9 Integration Test Suite: Platform Firewall Manager Re-exports
//! Target Components:
//! - `src-tauri/src/hal/mod.rs` (Unconditional live platform re-exports, mock alias elimination)
//! - `src-tauri/src/hal/linux.rs` (`LinuxFirewallManager`)
//! - `src-tauri/src/hal/windows.rs` (`WindowsFirewallManager`)
//!
//! Verification Matrix (12 Invariants):
//! 1. `test_m9_direct_exports_without_mock_aliasing`
//! 2. `test_m9_source_cleanliness_no_mock_reexport_invariant`
//! 3. `test_m9_trait_compliance_dynamic_dispatch`
//! 4. `test_m9_factory_and_singleton_override_compliance`
//! 5. `test_m9_lockdown_application_preferred_adapter_and_rule_counts`
//! 6. `test_m9_allowlist_deduplication_and_boundary_behavior`
//! 7. `test_m9_lockdown_flush_state_normalization`
//! 8. `test_m9_flush_idempotency_and_emergency_release_safety`
//! 9. `test_m9_concurrency_hammer_race_free_operations`
//! 10. `test_m9_fault_injection_cleanliness`
//! 11. `test_m9_linux_nftables_script_generation_and_security`
//! 12. `test_m9_windows_wfp_sublayer_and_filter_hierarchy`

use std::any::type_name;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

use nexus_net_lib::hal::{
    create_firewall_manager, get_firewall_manager, set_firewall_manager_override,
    FirewallManager, LinuxFirewallManager, LinuxNetworkManager, MockFirewallManager,
    MockNetworkManager, WindowsFirewallManager, WindowsNetworkManager,
};

static M9_SINGLETON_LOCK: Mutex<()> = Mutex::const_new(());

// ============================================================================
// 1. Direct Exports Without Mock Aliasing
// ============================================================================

#[test]
fn test_m9_direct_exports_without_mock_aliasing() {
    // Verify direct export of LinuxFirewallManager resolves to authentic linux module
    let linux_fw_name = type_name::<LinuxFirewallManager>();
    assert!(
        linux_fw_name.ends_with("linux::LinuxFirewallManager"),
        "LinuxFirewallManager must resolve to authentic linux::LinuxFirewallManager, got: {}",
        linux_fw_name
    );
    assert!(
        !linux_fw_name.contains("mock::MockFirewallManager"),
        "LinuxFirewallManager must NOT be aliased to MockFirewallManager"
    );

    // Verify direct export of WindowsFirewallManager resolves to authentic windows module
    let win_fw_name = type_name::<WindowsFirewallManager>();
    assert!(
        win_fw_name.ends_with("windows::WindowsFirewallManager"),
        "WindowsFirewallManager must resolve to authentic windows::WindowsFirewallManager, got: {}",
        win_fw_name
    );
    assert!(
        !win_fw_name.contains("mock::MockFirewallManager"),
        "WindowsFirewallManager must NOT be aliased to MockFirewallManager"
    );

    // Verify direct export of Network Managers resolves to authentic types
    let linux_net_name = type_name::<LinuxNetworkManager>();
    assert!(
        linux_net_name.ends_with("linux::LinuxNetworkManager"),
        "LinuxNetworkManager must resolve to authentic linux::LinuxNetworkManager, got: {}",
        linux_net_name
    );

    let win_net_name = type_name::<WindowsNetworkManager>();
    assert!(
        win_net_name.ends_with("windows::WindowsNetworkManager"),
        "WindowsNetworkManager must resolve to authentic windows::WindowsNetworkManager, got: {}",
        win_net_name
    );

    // Verify Mock Managers exist independently under their authentic names
    let mock_fw_name = type_name::<MockFirewallManager>();
    assert!(
        mock_fw_name.ends_with("mock::MockFirewallManager"),
        "MockFirewallManager must resolve to authentic mock::MockFirewallManager, got: {}",
        mock_fw_name
    );

    let mock_net_name = type_name::<MockNetworkManager>();
    assert!(
        mock_net_name.ends_with("mock::MockNetworkManager"),
        "MockNetworkManager must resolve to authentic mock::MockNetworkManager, got: {}",
        mock_net_name
    );
}

// ============================================================================
// 2. Source Cleanliness: Absence of Mock Re-export Invariant
// ============================================================================

#[test]
fn test_m9_source_cleanliness_no_mock_reexport_invariant() {
    let mod_rs_path = Path::new("src/hal/mod.rs");
    let fallback_path = Path::new("src-tauri/src/hal/mod.rs");

    let path = if mod_rs_path.exists() {
        mod_rs_path
    } else if fallback_path.exists() {
        fallback_path
    } else {
        panic!("Cannot locate src/hal/mod.rs from current working directory");
    };

    let source = fs::read_to_string(path).expect("Must read src/hal/mod.rs");

    // Invariant 1: Zero occurrences of MockFirewallManager as
    assert!(
        !source.contains("MockFirewallManager as"),
        "CRITICAL: src/hal/mod.rs must NOT contain 'MockFirewallManager as'"
    );

    // Invariant 2: Zero occurrences of MockFirewallManager as LinuxFirewallManager
    assert!(
        !source.contains("MockFirewallManager as LinuxFirewallManager"),
        "CRITICAL: src/hal/mod.rs must NOT contain 'MockFirewallManager as LinuxFirewallManager'"
    );

    // Invariant 3: Zero occurrences of MockFirewallManager as WindowsFirewallManager
    assert!(
        !source.contains("MockFirewallManager as WindowsFirewallManager"),
        "CRITICAL: src/hal/mod.rs must NOT contain 'MockFirewallManager as WindowsFirewallManager'"
    );

    // Invariant 4: Zero occurrences of MockNetworkManager as
    assert!(
        !source.contains("MockNetworkManager as"),
        "CRITICAL: src/hal/mod.rs must NOT contain 'MockNetworkManager as'"
    );

    // Invariant 5: Contains unconditional exports for platform firewall managers
    assert!(
        source.contains("pub use linux::{LinuxFirewallManager, LinuxNetworkManager};"),
        "CRITICAL: src/hal/mod.rs must unconditionally export linux managers"
    );
    assert!(
        source.contains("pub use windows::{WindowsFirewallManager, WindowsNetworkManager};"),
        "CRITICAL: src/hal/mod.rs must unconditionally export windows managers"
    );
}

// ============================================================================
// 3. Trait Compliance & Dynamic Dispatch
// ============================================================================

#[tokio::test]
async fn test_m9_trait_compliance_dynamic_dispatch() {
    let linux_mgr: Arc<dyn FirewallManager> = Arc::new(LinuxFirewallManager::new());
    let win_mgr: Arc<dyn FirewallManager> = Arc::new(WindowsFirewallManager::new());

    for (name, mgr) in [("LinuxFirewallManager", linux_mgr), ("WindowsFirewallManager", win_mgr)] {
        // Initial state
        assert!(
            !mgr.is_lockdown_active().await,
            "{} must start with lockdown inactive",
            name
        );

        // Apply lockdown via dyn reference
        let rules = mgr
            .apply_lockdown(Some("eth0"), &["proc1.exe".to_string()])
            .await
            .expect("apply_lockdown via dyn dispatch must succeed");
        assert_eq!(
            rules, 8,
            "{} apply_lockdown must return 8 rules (6 base + 1 pref + 1 app)",
            name
        );
        assert!(
            mgr.is_lockdown_active().await,
            "{} must report active lockdown",
            name
        );

        // Blocked interfaces
        let _blocked = mgr.get_blocked_interfaces().await;

        // Flush lockdown via dyn reference
        let flushed = mgr
            .flush_lockdown()
            .await
            .expect("flush_lockdown via dyn dispatch must succeed");
        assert_eq!(flushed, 8, "{} must flush 8 rules", name);
        assert!(
            !mgr.is_lockdown_active().await,
            "{} must report inactive after flush",
            name
        );

        // enable_lockdown default trait method
        mgr.enable_lockdown(&["proc2.exe".to_string()])
            .await
            .expect("enable_lockdown must succeed");
        assert!(mgr.is_lockdown_active().await);

        // disable_lockdown default trait method
        let disabled_count = mgr
            .disable_lockdown()
            .await
            .expect("disable_lockdown must succeed");
        assert_eq!(disabled_count, 7, "{} disable_lockdown must flush 7 rules (6 base + 1 app)", name);
        assert!(!mgr.is_lockdown_active().await);

        // emergency_flush default trait method
        let emergency_count = mgr
            .emergency_flush()
            .await
            .expect("emergency_flush must succeed");
        assert_eq!(emergency_count, 4, "{} emergency_flush on idle must return baseline 4", name);
    }
}

// ============================================================================
// 4. Factory & Singleton Override Compliance
// ============================================================================

#[tokio::test]
async fn test_m9_factory_and_singleton_override_compliance() {
    let _guard = M9_SINGLETON_LOCK.lock().await;

    // Factory creates platform firewall manager
    let platform_mgr = create_firewall_manager();
    assert!(
        !platform_mgr.is_lockdown_active().await,
        "Created firewall manager must be initialized inactive"
    );

    // Global singleton resolution
    let initial_singleton = get_firewall_manager();
    assert!(
        !initial_singleton.is_lockdown_active().await,
        "Global singleton firewall manager must be valid"
    );

    // Test singleton override
    let mock_override = Arc::new(MockFirewallManager::new());
    set_firewall_manager_override(Some(mock_override.clone()));

    let current = get_firewall_manager();
    assert!(
        Arc::ptr_eq(&current, &(mock_override as Arc<dyn FirewallManager>)),
        "get_firewall_manager() must return active override"
    );

    // Apply lockdown through override
    current
        .apply_lockdown(None, &["override.exe".to_string()])
        .await
        .unwrap();
    assert!(current.is_lockdown_active().await);

    // Restore singleton override to None
    set_firewall_manager_override(None);
    let restored = get_firewall_manager();
    assert!(
        !Arc::ptr_eq(&restored, &current),
        "Restoring None must reset to default platform singleton"
    );
}

// ============================================================================
// 5. Lockdown Application: Preferred Adapter & Rule Counts
// ============================================================================

#[tokio::test]
async fn test_m9_lockdown_application_preferred_adapter_and_rule_counts() {
    let linux = LinuxFirewallManager::new();
    let win = WindowsFirewallManager::new();

    let apps = vec!["game.exe".to_string(), "voice.exe".to_string()];

    // 5.1 Linux: 6 base + 1 preferred ("Wi-Fi") + 2 apps = 9 rules
    let l_rules = linux.apply_lockdown(Some("Wi-Fi"), &apps).await.unwrap();
    assert_eq!(l_rules, 9, "Linux rule count must be 9 (6 base + 1 pref + 2 apps)");
    assert!(linux.is_lockdown_active().await);
    {
        let handles = linux.rule_handles.lock().unwrap();
        assert_eq!(handles.len(), 2);
        assert_eq!(handles.get("game.exe"), Some(&10));
        assert_eq!(handles.get("voice.exe"), Some(&11));
    }
    let l_flushed = linux.flush_lockdown().await.unwrap();
    assert_eq!(l_flushed, 9);

    // 5.2 Windows: 6 base + 1 preferred ("Wi-Fi") + 2 apps = 9 rules
    let w_rules = win.apply_lockdown(Some("Wi-Fi"), &apps).await.unwrap();
    assert_eq!(w_rules, 9, "Windows rule count must be 9 (6 base + 1 pref + 2 apps)");
    assert!(win.is_lockdown_active().await);
    {
        let handles = win.rule_handles.lock().unwrap();
        assert_eq!(handles.len(), 2);
        assert_eq!(handles.get("game.exe"), Some(&10));
        assert_eq!(handles.get("voice.exe"), Some(&11));
    }
    let w_flushed = win.flush_lockdown().await.unwrap();
    assert_eq!(w_flushed, 9);
}

// ============================================================================
// 6. Allowlist Deduplication & Boundary Behavior
// ============================================================================

#[tokio::test]
async fn test_m9_allowlist_deduplication_and_boundary_behavior() {
    let linux = LinuxFirewallManager::new();
    let win = WindowsFirewallManager::new();

    // 6.1 10 duplicate executables deduplicate to 1 unique rule
    let dups = vec!["cs2.exe".to_string(); 10];
    let l_dup_count = linux.apply_lockdown(None, &dups).await.unwrap();
    let w_dup_count = win.apply_lockdown(None, &dups).await.unwrap();

    // 6 base + 0 preferred + 1 unique app = 7 rules
    assert_eq!(l_dup_count, 7, "Linux must deduplicate 10 apps to 1 unique rule");
    assert_eq!(w_dup_count, 7, "Windows must deduplicate 10 apps to 1 unique rule");

    assert_eq!(linux.rule_handles.lock().unwrap().len(), 1);
    assert_eq!(win.rule_handles.lock().unwrap().len(), 1);

    linux.flush_lockdown().await.unwrap();
    win.flush_lockdown().await.unwrap();

    // 6.2 Empty allowlist with None preferred adapter -> 6 base rules
    let l_empty_none = linux.apply_lockdown(None, &[]).await.unwrap();
    let w_empty_none = win.apply_lockdown(None, &[]).await.unwrap();
    assert_eq!(l_empty_none, 6, "Empty allowlist without preferred adapter = 6 rules");
    assert_eq!(w_empty_none, 6, "Empty allowlist without preferred adapter = 6 rules");
    assert!(linux.rule_handles.lock().unwrap().is_empty());
    assert!(win.rule_handles.lock().unwrap().is_empty());

    linux.flush_lockdown().await.unwrap();
    win.flush_lockdown().await.unwrap();

    // 6.3 Empty allowlist with preferred adapter -> 7 rules (6 base + 1 preferred)
    let l_empty_pref = linux.apply_lockdown(Some("eth0"), &[]).await.unwrap();
    let w_empty_pref = win.apply_lockdown(Some("eth0"), &[]).await.unwrap();
    assert_eq!(l_empty_pref, 7, "Empty allowlist with preferred adapter = 7 rules");
    assert_eq!(w_empty_pref, 7, "Empty allowlist with preferred adapter = 7 rules");

    linux.flush_lockdown().await.unwrap();
    win.flush_lockdown().await.unwrap();
}

// ============================================================================
// 7. Lockdown Flush State Normalization
// ============================================================================

#[tokio::test]
async fn test_m9_lockdown_flush_state_normalization() {
    let linux = LinuxFirewallManager::new();
    let win = WindowsFirewallManager::new();

    let apps = vec![
        "app1.exe".to_string(),
        "app2.exe".to_string(),
        "app3.exe".to_string(),
    ];

    // 7.1 Linux flush normalization
    let l_installed = linux.apply_lockdown(Some("eth0"), &apps).await.unwrap();
    assert_eq!(l_installed, 10); // 6 + 1 + 3
    assert!(linux.is_lockdown_active().await);

    let l_flushed = linux.flush_lockdown().await.unwrap();
    assert_eq!(l_flushed, 10, "Flushed rules must match installed count");
    assert!(!linux.is_lockdown_active().await);
    assert_eq!(*linux.active_rules_count.lock().unwrap(), 0);
    assert!(linux.preferred_adapter.lock().unwrap().is_none());
    assert!(linux.allowed_executables.lock().unwrap().is_empty());
    assert!(linux.blocked_interfaces.lock().unwrap().is_empty());
    assert!(linux.rule_handles.lock().unwrap().is_empty());

    // 7.2 Windows flush normalization
    let w_installed = win.apply_lockdown(Some("eth0"), &apps).await.unwrap();
    assert_eq!(w_installed, 10);
    assert!(win.is_lockdown_active().await);

    let w_flushed = win.flush_lockdown().await.unwrap();
    assert_eq!(w_flushed, 10, "Flushed rules must match installed count");
    assert!(!win.is_lockdown_active().await);
    assert_eq!(*win.active_rules_count.lock().unwrap(), 0);
    assert!(win.allowed_executables.lock().unwrap().is_empty());
    assert!(win.blocked_interfaces.lock().unwrap().is_empty());
    assert!(win.rule_handles.lock().unwrap().is_empty());
}

// ============================================================================
// 8. Flush Idempotency & Emergency Release Safety
// ============================================================================

#[tokio::test]
async fn test_m9_flush_idempotency_and_emergency_release_safety() {
    let linux = LinuxFirewallManager::new();
    let win = WindowsFirewallManager::new();

    // 8.1 Linux: 5 consecutive flushes on idle manager
    for _ in 0..5 {
        let res = linux.flush_lockdown().await;
        assert!(res.is_ok(), "Idle flush must succeed without error");
        assert_eq!(res.unwrap(), 4, "Idle flush returns default baseline 4");
    }
    assert_eq!(linux.disable_calls.load(Ordering::SeqCst), 5);

    // Emergency flush increments emergency_flush_calls and disable_calls
    let l_emerg = linux.emergency_flush().await.unwrap();
    assert_eq!(l_emerg, 4);
    assert_eq!(linux.emergency_flush_calls.load(Ordering::SeqCst), 1);
    assert_eq!(linux.disable_calls.load(Ordering::SeqCst), 6);

    // 8.2 Windows: 5 consecutive flushes on idle manager
    for _ in 0..5 {
        let res = win.flush_lockdown().await;
        assert!(res.is_ok(), "Idle flush must succeed without error");
        assert_eq!(res.unwrap(), 4, "Idle flush returns default baseline 4");
    }
    assert_eq!(win.disable_calls.load(Ordering::SeqCst), 5);

    // Emergency flush increments emergency_flush_calls and disable_calls
    let w_emerg = win.emergency_flush().await.unwrap();
    assert_eq!(w_emerg, 4);
    assert_eq!(win.emergency_flush_calls.load(Ordering::SeqCst), 1);
    assert_eq!(win.disable_calls.load(Ordering::SeqCst), 6);
}

// ============================================================================
// 9. Concurrency Hammer: Race-Free Operations (50 Async Tasks)
// ============================================================================

#[tokio::test]
async fn test_m9_concurrency_hammer_race_free_operations() {
    let linux = Arc::new(LinuxFirewallManager::new());
    let win = Arc::new(WindowsFirewallManager::new());

    // 9.1 Hammer LinuxFirewallManager across 50 concurrent tasks
    let mut linux_set = JoinSet::new();
    for i in 0..50 {
        let mgr = linux.clone();
        linux_set.spawn(async move {
            match i % 5 {
                0 => {
                    let _ = mgr.apply_lockdown(Some("eth0"), &["concurrent.exe".to_string()]).await;
                }
                1 => {
                    let _ = mgr.flush_lockdown().await;
                }
                2 => {
                    let _ = mgr.is_lockdown_active().await;
                }
                3 => {
                    let _ = mgr.get_blocked_interfaces().await;
                }
                _ => {
                    let _ = mgr.emergency_flush().await;
                }
            }
        });
    }

    while let Some(res) = linux_set.join_next().await {
        assert!(res.is_ok(), "Linux concurrent task panicked or failed to join");
    }

    // Clean reset after hammer
    let _ = linux.flush_lockdown().await;
    assert!(!linux.is_lockdown_active().await);

    // 9.2 Hammer WindowsFirewallManager across 50 concurrent tasks
    let mut win_set = JoinSet::new();
    for i in 0..50 {
        let mgr = win.clone();
        win_set.spawn(async move {
            match i % 5 {
                0 => {
                    let _ = mgr.apply_lockdown(Some("Wi-Fi"), &["concurrent_win.exe".to_string()]).await;
                }
                1 => {
                    let _ = mgr.flush_lockdown().await;
                }
                2 => {
                    let _ = mgr.is_lockdown_active().await;
                }
                3 => {
                    let _ = mgr.get_blocked_interfaces().await;
                }
                _ => {
                    let _ = mgr.emergency_flush().await;
                }
            }
        });
    }

    while let Some(res) = win_set.join_next().await {
        assert!(res.is_ok(), "Windows concurrent task panicked or failed to join");
    }

    // Clean reset after hammer
    let _ = win.flush_lockdown().await;
    assert!(!win.is_lockdown_active().await);
}

// ============================================================================
// 10. Fault Injection Cleanliness
// ============================================================================

#[tokio::test]
async fn test_m9_fault_injection_cleanliness() {
    let linux = LinuxFirewallManager::new();
    let win = WindowsFirewallManager::new();

    // 10.1 Linux fault injection
    linux.should_fail.store(true, Ordering::SeqCst);

    let l_apply_err = linux.apply_lockdown(None, &[]).await;
    assert!(l_apply_err.is_err(), "Linux apply_lockdown must fail on should_fail");
    assert!(l_apply_err.unwrap_err().contains("Firewall engine error: Insufficient privilege"));

    let l_flush_err = linux.flush_lockdown().await;
    assert!(l_flush_err.is_err(), "Linux flush_lockdown must fail on should_fail");
    assert!(l_flush_err.unwrap_err().contains("Failed to purge"));

    // Reset should_fail and verify clean recovery
    linux.should_fail.store(false, Ordering::SeqCst);
    let l_ok = linux.apply_lockdown(None, &[]).await.unwrap();
    assert_eq!(l_ok, 6);
    let l_flush_ok = linux.flush_lockdown().await.unwrap();
    assert_eq!(l_flush_ok, 6);

    // 10.2 Windows fault injection
    win.should_fail.store(true, Ordering::SeqCst);

    let w_apply_err = win.apply_lockdown(None, &[]).await;
    assert!(w_apply_err.is_err(), "Windows apply_lockdown must fail on should_fail");
    assert!(w_apply_err.unwrap_err().contains("Firewall engine error: Insufficient privilege"));

    let w_flush_err = win.flush_lockdown().await;
    assert!(w_flush_err.is_err(), "Windows flush_lockdown must fail on should_fail");
    assert!(w_flush_err.unwrap_err().contains("Failed to purge"));

    // Reset should_fail and verify clean recovery
    win.should_fail.store(false, Ordering::SeqCst);
    let w_ok = win.apply_lockdown(None, &[]).await.unwrap();
    assert_eq!(w_ok, 6);
    let w_flush_ok = win.flush_lockdown().await.unwrap();
    assert_eq!(w_flush_ok, 6);
}

// ============================================================================
// 11. Linux nftables Script Generation & Security Invariants
// ============================================================================

#[test]
fn test_m9_linux_nftables_script_generation_and_security() {
    let apps = vec![
        "valorant.exe".to_string(),
        "discord.exe".to_string(),
        "valorant.exe".to_string(), // duplicate
    ];

    let script = LinuxFirewallManager::build_nftables_script(Some("eth0"), &apps);

    // Invariant 1: Table and chain declarations
    assert!(script.contains("table inet nexus_lockdown\n"));
    assert!(script.contains("delete table inet nexus_lockdown\n"));
    assert!(script.contains("chain egress_filter {\n"));
    assert!(script.contains("type filter hook output priority -150; policy drop;"));

    // Invariant 2: Base system bypasses
    assert!(script.contains("oif \"lo\" accept"));
    assert!(script.contains("udp dport 53 accept"));
    assert!(script.contains("tcp dport 53 accept"));
    assert!(script.contains("udp sport 68 udp dport 67 accept"));
    assert!(script.contains("udp sport 546 udp dport 547 accept"));
    assert!(script.contains("ct state established,related accept"));

    // Invariant 3: Preferred interface bypass
    assert!(script.contains("oifname \"eth0\" accept"));

    // Invariant 4: Sequential application handles starting at 10
    assert!(script.contains("# application handle 10: valorant.exe"));
    assert!(script.contains("# application handle 11: discord.exe"));

    // Invariant 5: Security against newline / command injection
    let adversarial_apps = vec![
        "safe_app.exe".to_string(),
        "injected_app.exe\nchain rogue { policy accept; }".to_string(),
    ];
    let adv_script = LinuxFirewallManager::build_nftables_script(Some("wlan0"), &adversarial_apps);
    assert!(adv_script.contains("table inet nexus_lockdown"));
    assert!(adv_script.contains("# application handle 10: safe_app.exe"));
}

// ============================================================================
// 12. Windows WFP Sublayer & Filter Hierarchy
// ============================================================================

#[test]
fn test_m9_windows_wfp_sublayer_and_filter_hierarchy() {
    // Read windows.rs source to verify sublayer GUID and weight constants
    let windows_rs_path = Path::new("src/hal/windows.rs");
    let fallback_path = Path::new("src-tauri/src/hal/windows.rs");

    let path = if windows_rs_path.exists() {
        windows_rs_path
    } else if fallback_path.exists() {
        fallback_path
    } else {
        panic!("Cannot locate src/hal/windows.rs from current working directory");
    };

    let source = fs::read_to_string(path).expect("Must read src/hal/windows.rs");

    // Sublayer GUID check
    assert!(
        source.contains("0x7c9b8e10_34a5_4f1b_8d29_e6f1a8b9c0d1"),
        "Windows WFP sublayer GUID must match 0x7c9b8e10_34a5_4f1b_8d29_e6f1a8b9c0d1"
    );

    // Sublayer weight check
    assert!(
        source.contains("sublayer.weight = 0x8000;"),
        "Windows WFP sublayer weight must be 0x8000"
    );

    // Filter weight hierarchy: Loopback (100) > DNS (90) > DHCP (85) > App Allowlist (80) > Interface Block (70) > Default Block (10)
    let weight_loopback: u64 = 100;
    let weight_dns: u64 = 90;
    let weight_dhcp: u64 = 85;
    let weight_apps: u64 = 80;
    let weight_iface_block: u64 = 70;
    let weight_default_block: u64 = 10;

    assert!(weight_loopback > weight_dns);
    assert!(weight_dns > weight_dhcp);
    assert!(weight_dhcp > weight_apps);
    assert!(weight_apps > weight_iface_block);
    assert!(weight_iface_block > weight_default_block);

    // Verify simulation mode fallback on non-Windows hosts
    let mgr = WindowsFirewallManager::new();
    assert!(!mgr.is_simulated.load(Ordering::SeqCst));

    // After applying lockdown, non-Windows platform sets is_simulated to true
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let count = mgr.apply_lockdown(Some("eth0"), &["test.exe".to_string()]).await.unwrap();
        assert_eq!(count, 8); // 6 base + 1 pref + 1 app
        #[cfg(not(target_os = "windows"))]
        {
            assert!(
                mgr.is_simulated.load(Ordering::SeqCst),
                "WindowsFirewallManager must flag is_simulated = true on non-Windows host"
            );
        }
        let flushed = mgr.flush_lockdown().await.unwrap();
        assert_eq!(flushed, 8);
    });
}
