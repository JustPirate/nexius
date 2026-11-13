//! Adversarial Stress and High-Concurrency Suite for Milestone 6
//! Target: `src-tauri/src/engine/telemetry.rs` -> `TelemetryEngine`
//!
//! Stress Matrix:
//! 1. Concurrent Cold-Start Initialization Race:
//!    - 100 concurrent tasks racing `TelemetryEngine::get_or_init()` and `get_live_metrics()`.
//!    - All observe empty metric maps without synthetic mock leakage.
//! 2. Massive Concurrency Contention Hammer:
//!    - 50 concurrent writers performing 1,000 probe updates across 10 adapters.
//!    - 100 concurrent readers performing 2,000 metric snapshot and JSON serialization calls.
//!    - Zero deadlocks, zero lock panics, zero data corruption.
//! 3. Rapid FIFO Sliding Window Eviction:
//!    - 1,000 sequential probe samples rapidly ingested.
//!    - Invariant: Rolling window capacity strictly limits memory; evicts oldest samples.
//!    - Complete replacement verification (mean latency transitions completely).
//! 4. Differential Bandwidth Rates Monotonicity:
//!    - High-frequency counter advancement verifying positive rate calculation.
//! 5. Adversarial Adapter Key Injection Matrix:
//!    - Unicode, control characters, prototype pollution keys, long strings.

