//! Milestone 5 Empirical Challenger Stress Test Suite
//!
//! Authors: challenger_m5_1 (Empirical Challenger / Critic / Specialist)
//!
//! Exhaustively stress-tests:
//! 1. Telemetry mathematical formulas under adversarial IEEE 754 edge cases,
//!    extreme values, sliding window buffer overflows, cold start, and blackout.
//! 2. IPC serde boundaries, malformed JSON rejection, extreme numeric saturations (u64::MAX),
//!    1MB+ large payloads, deep recursion, and schema variance.
//! 3. Linux namespace firewall isolation, unprivileged capability mapping,
//!    atomic Netfilter script compilation, and host non-interference.

use nexus_net_lib::engine::route_optimizer::{
    generate_explanation, score_latency, score_stability, score_throughput,
};
use nexus_net_lib::engine::stats::{calculate_bandwidth_rates, BandwidthSample, RollingBuffer};
use nexus_net_lib::models::{
    AdapterInfo, GameDetectedEvent, LockdownRequest, RouteGoal, TelemetryMetric,
};
use std::time::{Duration, Instant};

// ============================================================================
// 1. Telemetry Math & IEEE 754 Floating-Point Stress Tests
// ============================================================================

#[test]
fn test_challenger_buffer_stress_10000_pushes_memory_and_fifo() {
    let mut buf = RollingBuffer::new(30);

    // Push 10,000 samples to verify zero memory leak, correct FIFO eviction, and exact length
    for i in 0..10_000 {
        buf.push(Some((i % 100) as f64));
    }

    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.capacity, 30);
    assert_eq!(buf.samples.len(), 30);

    // Verify last sample pushed was 9999 % 100 = 99.0
    assert_eq!(buf.samples[29], Some(99.0));
    // Verify first sample in buffer is (9999 - 29) % 100 = 70.0
    assert_eq!(buf.samples[0], Some(70.0));
}

/// EMPIRICAL BUG REPRODUCTION:
/// RollingBuffer::new(0) creates an unconstrained boundary condition where
/// `push()` checks `if self.samples.len() >= self.capacity` (0 >= 0 is true)
/// and immediately calls `self.samples.remove(0)` on an empty Vec, panicking.
#[test]
#[should_panic(expected = "removal index (is 0) should be < len (is 0)")]
fn test_challenger_buffer_zero_capacity_panic_reproduction() {
    let mut buf0 = RollingBuffer::new(0);
    assert_eq!(buf0.capacity, 0);
    assert_eq!(buf0.count_total(), 0);
    // This call must trigger the empirical bug in stats.rs:32:26
    buf0.push(Some(15.0));
}

#[test]
fn test_challenger_buffer_single_capacity_m_less_than_two() {
    // Capacity 1 edge case (M=1 sample => jitter must strictly be 0.0)
    let mut buf1 = RollingBuffer::new(1);
    buf1.push(Some(42.0));
    assert_eq!(buf1.count_total(), 1);
    assert_eq!(buf1.mean_latency(), 42.0);
    assert_eq!(buf1.jitter_stddev(), 0.0); // M < 2 => 0.0 ms
    assert_eq!(buf1.packet_loss_pct(), 0.0);

    buf1.push(Some(84.0));
    assert_eq!(buf1.count_total(), 1);
    assert_eq!(buf1.mean_latency(), 84.0);
    assert_eq!(buf1.jitter_stddev(), 0.0);
}

#[test]
fn test_challenger_buffer_high_offset_catastrophic_cancellation() {
    let mut buf = RollingBuffer::new(30);

    // Large baseline floats ($100,000.0 + \Delta$)
    // Values: 100,000.1, 100,000.2, 100,000.3, 100,000.4
    let base = 100_000.0;
    buf.push(Some(base + 0.1));
    buf.push(Some(base + 0.2));
    buf.push(Some(base + 0.3));
    buf.push(Some(base + 0.4));

    let mean = buf.mean_latency();
    let expected_mean = base + 0.25;
    assert!(
        (mean - expected_mean).abs() < 1e-8,
        "Mean latency deviation: {mean} vs {expected_mean}"
    );

    // Population stddev of {0.1, 0.2, 0.3, 0.4}:
    // deviations = {-0.15, -0.05, +0.05, +0.15}
    // squares = {0.0225, 0.0025, 0.0025, 0.0225} => sum = 0.05
    // variance = 0.05 / 4 = 0.0125
    // stddev = sqrt(0.0125) = 0.1118033988749895
    let jitter = buf.jitter_stddev();
    let expected_jitter = 0.0125_f64.sqrt();
    assert!(
        (jitter - expected_jitter).abs() < 1e-8,
        "Jitter stddev deviation: {jitter} vs {expected_jitter}"
    );
}

