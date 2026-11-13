//! Adversarial Empirical Stress-Testing Suite for Milestone 3
//! Target: `src-tauri/src/commands/adapters.rs` -> `get_network_adapters()`
//!
//! Empirical Challenger 1 Verification Matrix:
//! 1. Zero Adapters & Strict No-Mock Invariants:
//!    - HAL returning 0 adapters produces `Ok(vec![])` and NEVER returns mock adapters.
//!    - Sequential repeated calls remain stable and never leak mock data.
//!    - Dynamic transition from populated adapters to 0 adapters is cleanly handled.
//!    - Custom NetworkManager implementation returning 0 adapters produces `Ok([])`.
//! 2. High-Concurrency Stress Testing:
//!    - 128+ concurrent async tasks with empty HAL.
//!    - 256+ concurrent async tasks with populated HAL.
//!    - 200+ rapid burst invocations under high contention.
//! 3. Error Propagation Invariants:
//!    - Standard HAL netlink errors propagate verbatim as Err.
//!    - Custom error payloads (empty, large 10KB, UTF-8 emojis) propagate without corruption.
//!    - 100+ concurrent tasks calling failing HAL all receive errors cleanly.
//!    - Error state recovery: failing HAL transitioning to operational HAL.
//! 4. Live HAL Enumeration & Physical Device Verification:
//!    - Live interface enumeration discovers host `wlp2s0`.
//!    - Physical interface properties verified (Wi-Fi type, active status).
//!    - Loopback `lo` and virtual interfaces filtered out.
//!    - Concurrent live enumeration stress.
//! 5. Serde & IPC Compatibility:
//!    - JSON serialization of empty vector produces "[]".
//!    - Protocol round-trip conformance.

use async_trait::async_trait;
use nexus_net_lib::commands::adapters::get_network_adapters;
use nexus_net_lib::engine::TelemetryEngine;
use nexus_net_lib::hal::{
    is_physical_interface_name, set_network_manager_override, MockNetworkManager, NetworkManager,
};
use nexus_net_lib::models::AdapterInfo;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

/// Process-wide lock for tests that mutate the global NetworkManager override
static TEST_MUTEX: Mutex<()> = Mutex::const_new(());

/// Helper to ensure TelemetryEngine's adapter cache is cleared if active
async fn clear_engine_adapters_cache() {
    if let Some(engine) = TelemetryEngine::global() {
        let empty_mgr = Arc::new(MockNetworkManager::new());
        empty_mgr.adapters.lock().unwrap().clear();
        set_network_manager_override(Some(empty_mgr));
        let _ = engine.refresh_adapters().await;
        set_network_manager_override(None);
    }
}


/// Custom HAL implementation strictly returning Ok(empty)
struct CustomZeroNetworkManager;

#[async_trait]
impl NetworkManager for CustomZeroNetworkManager {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        Ok(Vec::new())
    }
    async fn set_interface_metric(&self, _adapter_name: &str, _metric: u32) -> Result<(), String> {
        Ok(())
    }
    async fn restore_default_metrics(&self) -> Result<(), String> {
        Ok(())
    }
}

/// Custom HAL implementation strictly returning Err(custom_message)
struct CustomFailingNetworkManager {
    error_message: String,
}

#[async_trait]
impl NetworkManager for CustomFailingNetworkManager {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        Err(self.error_message.clone())
    }
    async fn set_interface_metric(&self, _adapter_name: &str, _metric: u32) -> Result<(), String> {
        Err(self.error_message.clone())
    }
    async fn restore_default_metrics(&self) -> Result<(), String> {
        Err(self.error_message.clone())
    }
}

// ============================================================================
// Group 1: Zero Adapters & Strict No-Mock Invariants
// ============================================================================

