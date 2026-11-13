//! Adversarial Empirical Stress-Testing Suite for Milestone 4
//! Target: `src-tauri/src/commands/telemetry.rs` -> `get_live_metrics()`
//! & `src-tauri/src/models/telemetry.rs`
//!
//! Empirical Challenger 2 Verification Matrix:
//! 1. Empty Map IPC Serialization:
//!    - Serializes to `{}` verbatim and deserializes without error.
//! 2. Non-Standard Adapter Names Serde Matrix:
//!    - Empty string, whitespace, unicode, emojis, quotes, control characters,
//!      prototype pollution keys ("__proto__", "constructor"), and 10,000-char strings.
//! 3. Boundary & Extreme Floats:
//!    - Zeroes, 999.0ms blackout, 100% loss, u64::MAX counters, None optionals.
//! 4. Live Command Execution:
//!    - Direct invocation of `commands::telemetry::get_live_metrics()`.
//!    - Verification that no mock metrics are leaked.
//! 5. High-Concurrency Stress:
//!    - 100 concurrent writers recording probes with adversarial keys.
//!    - 100 concurrent readers querying `get_live_metrics()`.
//!    - Zero panics, zero data corruption.
//! 6. Rolling Statistics Invariant Defense:
//!    - Blackouts, FIFO eviction, clock reset, counter rollover.

use nexus_net_lib::commands::telemetry::get_live_metrics;
use nexus_net_lib::engine::stats::{calculate_bandwidth_rates, BandwidthSample, RollingBuffer};
use nexus_net_lib::engine::TelemetryEngine;
use nexus_net_lib::models::TelemetryMetric;
use std::collections::HashMap;
use std::time::Instant;
use tokio::task::JoinSet;

// ============================================================================
// Group 1: Empty Map IPC Serialization
// ============================================================================

#[test]
fn test_empty_map_ipc_serialization_roundtrip() {
    let empty_map: HashMap<String, TelemetryMetric> = HashMap::new();

    // Serialize to JSON string
    let json_str = serde_json::to_string(&empty_map).expect("Serialize empty map");
    assert_eq!(
        json_str, "{}",
        "Empty telemetry map must serialize to exactly '{{}}'"
    );

    // Deserialize back from JSON string
    let deserialized: HashMap<String, TelemetryMetric> =
        serde_json::from_str(&json_str).expect("Deserialize empty map");
    assert!(
        deserialized.is_empty(),
        "Deserialized map must be strictly empty"
    );
}

// ============================================================================
// Group 2: Non-Standard Adapter Names Serde Matrix
// ============================================================================

#[test]
fn test_non_standard_adapter_names_ipc_serde_matrix() {
    let mut map: HashMap<String, TelemetryMetric> = HashMap::new();

    let sample_metric = TelemetryMetric {
        latency_ms: 12.5,
        jitter_ms: 1.2,
        packet_loss_pct: 0.0,
        bytes_rx_sec: 1_048_576,
        bytes_tx_sec: 524_288,
        throughput_mbps: Some(1000.0),
        last_updated: Some(1793235600),
    };

    let long_name = "A".repeat(10_000);
    let adversarial_names = vec![
        "",                                                  // Empty string
        "   ",                                               // Whitespace only
        "\t\r\n",                                            // Control whitespace
        "eth0:1",                                            // Sub-interface colon
        "br-lan.100",                                        // VLAN dot notation
        "tap@veth#42;drop",                                  // Punctuation and symbols
        "adapter\"with'quotes\\and/slashes",                 // Quotes and escapes
        "<script>alert(\"xss\")</script>",                   // HTML / XSS injection attempt
        "adapter\nwith\rnewlines",                           // Embedded newlines
        "🌐 Wi-Fi 6E (6GHz) 🚀",                             // Multi-byte Unicode & emojis
        "以太网网络连接",                                    // CJK characters
        "сетевой адаптер Intel I225-V",                      // Cyrillic characters
        "اتصال شبكة محلي",                                   // RTL Arabic characters
        "__proto__",                                         // Prototype pollution key
        "constructor",                                       // Prototype pollution key
        "prototype",                                         // Prototype pollution key
        &long_name,                                          // 10,000-character extreme name
    ];

    for name in &adversarial_names {
        map.insert(name.to_string(), sample_metric.clone());
    }

    // 1. Serialize to JSON
    let serialized = serde_json::to_string(&map).expect("Serialize map with non-standard names");
    assert!(
        !serialized.is_empty(),
        "Serialized payload must not be empty"
    );

    // 2. Deserialize from JSON
    let deserialized: HashMap<String, TelemetryMetric> =
        serde_json::from_str(&serialized).expect("Deserialize map with non-standard names");

    assert_eq!(
        deserialized.len(),
        adversarial_names.len(),
        "All adversarial keys must roundtrip losslessly"
    );

    for name in &adversarial_names {
        assert!(
            deserialized.contains_key(*name),
            "Map must contain key: {:?}",
            name
        );
        let m = deserialized.get(*name).unwrap();
        assert_eq!(m.latency_ms, 12.5);
        assert_eq!(m.throughput_mbps, Some(1000.0));
    }
}