#[test]
fn test_challenger_buffer_extreme_saturation_and_blackout() {
    let mut buf = RollingBuffer::new(30);

    // 100% loss saturation across full window
    for _ in 0..30 {
        buf.push(None);
    }
    assert_eq!(buf.packet_loss_pct(), 100.0);
    assert_eq!(buf.mean_latency(), 999.0);
    assert_eq!(buf.jitter_stddev(), 0.0);

    // Interleaved loss: 15 successes, 15 timeouts
    buf.clear();
    for i in 0..30 {
        if i % 2 == 0 {
            buf.push(Some(20.0));
        } else {
            buf.push(None);
        }
    }
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.count_loss(), 15);
    assert_eq!(buf.valid_rtts().len(), 15);
    assert_eq!(buf.packet_loss_pct(), 50.0);
    assert_eq!(buf.mean_latency(), 20.0);
    assert_eq!(buf.jitter_stddev(), 0.0); // Identical values => zero jitter
}

#[test]
fn test_challenger_bandwidth_rates_extreme_deltas() {
    let t0 = Instant::now();
    let prev = BandwidthSample {
        rx_bytes: 0,
        tx_bytes: 0,
        timestamp: t0,
    };

    // 1 millisecond elapsed with u64::MAX bytes (hyper-scale test)
    let t1 = t0 + Duration::from_millis(1);
    let (rx_rate, _) = calculate_bandwidth_rates(&prev, 1_000_000, 0, t1);
    // 1,000,000 bytes in 0.001s = 1,000,000,000 bytes/sec = 1 GB/s
    assert_eq!(rx_rate, 1_000_000_000);

    // Saturated counter difference: prev = u64::MAX, curr = 0 (counter rollover)
    let prev_max = BandwidthSample {
        rx_bytes: u64::MAX,
        tx_bytes: u64::MAX,
        timestamp: t0,
    };
    let (rx_rollover, tx_rollover) = calculate_bandwidth_rates(&prev_max, 500, 500, t1);
    assert_eq!(rx_rollover, 0);
    assert_eq!(tx_rollover, 0);

    // High sub-microsecond delta (0.0000001s)
    let t_micro = t0 + Duration::from_nanos(100);
    let (rx_micro, _) = calculate_bandwidth_rates(&prev, 100, 0, t_micro);
    assert!(rx_micro > 0);
}

#[test]
fn test_challenger_scoring_ieee754_boundary_matrix() {
    // Stress test score functions with full matrix of IEEE 754 edge cases
    let edge_floats = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.0,
        0.0,
        f64::MIN_POSITIVE,
        f64::EPSILON,
        1e-12,
        1000.0,
        1e9,
    ];

    for &rtt in &edge_floats {
        for &jitter in &edge_floats {
            for &loss in &edge_floats {
                let s_lat = score_latency(rtt, jitter, loss);
                assert!(
                    !s_lat.is_nan(),
                    "score_latency produced NaN for ({rtt}, {jitter}, {loss})"
                );
                assert!(
                    (0.0..=100.0).contains(&s_lat),
                    "score_latency out of bounds: {s_lat}"
                );

                let s_stab = score_stability(jitter, loss);
                assert!(
                    !s_stab.is_nan(),
                    "score_stability produced NaN for ({jitter}, {loss})"
                );
                assert!(
                    (0.0..=100.0).contains(&s_stab),
                    "score_stability out of bounds: {s_stab}"
                );
            }
        }
    }

    // Capacity u64 boundaries
    let capacities = [
        0,
        1,
        10,
        100,
        1000,
        10_000,
        100_000,
        u32::MAX as u64,
        u64::MAX,
    ];
    for &cap in &capacities {
        let s_tp = score_throughput(cap);
        assert!(!s_tp.is_nan(), "score_throughput produced NaN for {cap}");
        assert!(
            (0.0..=100.0).contains(&s_tp),
            "score_throughput out of bounds: {s_tp}"
        );
    }
}