#[tokio::test]
#[allow(deprecated)]
async fn test_empirical_zero_adapters_returns_ok_empty_vec_never_mock() {
    let _guard = TEST_MUTEX.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    mock_mgr.adapters.lock().unwrap().clear();
    set_network_manager_override(Some(mock_mgr.clone()));
    clear_engine_adapters_cache().await;

    let result = get_network_adapters().await;
    assert!(
        result.is_ok(),
        "Expected Ok result when HAL returns 0 adapters, but got Err: {:?}",
        result
    );

    let adapters = result.unwrap();
    assert!(
        adapters.is_empty(),
        "Expected empty vector from 0-adapter HAL, but got {} adapters",
        adapters.len()
    );

    // Adversarial verification: verify none of the mock items from AdapterInfo::mock_adapters exist
    let mocks = AdapterInfo::mock_adapters();
    let mock_ids: Vec<&str> = mocks.iter().map(|a| a.id.as_str()).collect();
    let mock_names: Vec<&str> = mocks.iter().map(|a| a.name.as_str()).collect();
    let mock_ips: Vec<&str> = mocks
        .iter()
        .filter_map(|a| a.ip_address.as_deref())
        .collect();

    for adapter in &adapters {
        assert!(
            !mock_ids.contains(&adapter.id.as_str()),
            "Adversarial failure: Found mock adapter ID '{}'",
            adapter.id
        );
        assert!(
            !mock_names.contains(&adapter.name.as_str()),
            "Adversarial failure: Found mock adapter name '{}'",
            adapter.name
        );
        if let Some(ref ip) = adapter.ip_address {
            assert!(
                !mock_ips.contains(&ip.as_str()),
                "Adversarial failure: Found mock adapter IP '{}'",
                ip
            );
        }
    }

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_empirical_zero_adapters_repeated_calls_stable() {
    let _guard = TEST_MUTEX.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    mock_mgr.adapters.lock().unwrap().clear();
    set_network_manager_override(Some(mock_mgr.clone()));
    clear_engine_adapters_cache().await;

    // Execute 100 sequential calls
    for i in 0..100 {
        let result = get_network_adapters().await;
        assert!(
            result.is_ok(),
            "Invocation {} failed with Err: {:?}",
            i,
            result
        );
        let list = result.unwrap();
        assert!(
            list.is_empty(),
            "Invocation {} returned non-empty list of {} items",
            i,
            list.len()
        );
    }

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_empirical_dynamic_transition_from_populated_to_zero() {
    let _guard = TEST_MUTEX.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    // Seed with two custom non-mock adapters
    let custom_adapters = vec![
        AdapterInfo {
            id: "eth_custom_99".to_string(),
            name: "Custom Ethernet".to_string(),
            display_name: "Test Controller 99".to_string(),
            ip_addresses: vec!["10.0.0.99".to_string()],
            gateway: Some("10.0.0.1".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 10000,
            current_metric: 15,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("10.0.0.99".to_string()),
            is_active: Some(true),
            is_default: Some(true),
        },
        AdapterInfo {
            id: "wlan_custom_99".to_string(),
            name: "Custom Wi-Fi".to_string(),
            display_name: "Test Wi-Fi 99".to_string(),
            ip_addresses: vec!["10.0.1.99".to_string()],
            gateway: Some("10.0.1.1".to_string()),
            is_up: true,
            is_wireless: true,
            link_speed_mbps: 1200,
            current_metric: 20,
            adapter_type: Some("Wi-Fi".to_string()),
            ip_address: Some("10.0.1.99".to_string()),
            is_active: Some(true),
            is_default: Some(false),
        },
    ];
    *mock_mgr.adapters.lock().unwrap() = custom_adapters;
    set_network_manager_override(Some(mock_mgr.clone()));
    clear_engine_adapters_cache().await;

    // First call: verify 2 custom adapters returned
    let res1 = get_network_adapters().await;
    assert!(res1.is_ok());
    let list1 = res1.unwrap();
    assert_eq!(list1.len(), 2);
    assert_eq!(list1[0].id, "eth_custom_99");

    // Dynamic transition: physical adapters unplugged / cleared to 0
    mock_mgr.adapters.lock().unwrap().clear();
    clear_engine_adapters_cache().await;

    // Second call: must return Ok([]) and NEVER fall back to mock adapters
    let res2 = get_network_adapters().await;
    assert!(res2.is_ok());
    let list2 = res2.unwrap();
    assert!(
        list2.is_empty(),
        "Expected 0 adapters after disconnect, but got {}",
        list2.len()
    );

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_empirical_custom_zero_network_manager_trait() {
    let _guard = TEST_MUTEX.lock().await;

    // Use completely separate struct implementing NetworkManager trait
    let custom_zero = Arc::new(CustomZeroNetworkManager);
    set_network_manager_override(Some(custom_zero));
    clear_engine_adapters_cache().await;

    let res = get_network_adapters().await;
    assert!(res.is_ok());
    let adapters = res.unwrap();
    assert!(adapters.is_empty());

    set_network_manager_override(None);
}

// ============================================================================
// Group 2: High-Concurrency Stress Testing (100+ Invocations)
// ============================================================================

#[tokio::test]
async fn test_empirical_concurrency_128_empty_hal() {
    let _guard = TEST_MUTEX.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    mock_mgr.adapters.lock().unwrap().clear();
    set_network_manager_override(Some(mock_mgr.clone()));
    clear_engine_adapters_cache().await;

    let concurrent_tasks = 128;
    let mut set = JoinSet::new();

    let start = Instant::now();
    for task_idx in 0..concurrent_tasks {
        set.spawn(async move {
            let res = get_network_adapters().await;
            (task_idx, res)
        });
    }

    let mut successful_tasks = 0;
    while let Some(res) = set.join_next().await {
        let (idx, call_result) = res.expect("Task panicked during concurrent execution");
        assert!(
            call_result.is_ok(),
            "Task {} failed with Err: {:?}",
            idx,
            call_result
        );
        let list = call_result.unwrap();
        assert!(
            list.is_empty(),
            "Task {} got non-empty list of {} items",
            idx,
            list.len()
        );
        successful_tasks += 1;
    }
    let elapsed = start.elapsed();

    assert_eq!(
        successful_tasks, concurrent_tasks,
        "All 128 concurrent tasks must complete successfully"
    );
    println!(
        "Metric: 128 concurrent empty-HAL invocations completed in {:?} (~{:.2} ops/sec)",
        elapsed,
        (concurrent_tasks as f64) / elapsed.as_secs_f64()
    );

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_empirical_concurrency_256_populated_hal() {
    let _guard = TEST_MUTEX.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    let test_adapters = vec![
        AdapterInfo {
            id: "stress_eth0".to_string(),
            name: "Stress Ethernet".to_string(),
            display_name: "Stress Device 0".to_string(),
            ip_addresses: vec!["10.1.1.1".to_string()],
            gateway: Some("10.1.1.254".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 1000,
            current_metric: 10,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("10.1.1.1".to_string()),
            is_active: Some(true),
            is_default: Some(true),
        },
        AdapterInfo {
            id: "stress_wlan0".to_string(),
            name: "Stress Wi-Fi".to_string(),
            display_name: "Stress Device 1".to_string(),
            ip_addresses: vec!["10.2.2.2".to_string()],
            gateway: Some("10.2.2.254".to_string()),
            is_up: true,
            is_wireless: true,
            link_speed_mbps: 866,
            current_metric: 20,
            adapter_type: Some("Wi-Fi".to_string()),
            ip_address: Some("10.2.2.2".to_string()),
            is_active: Some(true),
            is_default: Some(false),
        },
    ];
    *mock_mgr.adapters.lock().unwrap() = test_adapters;
    set_network_manager_override(Some(mock_mgr.clone()));
    clear_engine_adapters_cache().await;

    let concurrent_tasks = 256;
    let mut set = JoinSet::new();

    let start = Instant::now();
    for task_idx in 0..concurrent_tasks {
        set.spawn(async move {
            let res = get_network_adapters().await;
            (task_idx, res)
        });
    }

    let mut successful_tasks = 0;
    while let Some(res) = set.join_next().await {
        let (idx, call_result) = res.expect("Task panicked during populated concurrent test");
        assert!(call_result.is_ok(), "Task {} returned Err", idx);
        let list = call_result.unwrap();
        assert_eq!(
            list.len(),
            2,
            "Task {} returned {} adapters instead of 2",
            idx,
            list.len()
        );
        assert_eq!(list[0].id, "stress_eth0");
        assert_eq!(list[1].id, "stress_wlan0");
        successful_tasks += 1;
    }
    let elapsed = start.elapsed();

    assert_eq!(successful_tasks, concurrent_tasks);
    println!(
        "Metric: 256 concurrent populated-HAL invocations completed in {:?} (~{:.2} ops/sec)",
        elapsed,
        (concurrent_tasks as f64) / elapsed.as_secs_f64()
    );

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_empirical_concurrency_burst_rapid_200_invocations() {
    let _guard = TEST_MUTEX.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    mock_mgr.adapters.lock().unwrap().clear();
    set_network_manager_override(Some(mock_mgr.clone()));
    clear_engine_adapters_cache().await;

    // Run 2 bursts of 100 tasks each
    for burst in 0..2 {
        let mut set = JoinSet::new();
        for _ in 0..100 {
            set.spawn(async move { get_network_adapters().await });
        }

        while let Some(res) = set.join_next().await {
            let call_res = res.unwrap();
            assert!(call_res.is_ok(), "Burst {} failed", burst);
            assert!(call_res.unwrap().is_empty());
        }
    }

    set_network_manager_override(None);
}

// ============================================================================
// Group 3: Error Propagation Invariants
// ============================================================================

#[tokio::test]
async fn test_empirical_error_propagation_netlink_failure() {
    let _guard = TEST_MUTEX.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    mock_mgr
        .should_fail
        .store(true, Ordering::SeqCst);
    set_network_manager_override(Some(mock_mgr.clone()));
    clear_engine_adapters_cache().await;

    let result = get_network_adapters().await;
    assert!(
        result.is_err(),
        "Expected Err when HAL fails, but got Ok: {:?}",
        result
    );
    let err_str = result.unwrap_err();
    assert!(
        err_str.contains("Netlink enumeration failed"),
        "Expected error message to contain 'Netlink enumeration failed', got: '{}'",
        err_str
    );

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_empirical_error_propagation_custom_error_varieties() {
    let _guard = TEST_MUTEX.lock().await;

    // Case A: Empty error string
    {
        let empty_err_mgr = Arc::new(CustomFailingNetworkManager {
            error_message: "".to_string(),
        });
        set_network_manager_override(Some(empty_err_mgr));
        clear_engine_adapters_cache().await;

        let res = get_network_adapters().await;
        assert!(res.is_err());
        assert_eq!(res.unwrap_err(), "");
    }

    // Case B: Unicode / Special symbols / Emojis error string
    {
        let unicode_err = "Netlink failure: 🚨 ENETDOWN ⚡ [ifindex=999] (Operation not permitted) 💣";
        let unicode_err_mgr = Arc::new(CustomFailingNetworkManager {
            error_message: unicode_err.to_string(),
        });
        set_network_manager_override(Some(unicode_err_mgr));
        clear_engine_adapters_cache().await;

        let res = get_network_adapters().await;
        assert!(res.is_err());
        assert_eq!(res.unwrap_err(), unicode_err);
    }

    // Case C: Massive error string (10,000 characters)
    {
        let massive_err: String = "X".repeat(10_000);
        let massive_err_mgr = Arc::new(CustomFailingNetworkManager {
            error_message: massive_err.clone(),
        });
        set_network_manager_override(Some(massive_err_mgr));
        clear_engine_adapters_cache().await;

        let res = get_network_adapters().await;
        assert!(res.is_err());
        let err = res.unwrap_err();
        assert_eq!(err.len(), 10_000);
        assert_eq!(err, massive_err);
    }

    set_network_manager_override(None);
}

#[tokio::test]
async fn test_empirical_concurrency_error_propagation_100_tasks() {
    let _guard = TEST_MUTEX.lock().await;

    let err_msg = "Kernel Netlink socket closed unexpectedly (ECONNRESET)";
    let failing_mgr = Arc::new(CustomFailingNetworkManager {
        error_message: err_msg.to_string(),
    });
    set_network_manager_override(Some(failing_mgr));
    clear_engine_adapters_cache().await;

    let concurrent_tasks = 100;
    let mut set = JoinSet::new();

    for task_idx in 0..concurrent_tasks {
        set.spawn(async move {
            let res = get_network_adapters().await;
            (task_idx, res)
        });
    }

    let mut failed_tasks = 0;
    while let Some(res) = set.join_next().await {
        let (idx, call_result) = res.expect("Task panicked during concurrent error test");
        assert!(
            call_result.is_err(),
            "Task {} unexpectedly succeeded during failure test",
            idx
        );
        let actual_err = call_result.unwrap_err();
        assert_eq!(
            actual_err, err_msg,
            "Task {} received incorrect error string: {}",
            idx, actual_err
        );
        failed_tasks += 1;
    }

    assert_eq!(failed_tasks, concurrent_tasks);
    set_network_manager_override(None);
}

#[tokio::test]
async fn test_empirical_error_recovery_state_transition() {
    let _guard = TEST_MUTEX.lock().await;

    let mock_mgr = Arc::new(MockNetworkManager::new());
    mock_mgr.adapters.lock().unwrap().clear();
    // Step 1: Start failing
    mock_mgr.should_fail.store(true, Ordering::SeqCst);
    set_network_manager_override(Some(mock_mgr.clone()));
    clear_engine_adapters_cache().await;

    let res1 = get_network_adapters().await;
    assert!(res1.is_err(), "Step 1: Expected error during failure state");

    // Step 2: Recover to operational (0 adapters)
    mock_mgr.should_fail.store(false, Ordering::SeqCst);

    let res2 = get_network_adapters().await;
    assert!(
        res2.is_ok(),
        "Step 2: Expected successful recovery after clearing failure state"
    );
    assert!(res2.unwrap().is_empty());

    set_network_manager_override(None);
}

// ============================================================================
// Group 4: Live HAL Enumeration & Physical Device Verification (wlp2s0)
// ============================================================================

#[tokio::test]
async fn test_empirical_live_hal_wlp2s0_enumeration() {
    let _guard = TEST_MUTEX.lock().await;

    // Reset override so it uses the real platform HAL
    set_network_manager_override(None);
    clear_engine_adapters_cache().await;

    let result = get_network_adapters().await;
    assert!(
        result.is_ok(),
        "Live HAL get_network_adapters() failed: {:?}",
        result
    );

    let adapters = result.unwrap();
    println!("Live HAL enumerated {} adapter(s):", adapters.len());
    for a in &adapters {
        println!(
            "  -> id: {}, name: {}, type: {:?}, active: {:?}, metric: {}, ip: {:?}",
            a.id, a.name, a.adapter_type, a.is_active, a.current_metric, a.ip_address
        );
    }

    // On Linux systems with live network interfaces:
    #[cfg(target_os = "linux")]
    {
        // 1. Loopback 'lo' must NEVER be in discovered adapters
        for a in &adapters {
            assert_ne!(
                a.id, "lo",
                "Loopback device 'lo' must be filtered by is_physical_interface_name"
            );
            assert!(
                is_physical_interface_name(&a.id),
                "Adapter '{}' violates physical interface filtering",
                a.id
            );
        }

        // 2. Check for the machine's active wireless interface wlp2s0 if present in sysfs
        let wlp2s0_exists = std::path::Path::new("/sys/class/net/wlp2s0").exists();
        if wlp2s0_exists {
            let wlan = adapters.iter().find(|a| a.id == "wlp2s0");
            assert!(
                wlan.is_some(),
                "Expected live interface 'wlp2s0' to be enumerated by live HAL, but found: {:?}",
                adapters.iter().map(|a| &a.id).collect::<Vec<_>>()
            );
            let wlan = wlan.unwrap();
            assert_eq!(wlan.id, "wlp2s0");
            assert_eq!(
                wlan.adapter_type,
                Some("Wi-Fi".to_string()),
                "wlp2s0 must be classified as Wi-Fi"
            );
            assert_eq!(
                wlan.is_active,
                Some(true),
                "wlp2s0 is UP and carrier=1, so is_active must be true"
            );
            assert!(
                wlan.is_wireless,
                "wlp2s0 is wireless device, is_wireless must be true"
            );
            assert!(
                wlan.ip_address.is_some(),
                "wlp2s0 must have an assigned IP address"
            );
            let ip = wlan.ip_address.as_ref().unwrap();
            assert!(
                ip.starts_with("192.168."),
                "Expected 192.168.x.x IP for wlp2s0, got: {}",
                ip
            );
        }
    }
}

#[tokio::test]
async fn test_empirical_live_hal_concurrency_50_tasks() {
    let _guard = TEST_MUTEX.lock().await;

    set_network_manager_override(None);
    clear_engine_adapters_cache().await;

    let concurrent_tasks = 50;
    let mut set = JoinSet::new();

    let start = Instant::now();
    for task_idx in 0..concurrent_tasks {
        set.spawn(async move {
            let res = get_network_adapters().await;
            (task_idx, res)
        });
    }

    let mut baseline_ids: Option<Vec<String>> = None;
    let mut completed = 0;

    while let Some(res) = set.join_next().await {
        let (_idx, call_result) = res.unwrap();
        assert!(call_result.is_ok());
        let list = call_result.unwrap();
        let ids: Vec<String> = list.into_iter().map(|a| a.id).collect();

        if let Some(ref base) = baseline_ids {
            assert_eq!(
                base, &ids,
                "Live HAL enumeration produced inconsistent adapter lists under concurrency"
            );
        } else {
            baseline_ids = Some(ids);
        }
        completed += 1;
    }
    let elapsed = start.elapsed();

    assert_eq!(completed, concurrent_tasks);
    println!(
        "Metric: 50 concurrent live-HAL invocations completed in {:?} (~{:.2} ops/sec)",
        elapsed,
        (concurrent_tasks as f64) / elapsed.as_secs_f64()
    );
}

// ============================================================================
// Group 5: Serde & IPC Compatibility Verification
// ============================================================================

#[test]
fn test_empirical_adapter_serde_empty_vector_json() {
    let empty_adapters: Vec<AdapterInfo> = Vec::new();
    let json = serde_json::to_string(&empty_adapters).expect("Empty vector must serialize to JSON");
    assert_eq!(json, "[]", "Empty adapter vector must serialize to '[]'");

    let deserialized: Vec<AdapterInfo> =
        serde_json::from_str(&json).expect("Empty array must deserialize");
    assert!(deserialized.is_empty());
}

#[test]
fn test_empirical_adapter_json_frontend_contract() {
    let adapter = AdapterInfo {
        id: "wlp2s0".to_string(),
        name: "Wi-Fi".to_string(),
        display_name: "Wireless Network Adapter (wlp2s0)".to_string(),
        ip_addresses: vec!["192.168.1.3".to_string()],
        gateway: Some("192.168.1.1".to_string()),
        is_up: true,
        is_wireless: true,
        link_speed_mbps: 866,
        current_metric: 600,
        adapter_type: Some("Wi-Fi".to_string()),
        ip_address: Some("192.168.1.3".to_string()),
        is_active: Some(true),
        is_default: Some(true),
    };

    let serialized = serde_json::to_value(&adapter).expect("Serialization to Value must succeed");
    // Verify frontend expected fields are present
    assert_eq!(serialized["id"], "wlp2s0");
    assert_eq!(serialized["name"], "Wi-Fi");
    assert_eq!(serialized["link_speed_mbps"], 866);
    assert_eq!(serialized["current_metric"], 600);
    assert_eq!(serialized["adapter_type"], "Wi-Fi");
    assert_eq!(serialized["ip_address"], "192.168.1.3");
    assert_eq!(serialized["is_active"], true);
    assert_eq!(serialized["is_default"], true);
}