// ============================================================================
// Group 3: TelemetryMetric Boundary & Extreme Values
// ============================================================================

#[test]
fn test_telemetry_metric_boundary_values() {
    let mut map = HashMap::new();

    // Subnormal / micro float
    map.insert(
        "subnormal".to_string(),
        TelemetryMetric {
            latency_ms: 0.000000001,
            jitter_ms: 0.000000001,
            packet_loss_pct: 0.0,
            bytes_rx_sec: 0,
            bytes_tx_sec: 0,
            throughput_mbps: Some(0.0),
            last_updated: Some(0),
        },
    );

    // Max values
    map.insert(
        "max_bounds".to_string(),
        TelemetryMetric {
            latency_ms: 999_999.9,
            jitter_ms: 50_000.0,
            packet_loss_pct: 100.0,
            bytes_rx_sec: u64::MAX,
            bytes_tx_sec: u64::MAX,
            throughput_mbps: Some(1_000_000.0),
            last_updated: Some(u64::MAX),
        },
    );

    // Skipped optional fields (None)
    map.insert(
        "skipped_optionals".to_string(),
        TelemetryMetric {
            latency_ms: 10.0,
            jitter_ms: 1.0,
            packet_loss_pct: 0.0,
            bytes_rx_sec: 100,
            bytes_tx_sec: 50,
            throughput_mbps: None,
            last_updated: None,
        },
    );

    let serialized = serde_json::to_string(&map).expect("Serialize boundary map");

    // Invariant: skip_serializing_if = Option::is_none ensures throughput_mbps and last_updated
    // are omitted in JSON for skipped_optionals
    assert!(
        !serialized.contains("\"throughput_mbps\":null"),
        "None throughput_mbps should be omitted, not null"
    );

    let deserialized: HashMap<String, TelemetryMetric> =
        serde_json::from_str(&serialized).expect("Deserialize boundary map");

    let skipped = deserialized.get("skipped_optionals").unwrap();
    assert_eq!(skipped.throughput_mbps, None);
    assert_eq!(skipped.last_updated, None);

    let max_b = deserialized.get("max_bounds").unwrap();
    assert_eq!(max_b.bytes_rx_sec, u64::MAX);
    assert_eq!(max_b.bytes_tx_sec, u64::MAX);
    assert_eq!(max_b.packet_loss_pct, 100.0);
}

// ============================================================================
// Group 4: Live Command Execution & Mock Retirement Assurance
// ============================================================================