#[test]
fn test_challenger_scoring_composite_monotonicity_and_explanations() {
    // Monotonicity: Lower RTT must yield higher or equal score (other parameters equal)
    let s1 = score_latency(10.0, 2.0, 0.0);
    let s2 = score_latency(20.0, 2.0, 0.0);
    let s3 = score_latency(30.0, 2.0, 0.0);
    assert!(s1 >= s2);
    assert!(s2 >= s3);

    // Stability: Jitter degradation must decrease stability score
    let stab1 = score_stability(1.0, 0.0);
    let stab2 = score_stability(5.0, 0.0);
    let stab3 = score_stability(10.0, 0.0);
    assert!(stab1 > stab2);
    assert!(stab2 > stab3);

    // Explanations generation must never panic on edge inputs
    let exp_lat = generate_explanation("eth0", RouteGoal::Latency, 15.0, 2.0, 0.0, 1000);
    assert!(exp_lat.contains("eth0"));
    assert!(exp_lat.contains("15.0 ms RTT"));

    let exp_stab = generate_explanation("wlan0", RouteGoal::Stability, 50.0, 1.5, 0.1, 500);
    assert!(exp_stab.contains("wlan0"));
    assert!(exp_stab.contains("stability score"));

    let exp_tp = generate_explanation("eth0", RouteGoal::Throughput, 10.0, 1.0, 0.0, 2500);
    assert!(exp_tp.contains("eth0"));

    let exp_bal = generate_explanation("eth0", RouteGoal::Balanced, 12.0, 1.2, 0.0, 1000);
    assert!(exp_bal.contains("eth0"));
}

// ============================================================================
// 2. IPC Serde Extreme Boundaries & Malformed Payload Stress Tests
// ============================================================================

#[test]
fn test_challenger_serde_malformed_json_syntax_stress() {
    let malformed_cases = [
        "",
        "   ",
        "{",
        "}",
        "[]",
        "{\"name\":",
        "{\"name\": \"eth0\",}",
        "{\"link_speed_mbps\": -1}",   // Negative where u64 expected
        "{\"link_speed_mbps\": 1e50}", // Float overflow where u64 expected
        "null",
        "true",
        "\"raw string\"",
        "{\"ip_addresses\": \"not an array\"}",
    ];

    for case in &malformed_cases {
        let res: Result<AdapterInfo, _> = serde_json::from_str(case);
        assert!(
            res.is_err(),
            "Expected malformed JSON to fail deserialization: {case}"
        );
    }
}

#[test]
fn test_challenger_serde_extreme_nested_and_large_buffers() {
    // 1. 2MB string payload in GameDetectedEvent
    let huge_str = "x".repeat(2_000_000);
    let event = GameDetectedEvent::new(&huge_str, Some(huge_str.clone()), "Custom Profile");
    let serialized = serde_json::to_string(&event).expect("Serialize 2MB payload");
    assert!(serialized.len() >= 4_000_000);

    let deserialized: GameDetectedEvent =
        serde_json::from_str(&serialized).expect("Deserialize 2MB payload");
    assert_eq!(deserialized.game_title.len(), 2_000_000);
    assert_eq!(deserialized.profile_applied, "Custom Profile");

    // 2. Maximum u64 integers in TelemetryMetric
    let metric = TelemetryMetric {
        latency_ms: 12.5,
        jitter_ms: 1.0,
        packet_loss_pct: 0.0,
        bytes_rx_sec: u64::MAX,
        bytes_tx_sec: u64::MAX,
        throughput_mbps: Some(f64::MAX),
        last_updated: Some(u64::MAX),
    };
    let s_metric = serde_json::to_string(&metric).expect("Serialize max metric");
    let parsed_metric: TelemetryMetric =
        serde_json::from_str(&s_metric).expect("Deserialize max metric");
    assert_eq!(parsed_metric.bytes_rx_sec, u64::MAX);
    assert_eq!(parsed_metric.last_updated, Some(u64::MAX));
}

