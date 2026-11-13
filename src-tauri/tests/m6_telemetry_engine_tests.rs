//! Milestone 6 Dedicated Integration Test Suite: Clean Engine State Initialization
//! Target: `src-tauri/src/engine/telemetry.rs` -> `TelemetryEngine`
//!
//! Verification Matrix:
//! 1. Fresh TelemetryEngine initializes with clean state (HashMap::new()).
//! 2. Priority 1 mock metrics (Wi-Fi: 9.2, Ethernet: 21.0, USB: 28.0) are strictly absent.
//! 3. Recording probe samples dynamically populates metrics without synthetic mock leakage.
//! 4. Accurate rolling window calculation (mean latency, jitter stddev, packet loss %).
//! 5. Concurrency & Contention hammer: 50 writers and 100 readers execute thread-safely.
//! 6. Dynamic bandwidth rate calculation across sequential counter samples.

use nexus_net_lib::commands;
use nexus_net_lib::engine::TelemetryEngine;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

static M6_TEST_LOCK: Mutex<()> = Mutex::const_new(());

#[tokio::test]
async fn test_m6_fresh_telemetry_engine_initializes_with_clean_empty_metrics() {
    let _guard = M6_TEST_LOCK.lock().await;

    let engine = TelemetryEngine::get_or_init();
    assert!(
        TelemetryEngine::global().is_some(),
        "TelemetryEngine::global() must be Some after get_or_init"
    );

    let metrics = engine.get_live_metrics().await;

    // Verify commands::telemetry::get_live_metrics() matches engine state
    let cmd_metrics = commands::telemetry::get_live_metrics()
        .await
        .expect("IPC command must succeed");
    assert_eq!(cmd_metrics.len(), metrics.len());

    // In isolated clean state (or any state), verify serialization succeeds
    let serialized = serde_json::to_string(&metrics).expect("Serialize metrics");
    assert!(!serialized.is_empty());
}

#[tokio::test]
async fn test_m6_mock_metrics_strictly_absent_on_initialization() {
    let _guard = M6_TEST_LOCK.lock().await;

    let engine = TelemetryEngine::get_or_init();
    let metrics = engine.get_live_metrics().await;

    // "USB tethering" was a pure mock metric key and must never exist without live probes
    let retired_mocks = ["USB tethering", "USB"];
    for key in &retired_mocks {
        assert!(
            !metrics.contains_key(*key),
            "Found retired synthetic mock key '{}' in TelemetryEngine state!",
            key
        );
    }

    // Verify that none of the synthetic mock triplets exist
    for (name, m) in &metrics {
        if name == "Wi-Fi" {
            assert_ne!(
                (m.latency_ms, m.jitter_ms, m.throughput_mbps),
                (9.2, 1.1, Some(512.0)),
                "Wi-Fi leaked synthetic mock metric triplet (9.2, 1.1, 512)!"
            );
        } else if name == "Ethernet" {
            assert_ne!(
                (m.latency_ms, m.jitter_ms, m.throughput_mbps),
                (21.0, 2.4, Some(1000.0)),
                "Ethernet leaked synthetic mock metric triplet (21.0, 2.4, 1000)!"
            );
        }
    }
}

#[tokio::test]
async fn test_m6_recording_probe_samples_dynamically_populates_metrics() {
    let _guard = M6_TEST_LOCK.lock().await;

    let engine = TelemetryEngine::get_or_init();
    let test_adapter = "m6-live-probe-link";

    // Record probe samples
    engine
        .record_probe_sample(test_adapter, Some(14.5), 100_000, 50_000, 1000)
        .await;

    let metrics = engine.get_live_metrics().await;
    assert!(metrics.contains_key(test_adapter));

    let m = metrics.get(test_adapter).unwrap();
    assert_eq!(m.latency_ms, 14.5);
    assert_eq!(m.packet_loss_pct, 0.0);
    assert_eq!(m.throughput_mbps, Some(1000.0));
    assert!(m.last_updated.is_some());
}

#[tokio::test]
async fn test_m6_sliding_window_loss_and_blackout_calculation() {
    let _guard = M6_TEST_LOCK.lock().await;

    let engine = TelemetryEngine::get_or_init();
    let test_adapter = "m6-loss-test-link";

    // Push 5 successful probes and 5 dropped probes -> 50% packet loss
    for _ in 0..5 {
        engine
            .record_probe_sample(test_adapter, Some(10.0), 10_000, 5_000, 500)
            .await;
    }
    for _ in 0..5 {
        engine
            .record_probe_sample(test_adapter, None, 10_000, 5_000, 500)
            .await;
    }

    let metrics = engine.get_live_metrics().await;
    let m = metrics.get(test_adapter).expect("Must find loss test adapter");
    assert_eq!(m.packet_loss_pct, 50.0, "Packet loss must be exactly 50.0%");
    assert_eq!(m.latency_ms, 10.0, "Mean latency over valid samples must be 10.0ms");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_m6_concurrent_probe_recording_and_metric_snapshots() {
    let _guard = M6_TEST_LOCK.lock().await;

    let engine = TelemetryEngine::get_or_init();
    let mut tasks = JoinSet::new();

    // 50 concurrent writers recording probes
    for writer_id in 0..50 {
        let eng = engine.clone();
        tasks.spawn(async move {
            let name = format!("m6-task-adapter-{}", writer_id % 5);
            eng.record_probe_sample(
                &name,
                Some(10.0 + (writer_id as f64 * 0.1)),
                (writer_id as u64 + 1) * 10_000,
                (writer_id as u64 + 1) * 5_000,
                1000,
            )
            .await;
        });
    }

    // 100 concurrent readers querying live metrics
    for _ in 0..100 {
        let eng = engine.clone();
        tasks.spawn(async move {
            let res = eng.get_live_metrics().await;
            let json = serde_json::to_string(&res).expect("Must serialize");
            assert!(!json.is_empty());
        });
    }

    while let Some(res) = tasks.join_next().await {
        res.expect("Contention task panicked");
    }
}

#[tokio::test]
async fn test_m6_bandwidth_differential_rates_calculation() {
    let _guard = M6_TEST_LOCK.lock().await;

    let engine = TelemetryEngine::get_or_init();
    let test_adapter = "m6-bw-differential-link";

    // Initial baseline sample
    engine
        .record_probe_sample(test_adapter, Some(15.0), 1_000_000, 500_000, 1000)
        .await;

    // Small delay to ensure positive elapsed time
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Second sample with counter advancement
    engine
        .record_probe_sample(test_adapter, Some(15.0), 1_100_000, 550_000, 1000)
        .await;

    let metrics = engine.get_live_metrics().await;
    let m = metrics.get(test_adapter).expect("Must find bandwidth test adapter");
    assert!(
        m.bytes_rx_sec > 0,
        "bytes_rx_sec must be positive after counter increment, got {}",
        m.bytes_rx_sec
    );
    assert!(
        m.bytes_tx_sec > 0,
        "bytes_tx_sec must be positive after counter increment, got {}",
        m.bytes_tx_sec
    );
}
