//! Adversarial Empirical Verification Suite for Milestone 6
//! Target: `src-tauri/src/engine/telemetry.rs` -> `TelemetryEngine`
//!
//! Empirical Challenger Verification Matrix:
//! 1. Cold-Start Empty Metric Map:
//!    - Process-start isolated state: TelemetryEngine::global() is None.
//!    - First call to `TelemetryEngine::get_or_init()` initializes completely empty `latest_metrics`.
//!    - `get_live_metrics()` returns strictly empty `HashMap` (len == 0).
//!    - `commands::telemetry::get_live_metrics()` IPC command returns `Ok(empty)`.
//!    - Empty metrics serialize to exact JSON `"{}"`.
//!    - Internal engine containers initialized clean (`adapters` empty, `is_gaming_session` false).
//! 2. Strict Mock Absence:
//!    - Zero presence of retired synthetic mock keys ("USB tethering", "USB", "Cellular").
//!    - Zero presence of synthetic mock triplets ((9.2, 1.1, 512.0), (21.0, 2.4, 1000.0), (28.0, 4.8, 312.0)).
//! 3. Dynamic State Transition & Statistical Accuracy:
//!    - Single probe transitions map from empty to populated.
//!    - Accurate mean latency, population jitter stddev, loss %, and throughput calculation.
//! 4. 100% Blackout / Packet Loss Handling:
//!    - Dropped probes calculate exact packet loss without falling back to mock 0.0%.
//!    - Complete blackout window yields 999.0 ms penalty and 100.0% loss.
//! 5. Multi-Interface Isolation:
//!    - Multiple independent adapters maintain isolated buffers and metrics.
//! 6. Mock Key Dynamic Overwrite Invariant:
//!    - Live probes injected for "Wi-Fi" and "Ethernet" strictly reflect live values,
//!      never reverting to synthetic mock constants.

use nexus_net_lib::commands;
use nexus_net_lib::engine::TelemetryEngine;