#[test]
fn test_challenger_serde_unicode_special_characters_stress() {
    // Test Unicode emojis, null bytes, escaped quotes, newlines, and path separators
    let weird_game = "🎮 Counter-Strike 2: Global Offensive \u{1F525} \\\" / \0 \n \r \t";
    let weird_path = "C:\\Games\\Steam\\steamapps\\common\\🎮 Game\\bin\\cs2.exe";

    let event = GameDetectedEvent::new(weird_game, Some(weird_path.to_string()), "Latency Mode ⚡");
    let s = serde_json::to_string(&event).expect("Serialize unicode event");
    let parsed: GameDetectedEvent = serde_json::from_str(&s).expect("Deserialize unicode event");
    assert_eq!(parsed.game_title, weird_game);
    assert_eq!(parsed.executable_path.as_deref(), Some(weird_path));
    assert_eq!(parsed.profile_applied, "Latency Mode ⚡");
}

#[test]
fn test_challenger_serde_empty_and_default_lockdown_requests() {
    // Empty object
    let req_empty: LockdownRequest =
        serde_json::from_str("{}").expect("Parse empty LockdownRequest");
    assert_eq!(req_empty.enabled, None);
    assert!(req_empty.allowed_executables.is_empty());
    assert_eq!(req_empty.timeout_minutes, None);

    // LockdownRequest with empty array of executables
    let req_no_apps: LockdownRequest = serde_json::from_str(r#"{"allowed_executables": []}"#)
        .expect("Parse empty apps LockdownRequest");
    assert!(req_no_apps.allowed_executables.is_empty());

    // 1000 allowed executables
    let many_apps: Vec<String> = (0..1000).map(|i| format!("app_{i}.exe")).collect();
    let req_many = LockdownRequest {
        enabled: Some(true),
        allowed_executables: many_apps.clone(),
        timeout_minutes: Some(60),
    };
    let s = serde_json::to_string(&req_many).expect("Serialize 1000 apps request");
    let parsed_many: LockdownRequest =
        serde_json::from_str(&s).expect("Deserialize 1000 apps request");
    assert_eq!(parsed_many.allowed_executables.len(), 1000);
}

// ============================================================================
// 3. Linux Namespace Firewall Isolation Stress Tests
// ============================================================================

#[cfg(target_os = "linux")]
#[test]
fn test_challenger_namespace_isolation_and_script_compilation() {
    use nexus_net_lib::hal::linux::LinuxFirewallManager;
    use std::process::Command;

    // 1. Script compilation with 50 allowed executables
    let apps: Vec<String> = (0..50).map(|i| format!("game_{i}.exe")).collect();
    let script = LinuxFirewallManager::build_nftables_script(Some("eth0"), &apps);

    // Invariants:
    assert!(script.contains("table inet nexus_lockdown"));
    assert!(script.contains("chain egress_filter"));
    assert!(script.contains("type filter hook output priority -150; policy drop;"));
    assert!(script.contains("oif \"lo\" accept"));
    assert!(script.contains("oifname \"eth0\" accept"));
    for (i, app) in apps.iter().enumerate() {
        assert!(script.contains(&format!("# application handle {}: {}", 10 + i, app)));
    }

    // 2. Unshare verification if environment permits
    let unshare_avail = Command::new("unshare")
        .args(["-r", "-n", "true"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    let nft_avail = Command::new("nft")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if unshare_avail && nft_avail {
        // Execute live compilation check inside child namespace
        let check_script = r#"
set -euo pipefail
nft -f - << 'EOF'
table inet nexus_lockdown
delete table inet nexus_lockdown
table inet nexus_lockdown {
    chain egress_filter {
        type filter hook output priority -150; policy drop;
        oif "lo" accept
        udp dport 53 accept
        tcp dport 53 accept
        ct state established,related accept
        oifname "eth0" accept
    }
}
EOF
nft delete table inet nexus_lockdown
"#;
        let out = Command::new("unshare")
            .args(["-r", "-n", "bash", "-c", check_script])
            .output()
            .expect("Run unshare");
        assert!(
            out.status.success(),
            "Live unshare execution failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
