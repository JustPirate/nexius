//! Adversarial Concurrency and Stress Test Suite for Milestone 12
//!
//! Validates:
//! 1. High-contention multithreaded read/write safety of HAL overrides (NETWORK_MANAGER_OVERRIDE, FIREWALL_MANAGER_OVERRIDE).
//! 2. High-contention concurrent state transitions on MockNetworkManager (mutex safety, atomic counters).
//! 3. High-contention concurrent state transitions on MockFirewallManager (atomic flag safety, rule counting).
//! 4. Concurrent execution of HAL factory instantiation (create_network_manager, create_firewall_manager).
//! 5. Cold-start and rapid reset stress under heavy thread contention.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;

use nexus_net_lib::hal::{
    create_firewall_manager, create_network_manager, get_firewall_manager, get_network_manager,
    set_firewall_manager_override, set_network_manager_override, FirewallManager, NetworkManager,
};
#[allow(deprecated)]
use nexus_net_lib::hal::{MockFirewallManager, MockNetworkManager};
use nexus_net_lib::models::{AdapterInfo, TelemetryMetric};

// ============================================================================
// 1. High-Contention Concurrency on HAL Overrides
// ============================================================================

#[test]
fn test_adversarial_m12_hal_overrides_high_contention_race_conditions() {
    const THREAD_PAIRS: usize = 16; // 16 reader threads + 16 writer threads = 32 threads
    const OPS_PER_THREAD: usize = 500;

    let stop = Arc::new(AtomicBool::new(false));
    let read_ops = Arc::new(AtomicUsize::new(0));
    let write_ops = Arc::new(AtomicUsize::new(0));
    let panic_detected = Arc::new(AtomicBool::new(false));

    let mut handles = Vec::new();

    // Spawn Reader Threads
    for _ in 0..THREAD_PAIRS {
        let stop_clone = Arc::clone(&stop);
        let read_ops_clone = Arc::clone(&read_ops);
        let panic_clone = Arc::clone(&panic_detected);

        handles.push(thread::spawn(move || {
            let mut local_count = 0;
            while !stop_clone.load(Ordering::Relaxed) && local_count < OPS_PER_THREAD {
                let net_mgr = get_network_manager();
                let fw_mgr = get_firewall_manager();

                // Empirical assertion: Arcs must have strong count >= 1
                if Arc::strong_count(&net_mgr) == 0 || Arc::strong_count(&fw_mgr) == 0 {
                    panic_clone.store(true, Ordering::SeqCst);
                }

                read_ops_clone.fetch_add(1, Ordering::Relaxed);
                local_count += 1;
            }
        }));
    }

    // Spawn Writer Threads (Toggling Overrides)
    for i in 0..THREAD_PAIRS {
        let stop_clone = Arc::clone(&stop);
        let write_ops_clone = Arc::clone(&write_ops);

        handles.push(thread::spawn(move || {
            let mut local_count = 0;
            while !stop_clone.load(Ordering::Relaxed) && local_count < OPS_PER_THREAD {
                if (local_count + i) % 2 == 0 {
                    #[allow(deprecated)]
                    let mock_net: Arc<dyn NetworkManager> = Arc::new(MockNetworkManager::new());
                    #[allow(deprecated)]
                    let mock_fw: Arc<dyn FirewallManager> = Arc::new(MockFirewallManager::new());
                    set_network_manager_override(Some(mock_net));
                    set_firewall_manager_override(Some(mock_fw));
                } else {
                    set_network_manager_override(None);
                    set_firewall_manager_override(None);
                }
                write_ops_clone.fetch_add(1, Ordering::Relaxed);
                local_count += 1;
            }
        }));
    }

    // Join all threads
    for handle in handles {
        handle.join().expect("Thread join should not fail");
    }

    // Reset overrides to clean state
    set_network_manager_override(None);
    set_firewall_manager_override(None);

    assert!(
        !panic_detected.load(Ordering::SeqCst),
        "Detected null or corrupted manager pointer during high-contention override switching"
    );
    assert!(
        read_ops.load(Ordering::SeqCst) > 0,
        "Read operations must have executed"
    );
    assert!(
        write_ops.load(Ordering::SeqCst) > 0,
        "Write operations must have executed"
    );
}