#[tokio::test]
async fn test_adversarial_m6_engine_empirical_lifecycle() {
    println!("\n=== Starting Milestone 6 Adversarial Empirical Lifecycle Test ===");

    // ========================================================================
    // Phase 1: Cold-Start Clean Initialization & Zero-State IPC Verification
    // ========================================================================
    println!("[Phase 1] Cold-start clean initialization and zero-state verification...");

    assert!(
        TelemetryEngine::global().is_none(),
        "TelemetryEngine::global() must be None prior to initialization in an isolated process"
    );

    let engine = TelemetryEngine::get_or_init();
    assert!(
        TelemetryEngine::global().is_some(),
        "TelemetryEngine::global() must be Some after get_or_init"
    );

    // Verify engine metrics map is strictly empty
    let live_metrics = engine.get_live_metrics().await;
    assert!(
        live_metrics.is_empty(),
        "Cold-start live_metrics must be strictly empty, but got {} keys: {:?}",
        live_metrics.len(),
        live_metrics.keys().collect::<Vec<_>>()
    );
    assert_eq!(live_metrics.len(), 0);

    // Verify IPC command get_live_metrics returns Ok(empty)
    let cmd_metrics = commands::telemetry::get_live_metrics()
        .await
        .expect("get_live_metrics IPC command must succeed");
    assert!(
        cmd_metrics.is_empty(),
        "Cold-start cmd_metrics must be strictly empty, but got {} keys: {:?}",
        cmd_metrics.len(),
        cmd_metrics.keys().collect::<Vec<_>>()
    );
    assert_eq!(cmd_metrics.len(), 0);

    // Verify verbatim JSON serialization
    let json_str = serde_json::to_string(&live_metrics).expect("Serialize cold-start metrics");
    assert_eq!(
        json_str, "{}",
        "Cold-start metrics must serialize to verbatim '{{}}'"
    );

    // Verify internal adapters cache is empty
    let adapters = engine.get_adapters().await;
    assert!(
        adapters.is_empty(),
        "Cold-start adapters cache must be empty"
    );

    // Verify gaming session cadence flag is false
    assert!(
        !engine.is_gaming_session(),
        "Cold-start gaming session flag must be false"
    );

    println!("[Phase 1] PASS: Cold start initializes completely clean state (empty map, JSON '{{}}').");

    // ========================================================================
    // Phase 2: Strict Mock Absence on Initialization
    // ========================================================================
    println!("[Phase 2] Strict mock absence verification...");

    let forbidden_mock_keys = ["Wi-Fi", "Ethernet", "USB tethering", "USB", "Cellular"];
    for key in &forbidden_mock_keys {
        assert!(
            !live_metrics.contains_key(*key),
            "CRITICAL: Found retired synthetic mock key '{}' in cold-start TelemetryEngine state!",
            key
        );
    }

    println!("[Phase 2] PASS: Zero synthetic mock keys present on initialization.");

    // ========================================================================
    // Phase 3: Dynamic Probe Transition & Exact Statistical Calculations
    // ========================================================================
    println!("[Phase 3] Dynamic probe transition and exact statistical calculations...");

    let adapter = "emp-eth-test";

    // 1. Single sample transition: 20.0 ms, 1000 Mbps
    engine
        .record_probe_sample(adapter, Some(20.0), 10_000, 5_000, 1000)
        .await;

    let snap1 = engine.get_live_metrics().await;
    assert_eq!(snap1.len(), 1);
    assert!(snap1.contains_key(adapter));

    let m1 = snap1.get(adapter).unwrap();
    assert_eq!(m1.latency_ms, 20.0);
    assert_eq!(m1.jitter_ms, 0.0, "Jitter with 1 sample must be 0.0");
    assert_eq!(m1.packet_loss_pct, 0.0);
    assert_eq!(m1.throughput_mbps, Some(1000.0));
    assert!(m1.last_updated.is_some());

    // 2. Second sample: 40.0 ms. Mean = 30.0 ms, Jitter population stddev = 10.0 ms.
    engine
        .record_probe_sample(adapter, Some(40.0), 20_000, 10_000, 1000)
        .await;

    let snap2 = engine.get_live_metrics().await;
    let m2 = snap2.get(adapter).unwrap();
    assert_eq!(m2.latency_ms, 30.0, "Mean latency must be 30.0 ms");
    assert!(
        (m2.jitter_ms - 10.0).abs() < 1e-6,
        "Jitter population stddev must be exactly 10.0 ms, got {}",
        m2.jitter_ms
    );
    assert_eq!(m2.packet_loss_pct, 0.0);

    // 3. Third sample: Dropped (None).
    // Samples: [Some(20.0), Some(40.0), None]. Loss = 1/3 = 33.33%. Mean = 30.0 ms.
    engine
        .record_probe_sample(adapter, None, 30_000, 15_000, 1000)
        .await;

    let snap3 = engine.get_live_metrics().await;
    let m3 = snap3.get(adapter).unwrap();
    assert_eq!(m3.latency_ms, 30.0);
    assert!(
        (m3.packet_loss_pct - 33.333333333333336).abs() < 1e-6,
        "Packet loss must be 33.33%, got {}",
        m3.packet_loss_pct
    );

    println!("[Phase 3] PASS: Dynamic state transition and mathematical calculations verified.");

    // ========================================================================
    // Phase 4: 100% Blackout Penalty & Recovery
    // ========================================================================
    println!("[Phase 4] 100% blackout penalty and recovery...");

    let blackout_adapter = "emp-blackout-link";

    // 5 consecutive dropped probes
    for _ in 0..5 {
        engine
            .record_probe_sample(blackout_adapter, None, 1000, 1000, 500)
            .await;
    }

    let snap_bo = engine.get_live_metrics().await;
    let m_bo = snap_bo.get(blackout_adapter).expect("Must find blackout adapter");
    assert_eq!(m_bo.packet_loss_pct, 100.0, "Packet loss must be exactly 100.0%");
    assert_eq!(
        m_bo.latency_ms, 999.0,
        "Mean latency during 100% blackout must be penalty 999.0 ms, not 0.0 ms"
    );
    assert_eq!(m_bo.jitter_ms, 0.0, "Jitter with 0 valid samples must be 0.0");

    // Recovery with 5 successful probes of 16.0 ms
    for _ in 0..5 {
        engine
            .record_probe_sample(blackout_adapter, Some(16.0), 2000, 2000, 500)
            .await;
    }

    let snap_rec = engine.get_live_metrics().await;
    let m_rec = snap_rec.get(blackout_adapter).expect("Must find blackout adapter");
    assert_eq!(
        m_rec.packet_loss_pct, 50.0,
        "Packet loss must drop to 50.0% (5 dropped, 5 received)"
    );
    assert_eq!(
        m_rec.latency_ms, 16.0,
        "Mean latency must recover to 16.0 ms"
    );

    println!("[Phase 4] PASS: 100% blackout correctly penalties to 999.0ms and recovers cleanly.");

    // ========================================================================
    // Phase 5: Multi-Interface Isolation
    // ========================================================================
    println!("[Phase 5] Multi-interface isolation...");

    let adapter_alpha = "emp-iface-alpha";
    let adapter_beta = "emp-iface-beta";

    engine
        .record_probe_sample(adapter_alpha, Some(4.2), 10_000, 10_000, 2500)
        .await;
    engine
        .record_probe_sample(adapter_beta, Some(88.0), 5_000, 2_000, 100)
        .await;

    let snap_iso = engine.get_live_metrics().await;
    let a = snap_iso.get(adapter_alpha).expect("Alpha interface must exist");
    let b = snap_iso.get(adapter_beta).expect("Beta interface must exist");

    assert_eq!(a.latency_ms, 4.2);
    assert_eq!(a.throughput_mbps, Some(2500.0));

    assert_eq!(b.latency_ms, 88.0);
    assert_eq!(b.throughput_mbps, Some(100.0));

    println!("[Phase 5] PASS: Distinct interfaces maintain isolated metric state.");

    // ========================================================================
    // Phase 6: Mock Key Dynamic Overwrite Verification
    // ========================================================================
    println!("[Phase 6] Mock key dynamic overwrite verification...");

    // Record real live probes for "Wi-Fi" and "Ethernet"
    engine
        .record_probe_sample("Wi-Fi", Some(18.5), 50_000, 20_000, 600)
        .await;
    engine
        .record_probe_sample("Ethernet", Some(35.0), 100_000, 80_000, 1000)
        .await;

    let snap_ovr = engine.get_live_metrics().await;

    let wifi = snap_ovr.get("Wi-Fi").expect("Wi-Fi must exist after probe");
    assert_eq!(wifi.latency_ms, 18.5);
    assert_ne!(
        (wifi.latency_ms, wifi.jitter_ms, wifi.throughput_mbps),
        (9.2, 1.1, Some(512.0)),
        "Wi-Fi must not leak synthetic mock triplet (9.2, 1.1, 512.0)"
    );

    let eth = snap_ovr.get("Ethernet").expect("Ethernet must exist after probe");
    assert_eq!(eth.latency_ms, 35.0);
    assert_ne!(
        (eth.latency_ms, eth.jitter_ms, eth.throughput_mbps),
        (21.0, 2.4, Some(1000.0)),
        "Ethernet must not leak synthetic mock triplet (21.0, 2.4, 1000.0)"
    );

    // Verify "USB tethering" was NEVER added and does NOT exist
    assert!(
        !snap_ovr.contains_key("USB tethering"),
        "USB tethering must never exist without live probes"
    );

    println!("[Phase 6] PASS: Recorded live probe values overwrite cleanly with zero mock leakage.");
    println!("\n=== All Milestone 6 Adversarial Empirical Tests Passed Successfully ===");
}
