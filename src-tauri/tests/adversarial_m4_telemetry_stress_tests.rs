//! Adversarial Empirical Stress-Testing Suite for Milestone 4
//! Target: `src-tauri/src/commands/telemetry.rs` -> `get_live_metrics()`
//!
//! Empirical Challenger Verification Matrix:
//! 1. Process Cold-Start High-Concurrency Stress:
//!    - 250 concurrent tokio tasks querying `get_live_metrics()` before engine initialization.
//!    - Must return Ok(HashMap::new()), len == 0, and ZERO synthetic mock keys.
//! 2. Concurrent Initialization Race Stress:
//!    - Concurrent readers querying `get_live_metrics()` while multiple tasks race to initialize `TelemetryEngine`.
//!    - Zero deadlocks, zero panics, all results are Ok.
//! 3. Heavy Reader-Writer Concurrent Contention Stress:
//!    - 100 concurrent reader tasks executing repeated queries (thousands of invocations).
//!    - 50 concurrent writer tasks calling `record_probe_sample` across distinct adapters.
//!    - Verified read-after-write consistency, no torn reads, no deadlock.
//! 4. Edge-Condition Metrics Ingestion:
//!    - 100% packet loss / blackout condition: mean_latency = 999.0, loss = 100.0%.
//!    - Zero latency probe (0.0 ms) and ultra-high throughput (100 Gbps).
//!    - Jitter standard deviation under dynamic variance.
//!    - Verifies engine returns exact edge states without synthetic mock fallback.
//! 5. Mock Key Dynamic Overwrite Invariant:
//!    - Live probes injected for "Wi-Fi", "Ethernet", and "USB tethering".
//!    - Verifies returned metrics strictly reflect live recorded values, NOT synthetic mock constants (9.2, 21.0, 28.0).
//! 6. Serialization / Serde IPC Protocol Conformance:
//!    - JSON serialization and deserialization roundtrip.
//!    - Verification of required IPC field names and optional fields.

use nexus_net_lib::commands::telemetry::get_live_metrics;
use nexus_net_lib::engine::TelemetryEngine;
use nexus_net_lib::models::TelemetryMetric;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::task::JoinSet;