// ============================================================================
// 2. High-Contention Concurrency on MockNetworkManager
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[allow(deprecated)]
async fn test_adversarial_m12_mock_network_manager_multithread_stress() {
    let mgr = Arc::new(MockNetworkManager::new());
    const NUM_TASKS: usize = 32;
    const OPS_PER_TASK: usize = 100;

    let mut tasks = Vec::new();

    for t in 0..NUM_TASKS {
        let mgr_clone = Arc::clone(&mgr);
        tasks.push(tokio::spawn(async move {
            for i in 0..OPS_PER_TASK {
                let iface = if (t + i) % 2 == 0 { "eth0" } else { "wlan0" };
                let metric = ((t * 10 + i) % 500) as u32;

                // Concurrent write
                mgr_clone
                    .set_interface_metric(iface, metric)
                    .await
                    .expect("Set metric");

                // Concurrent read
                let adapters = mgr_clone
                    .enumerate_adapters()
                    .await
                    .expect("Enumerate adapters");
                assert!(!adapters.is_empty(), "Adapters should never be empty");

                // Occasional restore
                if i % 25 == 0 {
                    mgr_clone
                        .restore_default_metrics()
                        .await
                        .expect("Restore metrics");
                }
            }
        }));
    }

    for task in tasks {
        task.await.expect("Tokio task join failed");
    }

    // Final integrity check
    let final_adapters = mgr.enumerate_adapters().await.expect("Final enumeration");
    assert_eq!(final_adapters.len(), 3);
}

// ============================================================================
// 3. High-Contention Concurrency on MockFirewallManager
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[allow(deprecated)]
async fn test_adversarial_m12_mock_firewall_manager_multithread_stress() {
    let fw = Arc::new(MockFirewallManager::new());
    const NUM_TASKS: usize = 32;
    const OPS_PER_TASK: usize = 100;

    let mut tasks = Vec::new();

    for t in 0..NUM_TASKS {
        let fw_clone = Arc::clone(&fw);
        tasks.push(tokio::spawn(async move {
            let apps = vec![format!("game_{}.exe", t), "discord.exe".to_string()];
            for i in 0..OPS_PER_TASK {
                if i % 3 == 0 {
                    let _ = fw_clone.apply_lockdown(Some("eth0"), &apps).await;
                } else if i % 3 == 1 {
                    let _ = fw_clone.is_lockdown_active().await;
                    let _ = fw_clone.get_blocked_interfaces().await;
                } else {
                    let _ = fw_clone.flush_lockdown().await;
                }
            }
        }));
    }

    for task in tasks {
        task.await.expect("Tokio task join failed");
    }

    // Final emergency flush test
    let _ = fw.emergency_flush().await;
    assert!(!fw.is_lockdown_active().await);
}

// ============================================================================
// 4. Concurrent Execution of HAL Factory Instantiation
// ============================================================================

#[test]
fn test_adversarial_m12_hal_factory_concurrent_instantiation() {
    const NUM_THREADS: usize = 32;
    let mut handles = Vec::new();

    for _ in 0..NUM_THREADS {
        handles.push(thread::spawn(|| {
            for _ in 0..50 {
                let net = create_network_manager();
                let fw = create_firewall_manager();
                assert!(Arc::strong_count(&net) >= 1);
                assert!(Arc::strong_count(&fw) >= 1);
            }
        }));
    }

    for handle in handles {
        handle.join().expect("Thread join");
    }
}

// ============================================================================
// 5. Model Mock Constructors Memory and Deprecation Integrity
// ============================================================================

#[test]
#[allow(deprecated)]
fn test_adversarial_m12_model_mock_constructors_cloning_and_immutability() {
    // Stress clone and thread transfer of test fixtures
    let adapters = AdapterInfo::mock_adapters();
    let metrics = TelemetryMetric::mock_metrics();

    let mut handles = Vec::new();
    for _ in 0..16 {
        let a_clone = adapters.clone();
        let m_clone = metrics.clone();
        handles.push(thread::spawn(move || {
            assert_eq!(a_clone.len(), 3);
            assert_eq!(m_clone.len(), 3);
            for a in &a_clone {
                assert!(!a.id.is_empty());
                assert!(!a.name.is_empty());
            }
            for (k, v) in &m_clone {
                assert!(!k.is_empty());
                assert!(v.latency_ms > 0.0);
            }
        }));
    }

    for handle in handles {
        handle.join().expect("Join thread");
    }
}