use nexus_net_lib::engine::TelemetryEngine;
use nexus_net_lib::models::TelemetryMetric;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinSet;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_adversarial_m6_engine_full_stress_matrix() {
    println!("\n=== Starting Milestone 6 Adversarial Stress Matrix ===");

    // ========================================================================
    // Dimension 1: Concurrent Cold-Start Initialization Race
    // ========================================================================
    println!("[Dimension 1] Concurrent cold-start initialization race (100 tasks)...");

    assert!(
        TelemetryEngine::global().is_none(),
        "TelemetryEngine::global() must be None prior to initialization"
    );

    let concurrency = 100;
    let mut cold_set = JoinSet::new();

    for task_id in 0..concurrency {
        cold_set.spawn(async move {
            let engine = TelemetryEngine::get_or_init();
            let metrics = engine.get_live_metrics().await;
            (task_id, metrics)
        });
    }

    let forbidden_keys = ["Wi-Fi", "Ethernet", "USB tethering", "USB", "Cellular"];

    while let Some(res) = cold_set.join_next().await {
        let (task_id, metrics) = res.expect("Cold start race task panicked!");
        assert!(
            metrics.is_empty(),
            "Task {task_id}: expected empty metrics on cold start race, got {} items: {:?}",
            metrics.len(),
            metrics.keys().collect::<Vec<_>>()
        );
        for forbidden in &forbidden_keys {
            assert!(
                !metrics.contains_key(*forbidden),
                "Task {task_id}: leaked synthetic mock key '{forbidden}'!"
            );
        }
    }

    println!("[Dimension 1] PASS: 100 concurrent tasks completed cold-start race cleanly with 0 mock leaks.");

    // ========================================================================
    // Dimension 2: 50 Writers + 100 Readers Heavy Contention Hammer
    // ========================================================================
    println!("[Dimension 2] 50 writers + 100 readers heavy contention hammer (3,000 ops)...");

    let engine = TelemetryEngine::get_or_init();
    let num_writers = 50;
    let num_readers = 100;
    let writer_iterations = 20; // 50 * 20 = 1,000 writes
    let reader_iterations = 20; // 100 * 20 = 2,000 reads

    let total_reads = Arc::new(AtomicUsize::new(0));
    let total_writes = Arc::new(AtomicUsize::new(0));

    let mut hammer_set = JoinSet::new();

    // Spawn 50 writers
    for writer_id in 0..num_writers {
        let eng = engine.clone();
        let writes_cnt = total_writes.clone();
        hammer_set.spawn(async move {
            for iter in 0..writer_iterations {
                let adapter = format!("stress-iface-{}", (writer_id + iter) % 10);
                let rtt = Some(5.0 + ((writer_id * 10 + iter) as f64 * 0.2));
                let rx = ((writer_id + 1) * (iter + 1) * 10_000) as u64;
                let tx = ((writer_id + 1) * (iter + 1) * 5_000) as u64;
                eng.record_probe_sample(&adapter, rtt, rx, tx, 1000).await;
                writes_cnt.fetch_add(1, Ordering::Relaxed);
                tokio::task::yield_now().await;
            }
        });
    }

    // Spawn 100 readers
    for _ in 0..num_readers {
        let eng = engine.clone();
        let reads_cnt = total_reads.clone();
        hammer_set.spawn(async move {
            for _ in 0..reader_iterations {
                let snap = eng.get_live_metrics().await;
                // Verify valid JSON serialization
                let json = serde_json::to_string(&snap).expect("JSON serialization must not fail");
                assert!(!json.is_empty());
                reads_cnt.fetch_add(1, Ordering::Relaxed);
                tokio::task::yield_now().await;
            }
        });
    }

    while let Some(res) = hammer_set.join_next().await {
        res.expect("Contention task panicked!");
    }

    let final_writes = total_writes.load(Ordering::Acquire);
    let final_reads = total_reads.load(Ordering::Acquire);
    assert_eq!(final_writes, num_writers * writer_iterations);
    assert_eq!(final_reads, num_readers * reader_iterations);

    let final_metrics = engine.get_live_metrics().await;
    assert_eq!(
        final_metrics.len(), 10,
        "Total distinct adapters should be exactly 10"
    );

    println!(
        "[Dimension 2] PASS: {} writes and {} reads executed without deadlocks or panics.",
        final_writes, final_reads
    );

    // ========================================================================
    // Dimension 3: Rapid FIFO Sliding Window Eviction
    // ========================================================================
    println!("[Dimension 3] Rapid FIFO sliding window overflow (1,030 probes)...");

    let fifo_adapter = "stress-fifo-adapter";

    // 1. Ingest 1,000 samples of 10.0 ms
    for i in 0..1000 {
        engine
            .record_probe_sample(fifo_adapter, Some(10.0), (i + 1) * 1000, (i + 1) * 500, 1000)
            .await;
    }

    let snap1 = engine.get_live_metrics().await;
    let m1 = snap1.get(fifo_adapter).expect("Adapter must exist");
    assert_eq!(m1.latency_ms, 10.0);
    assert_eq!(m1.packet_loss_pct, 0.0);

    // 2. Ingest 30 samples of 50.0 ms (matching buffer capacity N=30)
    for i in 0..30 {
        engine
            .record_probe_sample(
                fifo_adapter,
                Some(50.0),
                (1001 + i) * 1000,
                (1001 + i) * 500,
                1000,
            )
            .await;
    }

    // Since capacity is 30, all previous 10.0 ms samples should have been evicted.
    let snap2 = engine.get_live_metrics().await;
    let m2 = snap2.get(fifo_adapter).expect("Adapter must exist");
    assert_eq!(
        m2.latency_ms, 50.0,
        "Old 10.0 ms samples must be evicted; mean latency must be exactly 50.0 ms"
    );
    assert_eq!(
        m2.jitter_ms, 0.0,
        "All 30 samples are identical (50.0 ms), jitter must be 0.0"
    );

    println!("[Dimension 3] PASS: FIFO capacity 30 verified after 1,030 probe pushes.");

    // ========================================================================
    // Dimension 4: Differential Bandwidth Rates Under Rapid Updates
    // ========================================================================
    println!("[Dimension 4] Differential bandwidth rates under rapid updates...");

    let bw_adapter = "stress-bw-adapter";

    // Baseline sample
    engine
        .record_probe_sample(bw_adapter, Some(10.0), 10_000_000, 5_000_000, 1000)
        .await;

    // Small delay for non-zero elapsed duration
    tokio::time::sleep(Duration::from_millis(25)).await;

    // Advanced sample (+1,000,000 bytes rx, +500,000 bytes tx)
    engine
        .record_probe_sample(bw_adapter, Some(10.0), 11_000_000, 5_500_000, 1000)
        .await;

    let snap_bw = engine.get_live_metrics().await;
    let m_bw = snap_bw.get(bw_adapter).expect("Adapter must exist");
    assert!(
        m_bw.bytes_rx_sec > 0,
        "bytes_rx_sec must be positive: got {}",
        m_bw.bytes_rx_sec
    );
    assert!(
        m_bw.bytes_tx_sec > 0,
        "bytes_tx_sec must be positive: got {}",
        m_bw.bytes_tx_sec
    );

    println!(
        "[Dimension 4] PASS: Bandwidth rates calculated: rx={} B/s, tx={} B/s",
        m_bw.bytes_rx_sec, m_bw.bytes_tx_sec
    );

    // ========================================================================
    // Dimension 5: Adversarial Adapter Key Injection Matrix
    // ========================================================================
    println!("[Dimension 5] Adversarial adapter key injection matrix...");

    let extreme_key = "K".repeat(5_000);
    let adversarial_keys = vec![
        "",                                                  // empty string
        "   ",                                               // spaces
        "\t\r\n",                                            // whitespace escapes
        "__proto__",                                         // prototype pollution
        "constructor",                                       // prototype pollution
        "prototype",                                         // prototype pollution
        "<script>alert('xss')</script>",                     // XSS injection payload
        "../../../etc/shadow",                               // path traversal
        "🌐 Wi-Fi 6E (6GHz) 🚀",                             // Unicode & emojis
        "以太网网络连接",                                    // CJK characters
        "сетевой адаптер Intel I225-V",                      // Cyrillic characters
        "اتصال شبكة محلي",                                   // RTL Arabic
        &extreme_key,                                        // 5000-char string
    ];

    for key in &adversarial_keys {
        engine
            .record_probe_sample(key, Some(12.3), 100_000, 50_000, 1000)
            .await;
    }

    let snap_adv = engine.get_live_metrics().await;
    for key in &adversarial_keys {
        assert!(
            snap_adv.contains_key(*key),
            "Metrics map must contain adversarial key '{key}'"
        );
        let m = snap_adv.get(*key).unwrap();
        assert_eq!(m.latency_ms, 12.3);
    }

    // Verify full map serializes cleanly
    let json_adv = serde_json::to_string(&snap_adv).expect("Must serialize adversarial map to JSON");
    assert!(!json_adv.is_empty());

    // Verify roundtrip deserialization
    let deserialized: HashMap<String, TelemetryMetric> =
        serde_json::from_str(&json_adv).expect("Must deserialize adversarial JSON");
    for key in &adversarial_keys {
        assert!(deserialized.contains_key(*key));
    }

    println!(
        "[Dimension 5] PASS: {} adversarial keys tested and verified.",
        adversarial_keys.len()
    );

    println!("\n=== All Milestone 6 Adversarial Stress Tests Passed Successfully ===");
}