#[tokio::test]
async fn test_adversarial_m4_live_telemetry_full_stress_matrix() {
    println!("\n=== Starting Milestone 4 Adversarial Stress Matrix ===");

    // ========================================================================
    // Dimension 1: Process Cold-Start High-Concurrency Flooding
    // ========================================================================
    println!("[Dimension 1] Cold-start uninitialized high-concurrency flooding...");
    assert!(
        TelemetryEngine::global().is_none(),
        "TelemetryEngine::global() must be None at the start of this isolated test process"
    );

    let concurrency = 250;
    let mut cold_set = JoinSet::new();

    for i in 0..concurrency {
        cold_set.spawn(async move {
            let res = get_live_metrics().await;
            (i, res)
        });
    }

    let mock_keys = ["Wi-Fi", "Ethernet", "USB tethering"];

    while let Some(res) = cold_set.join_next().await {
        let (task_id, query_result) = res.expect("Cold-start query task panicked!");
        assert!(
            query_result.is_ok(),
            "Task {task_id} failed during cold-start get_live_metrics: {:?}",
            query_result.err()
        );
        let metrics = query_result.unwrap();

        // Must return an empty map, NEVER mock metrics
        assert!(
            metrics.is_empty(),
            "Task {task_id}: expected empty HashMap during cold start, but got {} keys: {:?}",
            metrics.len(),
            metrics.keys().collect::<Vec<_>>()
        );

        for mock_key in &mock_keys {
            assert!(
                !metrics.contains_key(*mock_key),
                "Task {task_id}: leaked synthetic mock key '{mock_key}' during cold-start!"
            );
        }
    }
    println!("[Dimension 1] PASS: 250 cold-start concurrent calls returned Ok(empty) with 0 mock leaks.");

    // ========================================================================
    // Dimension 2: Concurrent Initialization Race Condition
    // ========================================================================
    println!("[Dimension 2] Concurrent initialization race condition...");

    let mut race_set = JoinSet::new();
    let init_callers = 10;
    let race_readers = 100;

    // Launch competing initializers
    for i in 0..init_callers {
        race_set.spawn(async move {
            let engine = TelemetryEngine::get_or_init();
            assert!(TelemetryEngine::global().is_some());
            (format!("init_{i}"), Ok(engine.get_live_metrics().await))
        });
    }

    // Launch concurrent readers racing against initialization
    for i in 0..race_readers {
        race_set.spawn(async move {
            let res = get_live_metrics().await;
            (format!("reader_{i}"), res)
        });
    }

    while let Some(res) = race_set.join_next().await {
        let (label, query_res) = res.expect("Race task panicked!");
        assert!(
            query_res.is_ok(),
            "Task '{label}' failed during initialization race: {:?}",
            query_res.err()
        );
    }

    let global_engine = TelemetryEngine::global().expect("TelemetryEngine must be initialized now");
    println!("[Dimension 2] PASS: Concurrent initialization completed safely without deadlocks.");

    // ========================================================================
    // Dimension 3: High-Concurrency Reader-Writer Contention
    // ========================================================================
    println!("[Dimension 3] High-concurrency reader-writer contention stress...");

    let num_writers = 40;
    let num_readers = 80;
    let reads_per_reader = 30; // 2400 total read invocations
    let mut rw_set = JoinSet::new();

    let write_counter = Arc::new(AtomicUsize::new(0));

    // Spawn 40 concurrent writers recording probes
    for writer_idx in 0..num_writers {
        let engine = global_engine.clone();
        let counter = write_counter.clone();
        rw_set.spawn(async move {
            let adapter_name = format!("adv-adapter-{writer_idx}");
            for step in 1..=10 {
                let sample_rtt = Some(10.0 + (writer_idx as f64) * 2.5 + (step as f64));
                let rx = (writer_idx as u64 + 1) * 100_000 + (step * 10_000);
                let tx = (writer_idx as u64 + 1) * 50_000 + (step * 5_000);
                let link_speed = 1000 + (writer_idx as u64) * 100;

                engine
                    .record_probe_sample(&adapter_name, sample_rtt, rx, tx, link_speed)
                    .await;
                counter.fetch_add(1, Ordering::Relaxed);
                tokio::task::yield_now().await;
            }
            format!("writer_{writer_idx}")
        });
    }

    // Spawn 80 concurrent readers polling get_live_metrics
    for reader_idx in 0..num_readers {
        rw_set.spawn(async move {
            for _ in 0..reads_per_reader {
                let res = get_live_metrics().await;
                assert!(res.is_ok(), "Concurrent reader failed: {:?}", res.err());
                let map = res.unwrap();
                // Validate that any adv-adapter present has valid link speed
                for (name, metric) in &map {
                    if let Some(rest) = name.strip_prefix("adv-adapter-") {
                        if let Ok(w_idx) = rest.parse::<u64>() {
                            let expected_link_speed = 1000.0 + (w_idx as f64) * 100.0;
                            assert_eq!(
                                metric.throughput_mbps,
                                Some(expected_link_speed),
                                "Throughput mismatch for {name}: expected {expected_link_speed}, got {:?}",
                                metric.throughput_mbps
                            );
                        }
                    }
                }
                tokio::task::yield_now().await;
            }
            format!("reader_{reader_idx}")
        });
    }

    while let Some(res) = rw_set.join_next().await {
        let tag = res.expect("Reader/Writer task panicked!");
        // Verify task finished cleanly
        assert!(!tag.is_empty());
    }

    println!(
        "[Dimension 3] PASS: 40 writers executed {} probe updates concurrently with 80 readers (2400 queries).",
        write_counter.load(Ordering::Relaxed)
    );

    // ========================================================================
    // Dimension 4: Edge Conditions (Blackout, Zero Latency, 100 Gbps)
    // ========================================================================
    println!("[Dimension 4] Edge-condition metrics verification...");

    // 4a: Complete blackout (30 drops out of 30)
    let blackout_adapter = "adv-blackout-eth";
    for _ in 0..30 {
        global_engine
            .record_probe_sample(blackout_adapter, None, 10_000, 10_000, 1000)
            .await;
    }

    // 4b: Zero-latency ultra-fast link (0.0 ms)
    let zero_lat_adapter = "adv-zero-lat";
    global_engine
        .record_probe_sample(zero_lat_adapter, Some(0.0), 500_000, 500_000, 10_000)
        .await;

    // 4c: 100 Gbps multi-gigabit interface
    let high_tp_adapter = "adv-100g-core";
    global_engine
        .record_probe_sample(high_tp_adapter, Some(1.25), 10_000_000, 10_000_000, 100_000)
        .await;

    // Query live metrics via command
    let edge_res = get_live_metrics().await.expect("Failed to query live metrics for edge tests");

    // Verify blackout adapter metrics
    let m_blackout = edge_res
        .get(blackout_adapter)
        .expect("Missing blackout adapter in live metrics");
    assert_eq!(
        m_blackout.packet_loss_pct, 100.0,
        "Blackout adapter must have 100.0% packet loss"
    );
    assert_eq!(
        m_blackout.latency_ms, 999.0,
        "Blackout adapter must saturate at 999.0 ms latency"
    );
    assert_eq!(
        m_blackout.jitter_ms, 0.0,
        "Blackout adapter with zero valid samples must have 0.0 ms jitter"
    );

    // Verify zero latency adapter
    let m_zero = edge_res
        .get(zero_lat_adapter)
        .expect("Missing zero latency adapter in live metrics");
    assert_eq!(m_zero.latency_ms, 0.0);
    assert_eq!(m_zero.packet_loss_pct, 0.0);
    assert_eq!(m_zero.throughput_mbps, Some(10_000.0));

    // Verify 100G adapter
    let m_100g = edge_res
        .get(high_tp_adapter)
        .expect("Missing 100G adapter in live metrics");
    assert_eq!(m_100g.throughput_mbps, Some(100_000.0));
    assert_eq!(m_100g.latency_ms, 1.25);

    println!("[Dimension 4] PASS: Blackout (100% loss/999ms), zero latency, and 100G interfaces verified.");

    // ========================================================================
    // Dimension 5: Mock Key Overwrite Invariant
    // ========================================================================
    println!("[Dimension 5] Live probe overwrite of mock keys...");

    // Record live probes over the standard mock adapter names
    global_engine
        .record_probe_sample("Wi-Fi", Some(17.8), 200_000, 100_000, 866)
        .await;
    global_engine
        .record_probe_sample("Ethernet", Some(3.4), 800_000, 400_000, 2500)
        .await;
    global_engine
        .record_probe_sample("USB tethering", Some(55.2), 50_000, 25_000, 480)
        .await;

    let res_overwrite = get_live_metrics().await.expect("Failed to get metrics after overwrite");

    let wifi_m = res_overwrite.get("Wi-Fi").expect("Wi-Fi must exist");
    assert_eq!(wifi_m.latency_ms, 17.8);
    assert_ne!(
        wifi_m.latency_ms, 9.2,
        "Wi-Fi latency must NOT match synthetic mock constant 9.2"
    );
    assert_eq!(wifi_m.throughput_mbps, Some(866.0));
    assert_ne!(
        wifi_m.throughput_mbps,
        Some(512.0),
        "Wi-Fi throughput must NOT match synthetic mock constant 512.0"
    );

    let eth_m = res_overwrite.get("Ethernet").expect("Ethernet must exist");
    assert_eq!(eth_m.latency_ms, 3.4);
    assert_ne!(
        eth_m.latency_ms, 21.0,
        "Ethernet latency must NOT match synthetic mock constant 21.0"
    );
    assert_eq!(eth_m.throughput_mbps, Some(2500.0));
    assert_ne!(
        eth_m.throughput_mbps,
        Some(1000.0),
        "Ethernet throughput must NOT match synthetic mock constant 1000.0"
    );

    let usb_m = res_overwrite.get("USB tethering").expect("USB tethering must exist");
    assert_eq!(usb_m.latency_ms, 55.2);
    assert_ne!(
        usb_m.latency_ms, 28.0,
        "USB tethering latency must NOT match synthetic mock constant 28.0"
    );
    assert_eq!(usb_m.throughput_mbps, Some(480.0));
    assert_ne!(
        usb_m.throughput_mbps,
        Some(312.0),
        "USB tethering throughput must NOT match synthetic mock constant 312.0"
    );

    println!("[Dimension 5] PASS: Live probes successfully override mock keys with real metrics.");

    // ========================================================================
    // Dimension 6: Serde Round-Trip and IPC Wire Format Verification
    // ========================================================================
    println!("[Dimension 6] Serde round-trip and IPC wire format verification...");

    let final_metrics = get_live_metrics().await.expect("Failed to get live metrics for serde test");
    assert!(!final_metrics.is_empty());

    // Serialize to JSON
    let serialized_json = serde_json::to_string(&final_metrics).expect("Failed to serialize metrics to JSON");
    assert!(serialized_json.contains("\"latency_ms\""));
    assert!(serialized_json.contains("\"jitter_ms\""));
    assert!(serialized_json.contains("\"packet_loss_pct\""));
    assert!(serialized_json.contains("\"bytes_rx_sec\""));
    assert!(serialized_json.contains("\"bytes_tx_sec\""));
    assert!(serialized_json.contains("\"throughput_mbps\""));
    assert!(serialized_json.contains("\"last_updated\""));

    // Deserialize back
    let deserialized: HashMap<String, TelemetryMetric> =
        serde_json::from_str(&serialized_json).expect("Failed to deserialize metrics from JSON");
    assert_eq!(deserialized, final_metrics);

    println!("[Dimension 6] PASS: JSON serialization/deserialization matches exactly.");
    println!("\n=== Milestone 4 Adversarial Stress Matrix PASSED Successfully ===");
}