#[tokio::test]
async fn test_commands_telemetry_get_live_metrics_invocation() {
    let result = get_live_metrics().await;
    assert!(result.is_ok(), "get_live_metrics must return Ok");
    let metrics = result.unwrap();

    // Verify that the command never returns synthetic mock metrics as fallback
    // If engine is uninitialized, metrics is empty.
    // If engine is initialized with live probes, metrics contains live probe keys.
    if let Some(engine) = TelemetryEngine::global() {
        let live_adapter = "empirical-live-test-iface";
        engine
            .record_probe_sample(live_adapter, Some(11.1), 10_000, 5_000, 1000)
            .await;

        let query = get_live_metrics().await.unwrap();
        assert!(
            query.contains_key(live_adapter),
            "Recorded probe must be returned by get_live_metrics"
        );
        let m = query.get(live_adapter).unwrap();
        assert_eq!(m.latency_ms, 11.1);
        assert_eq!(m.throughput_mbps, Some(1000.0));
    } else {
        assert!(
            metrics.is_empty(),
            "When engine is uninitialized, get_live_metrics must return empty map"
        );
    }
}

// ============================================================================
// Group 5: High-Concurrency Writers & Readers Stress
// ============================================================================

#[tokio::test]
async fn test_high_concurrency_probe_and_query_stress() {
    let engine = TelemetryEngine::get_or_init();
    let mut tasks = JoinSet::new();

    // 100 concurrent probe recording tasks with adversarial adapter names
    for i in 0..100 {
        let eng = engine.clone();
        tasks.spawn(async move {
            let iface = format!("stress-iface-{} 🚀", i);
            let latency = 5.0 + (i as f64) * 0.1;
            eng.record_probe_sample(&iface, Some(latency), 1000 * i, 500 * i, 1000)
                .await;
        });
    }

    // 100 concurrent get_live_metrics queries
    for _ in 0..100 {
        tasks.spawn(async {
            let res = get_live_metrics().await;
            assert!(res.is_ok());
            let map = res.unwrap();
            // Verify serializability on every query snapshot
            let json = serde_json::to_string(&map).expect("Concurrent snapshot serialize");
            assert!(!json.is_empty());
        });
    }

    while let Some(res) = tasks.join_next().await {
        res.expect("Concurrent task panicked");
    }

    // Verify final snapshot contains entries and serializes cleanly
    let final_res = get_live_metrics().await.expect("Final query");
    assert!(
        !final_res.is_empty(),
        "Engine must retain recorded stress interfaces"
    );
}

// ============================================================================
// Group 6: Rolling Statistics Invariants & Defense
// ============================================================================

#[test]
fn test_rolling_buffer_complete_blackout() {
    let mut buf = RollingBuffer::new(30);
    // 30 consecutive timeouts
    for _ in 0..30 {
        buf.push(None);
    }
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.count_loss(), 30);
    assert_eq!(buf.packet_loss_pct(), 100.0);
    assert_eq!(buf.mean_latency(), 999.0);
    assert_eq!(buf.jitter_stddev(), 0.0);
}

#[test]
fn test_rolling_buffer_sliding_window_eviction() {
    let mut buf = RollingBuffer::new(30);
    // Push 30 samples of 10.0 ms
    for _ in 0..30 {
        buf.push(Some(10.0));
    }
    assert_eq!(buf.mean_latency(), 10.0);
    assert_eq!(buf.jitter_stddev(), 0.0);

    // Push 30 samples of 20.0 ms (completely evicting old 10.0 ms samples)
    for _ in 0..30 {
        buf.push(Some(20.0));
    }
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.mean_latency(), 20.0);
    assert_eq!(buf.jitter_stddev(), 0.0);
}

#[test]
fn test_bandwidth_counter_rollover_and_clock_skew() {
    let t0 = Instant::now();
    let sample = BandwidthSample {
        rx_bytes: 1_000_000,
        tx_bytes: 500_000,
        timestamp: t0,
    };

    // 1. Clock skew backward
    let t_past = t0 - std::time::Duration::from_secs(5);
    let (rx, tx) = calculate_bandwidth_rates(&sample, 2_000_000, 1_000_000, t_past);
    assert_eq!((rx, tx), (0, 0), "Clock skew must return 0 rates");

    // 2. Counter reset / rollover (current < previous)
    let t_future = t0 + std::time::Duration::from_secs(1);
    let (rx, tx) = calculate_bandwidth_rates(&sample, 100_000, 50_000, t_future);
    assert_eq!((rx, tx), (0, 0), "Counter rollover must return 0 rates");
}
