//! Milestone 5 Feature F5.1: Mathematical Unit Test Suite
//!
//! Exhaustively verifies:
//! 1. Rolling buffer fixed capacity N=30, FIFO eviction, cold start, and partial window calculations.
//! 2. Jitter standard deviation population formula with M < 2 => 0.0 ms guard and numerical stability.
//! 3. Packet loss calculation [0.0, 100.0]% and complete blackout 999.0 ms saturation.
//! 4. Bandwidth differential rate calculation, counter rollover, and time step-back guards.
//! 5. Multi-objective route scoring across all 4 modes (Lowest Latency, Balanced Gaming,
//!    Maximum Throughput, Most Stable) with clamp boundaries [0, 100].
//! 6. IEEE 754 edge cases (NaN, +Infinity, -Infinity, -0.0, subnormals, u64::MAX overflow).

use nexus_net_lib::engine::route_optimizer::{
    score_composite, score_latency, score_stability, score_throughput,
};
use nexus_net_lib::engine::stats::{calculate_bandwidth_rates, BandwidthSample, RollingBuffer};
use nexus_net_lib::models::RouteGoal;
use std::time::{Duration, Instant};

// ============================================================================
// 1. Sliding Window Ring Buffer & Statistical Mathematics (N=30)
// ============================================================================

#[test]
fn test_m5_buffer_fixed_capacity_30_exact() {
    let mut buf = RollingBuffer::new(30);
    assert_eq!(buf.capacity, 30);
    assert_eq!(buf.count_total(), 0);

    // Push 30 samples: 1.0 to 30.0
    for i in 1..=30 {
        buf.push(Some(i as f64));
    }
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.samples[0], Some(1.0));
    assert_eq!(buf.samples[29], Some(30.0));

    // Push 31st sample: 31.0 -> 1.0 evicted, buffer contains 2.0 to 31.0
    buf.push(Some(31.0));
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.samples[0], Some(2.0));
    assert_eq!(buf.samples[29], Some(31.0));

    // Push 10 more samples -> FIFO maintains exact capacity 30
    for i in 32..=41 {
        buf.push(Some(i as f64));
    }
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.samples[0], Some(12.0));
    assert_eq!(buf.samples[29], Some(41.0));

    // Clear buffer
    buf.clear();
    assert_eq!(buf.count_total(), 0);
    assert_eq!(buf.samples.len(), 0);
}

#[test]
fn test_m5_buffer_cold_start_invariants() {
    let buf = RollingBuffer::new(30);

    // Empty buffer cold start contracts
    assert_eq!(buf.count_total(), 0);
    assert_eq!(buf.count_loss(), 0);
    assert_eq!(buf.mean_latency(), 0.0);
    assert_eq!(buf.jitter_stddev(), 0.0);
    assert_eq!(buf.packet_loss_pct(), 0.0);
    assert!(buf.valid_rtts().is_empty());
}

#[test]
fn test_m5_buffer_complete_blackout_999ms() {
    let mut buf = RollingBuffer::new(30);

    // 30 consecutive dropped probes (None)
    for _ in 0..30 {
        buf.push(None);
    }
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.count_loss(), 30);
    assert_eq!(buf.packet_loss_pct(), 100.0);
    assert_eq!(buf.valid_rtts().len(), 0);

    // Complete blackout must saturate mean latency to 999.0 ms
    assert_eq!(buf.mean_latency(), 999.0);
    // Jitter with 0 valid samples must be 0.0 ms
    assert_eq!(buf.jitter_stddev(), 0.0);
}

#[test]
fn test_m5_buffer_single_sample_zero_jitter() {
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(25.5));

    // M=1 sample: mean is 25.5, jitter stddev must guard M < 2 => 0.0
    assert_eq!(buf.count_total(), 1);
    assert_eq!(buf.mean_latency(), 25.5);
    assert_eq!(buf.jitter_stddev(), 0.0);
    assert_eq!(buf.packet_loss_pct(), 0.0);

    // Even if accompanied by 5 dropped probes, valid sample M=1 still guards jitter to 0.0
    for _ in 0..5 {
        buf.push(None);
    }
    assert_eq!(buf.count_total(), 6);
    assert_eq!(buf.valid_rtts().len(), 1);
    assert_eq!(buf.mean_latency(), 25.5);
    assert_eq!(buf.jitter_stddev(), 0.0);
}

#[test]
fn test_m5_buffer_alternating_known_stddev() {
    let mut buf = RollingBuffer::new(30);

    // Push alternating values: 10.0 and 20.0
    for _ in 0..15 {
        buf.push(Some(10.0));
        buf.push(Some(20.0));
    }
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.mean_latency(), 15.0);

    // Population variance: ((15 * (10-15)^2) + (15 * (20-15)^2)) / 30 = (15*25 + 15*25) / 30 = 25.0
    // Standard deviation: sqrt(25.0) = 5.0
    let jitter = buf.jitter_stddev();
    assert!((jitter - 5.0).abs() < 1e-9);
}

#[test]
fn test_m5_buffer_two_pass_vs_welford_precision() {
    let mut buf = RollingBuffer::new(30);

    // Test with high base offset: 100_000.0 + delta
    // Naive one-pass variance suffers catastrophic cancellation here.
    // Two-pass population standard deviation maintains exact precision.
    let base = 100_000.0;
    buf.push(Some(base + 1.0));
    buf.push(Some(base + 3.0));
    buf.push(Some(base + 5.0));
    buf.push(Some(base + 7.0));

    // Mean: base + 4.0
    assert_eq!(buf.mean_latency(), base + 4.0);

    // Deviations: -3, -1, +1, +3
    // Sum of squares: 9 + 1 + 1 + 9 = 20
    // Population variance: 20 / 4 = 5.0
    // Population stddev: sqrt(5.0) = 2.23606797749979
    let expected_stddev = 5.0_f64.sqrt();
    assert!((buf.jitter_stddev() - expected_stddev).abs() < 1e-9);
}

#[test]
fn test_m5_buffer_packet_loss_clamp_boundaries() {
    let mut buf = RollingBuffer::new(30);

    // 0 / 10 = 0.0%
    for _ in 0..10 {
        buf.push(Some(15.0));
    }
    assert_eq!(buf.packet_loss_pct(), 0.0);

    // 3 / 15 = 20.0%
    for _ in 0..5 {
        buf.push(None);
    }
    // Total is 15: 10 Some, 5 None => 5 / 15 = 33.333333333333336%
    assert!((buf.packet_loss_pct() - 33.333333333333336).abs() < 1e-9);

    // Overwrite all with None (30 None)
    for _ in 0..30 {
        buf.push(None);
    }
    assert_eq!(buf.packet_loss_pct(), 100.0);

    // Overwrite all with Some (30 Some)
    for _ in 0..30 {
        buf.push(Some(10.0));
    }
    assert_eq!(buf.packet_loss_pct(), 0.0);
}

#[test]
fn test_m5_bandwidth_differential_rates() {
    let t0 = Instant::now();
    let prev = BandwidthSample {
        rx_bytes: 1_000_000,
        tx_bytes: 500_000,
        timestamp: t0,
    };

    // 2.0 seconds elapsed: +200_000 rx, +100_000 tx
    let t1 = t0 + Duration::from_secs(2);
    let (rx_rate, tx_rate) = calculate_bandwidth_rates(&prev, 1_200_000, 600_000, t1);
    assert_eq!(rx_rate, 100_000);
    assert_eq!(tx_rate, 50_000);

    // Zero time delta guard: curr_time == prev.timestamp => returns (0, 0)
    let (rx_zero, tx_zero) = calculate_bandwidth_rates(&prev, 2_000_000, 2_000_000, t0);
    assert_eq!(rx_zero, 0);
    assert_eq!(tx_zero, 0);

    // Clock step backward guard: curr_time < prev.timestamp => returns (0, 0)
    let t_past = t0.checked_sub(Duration::from_secs(1)).unwrap_or(t0);
    let (rx_past, tx_past) = calculate_bandwidth_rates(&prev, 2_000_000, 2_000_000, t_past);
    assert_eq!(rx_past, 0);
    assert_eq!(tx_past, 0);

    // Counter rollover / reset: curr < prev => saturating_sub clamps delta to 0
    let (rx_reset, tx_reset) = calculate_bandwidth_rates(&prev, 500_000, 200_000, t1);
    assert_eq!(rx_reset, 0);
    assert_eq!(tx_reset, 0);
}

// ============================================================================
// 2. Route Scoring & Multi-Objective Formulas
// ============================================================================

#[test]
fn test_m5_scoring_latency_gradient_and_derivatives() {
    // S_lat = clamp(0, 100, 100 - 2*RTT - 3*Jitter - 30*Loss)
    // Baseline ideal: RTT=0, Jitter=0, Loss=0 => 100
    assert_eq!(score_latency(0.0, 0.0, 0.0), 100.0);

    // Sensitivity to RTT: -2.0 per ms
    assert_eq!(score_latency(10.0, 0.0, 0.0), 80.0);
    assert_eq!(score_latency(25.0, 0.0, 0.0), 50.0);
    assert_eq!(score_latency(50.0, 0.0, 0.0), 0.0);
    assert_eq!(score_latency(70.0, 0.0, 0.0), 0.0); // clamped at 0

    // Sensitivity to Jitter: -3.0 per ms
    assert_eq!(score_latency(0.0, 5.0, 0.0), 85.0);
    assert_eq!(score_latency(0.0, 10.0, 0.0), 70.0);
    assert_eq!(score_latency(0.0, 33.34, 0.0), 0.0); // clamped at 0

    // Sensitivity to Loss: -30.0 per 1% loss
    assert_eq!(score_latency(0.0, 0.0, 1.0), 70.0);
    assert_eq!(score_latency(0.0, 0.0, 2.0), 40.0);
    assert_eq!(score_latency(0.0, 0.0, 3.3333333333333335), 0.0);
    assert_eq!(score_latency(0.0, 0.0, 10.0), 0.0); // clamped at 0
}

#[test]
fn test_m5_scoring_stability_gradient_and_rtt_invariance() {
    // S_stab = clamp(0, 100, 100 - 10*Jitter - 40*Loss)
    // RTT is invariant: high RTT must not degrade stability score!
    assert_eq!(score_stability(0.0, 0.0), 100.0);

    // Sensitivity to Jitter: -10.0 per ms
    assert_eq!(score_stability(1.0, 0.0), 90.0);
    assert_eq!(score_stability(5.0, 0.0), 50.0);
    assert_eq!(score_stability(10.0, 0.0), 0.0);
    assert_eq!(score_stability(15.0, 0.0), 0.0); // clamped at 0

    // Sensitivity to Loss: -40.0 per 1% loss
    assert_eq!(score_stability(0.0, 1.0), 60.0);
    assert_eq!(score_stability(0.0, 2.0), 20.0);
    assert_eq!(score_stability(0.0, 2.5), 0.0);
    assert_eq!(score_stability(0.0, 5.0), 0.0); // clamped at 0
}

#[test]
fn test_m5_scoring_throughput_scaling_and_saturation() {
    // S_tp = clamp(0, 100, Capacity / 10.0)
    // 0 Mbps => 0.0
    assert_eq!(score_throughput(0), 0.0);

    // Linear scaling: 0.1 per Mbps
    assert_eq!(score_throughput(100), 10.0);
    assert_eq!(score_throughput(300), 30.0);
    assert_eq!(score_throughput(500), 50.0);

    // 1 Gbps (1000 Mbps) reaches saturation threshold 100.0
    assert_eq!(score_throughput(1000), 100.0);

    // Higher capacities clamp cleanly at 100.0
    assert_eq!(score_throughput(2500), 100.0);
    assert_eq!(score_throughput(10_000), 100.0);
}

#[test]
fn test_m5_scoring_balanced_weights_and_rounding() {
    // Balanced mode: S_comp = 0.55 * S_lat + 0.30 * S_stab + 0.15 * S_tp
    // Let RTT=10.0 (S_lat = 80), Jitter=0.0, Loss=0.0 (S_stab = 100), Capacity=1000 (S_tp = 100)
    // S_comp = 0.55 * 80 + 0.30 * 100 + 0.15 * 100 = 44.0 + 30.0 + 15.0 = 89.0
    let (comp, score) = score_composite(RouteGoal::Balanced, 10.0, 0.0, 0.0, 1000);
    assert_eq!(comp, 89);
    assert_eq!(score.composite, 89);
    assert_eq!(score.latency_score, 80);
    assert_eq!(score.stability_score, 100);
    assert_eq!(score.throughput_score, 100);

    // Test half-away-from-zero rounding:
    // If S_comp = 79.5 -> rounds to 80
    // S_lat = 100 (weight 0.55 => 55.0), S_stab = 50 (weight 0.30 => 15.0), S_tp = 63.3333... (weight 0.15 => 9.5)
    // 55.0 + 15.0 + 9.5 = 79.5 -> 80
    let (comp_round, _) = score_composite(RouteGoal::Balanced, 0.0, 5.0, 0.0, 633);
    // S_lat: 100 - 3*5 = 85.0
    // S_stab: 100 - 10*5 = 50.0
    // S_tp: 63.3
    // 0.55 * 85 + 0.30 * 50 + 0.15 * 63.3 = 46.75 + 15.0 + 9.495 = 71.245 -> 71
    assert_eq!(comp_round, 71);
}

#[test]
fn test_m5_scoring_all_four_modes_bounds() {
    let test_cases = vec![
        (0.0, 0.0, 0.0, 1000),
        (10.0, 1.0, 0.0, 1000),
        (50.0, 5.0, 2.0, 500),
        (100.0, 20.0, 10.0, 100),
        (999.0, 50.0, 100.0, 10),
    ];

    let goals = vec![
        RouteGoal::Latency,
        RouteGoal::LowestLatency,
        RouteGoal::Balanced,
        RouteGoal::Throughput,
        RouteGoal::Stability,
    ];

    for goal in goals {
        for &(rtt, jitter, loss, cap) in &test_cases {
            let (composite, score) = score_composite(goal, rtt, jitter, loss, cap);
            assert!(
                composite <= 100,
                "composite score {composite} exceeds 100 for {goal:?}"
            );
            assert!(
                score.latency_score <= 100,
                "latency score {} exceeds 100",
                score.latency_score
            );
            assert!(
                score.stability_score <= 100,
                "stability score {} exceeds 100",
                score.stability_score
            );
            assert!(
                score.throughput_score <= 100,
                "throughput score {} exceeds 100",
                score.throughput_score
            );
        }
    }
}

// ============================================================================
// 3. IEEE 754 Floating-Point Edge Cases & Sanitization
// ============================================================================

#[test]
fn test_m5_ieee754_nan_inputs_clamp_to_zero_score() {
    // NaN values must never propagate or create NaN scores; they sanitize to 0.0
    assert_eq!(score_latency(f64::NAN, 0.0, 0.0), 0.0);
    assert_eq!(score_latency(0.0, f64::NAN, 0.0), 0.0);
    assert_eq!(score_latency(0.0, 0.0, f64::NAN), 0.0);
    assert_eq!(score_latency(f64::NAN, f64::NAN, f64::NAN), 0.0);

    assert_eq!(score_stability(f64::NAN, 0.0), 0.0);
    assert_eq!(score_stability(0.0, f64::NAN), 0.0);
    assert_eq!(score_stability(f64::NAN, f64::NAN), 0.0);

    let (comp, score) = score_composite(RouteGoal::Balanced, f64::NAN, f64::NAN, f64::NAN, 0);
    assert_eq!(comp, 0);
    assert_eq!(score.composite, 0);
    assert_eq!(score.latency_score, 0);
    assert_eq!(score.stability_score, 0);
    assert_eq!(score.throughput_score, 0);
}

#[test]
fn test_m5_ieee754_positive_infinity_sanitization() {
    // Positive infinity in RTT/jitter/loss must sanitize to maximum penalty => score 0.0
    assert_eq!(score_latency(f64::INFINITY, 0.0, 0.0), 0.0);
    assert_eq!(score_latency(0.0, f64::INFINITY, 0.0), 0.0);
    assert_eq!(score_latency(0.0, 0.0, f64::INFINITY), 0.0);

    assert_eq!(score_stability(f64::INFINITY, 0.0), 0.0);
    assert_eq!(score_stability(0.0, f64::INFINITY), 0.0);

    let (comp, score) = score_composite(
        RouteGoal::Balanced,
        f64::INFINITY,
        f64::INFINITY,
        f64::INFINITY,
        0,
    );
    assert_eq!(comp, 0);
    assert_eq!(score.composite, 0);
}

#[test]
fn test_m5_ieee754_negative_infinity_and_clock_drift() {
    // Negative numbers and -Infinity (clock step-back) sanitize via .max(0.0) to 0.0 => score 100.0
    assert_eq!(score_latency(-100.0, 0.0, 0.0), 100.0);
    assert_eq!(score_latency(f64::NEG_INFINITY, 0.0, 0.0), 100.0);
    assert_eq!(score_stability(f64::NEG_INFINITY, 0.0), 100.0);
}

#[test]
fn test_m5_ieee754_signed_zero_handling() {
    // Signed zero (-0.0) must behave identically to +0.0
    assert_eq!(score_latency(-0.0, -0.0, -0.0), 100.0);
    assert_eq!(score_latency(0.0, 0.0, 0.0), 100.0);
    assert_eq!(score_stability(-0.0, -0.0), 100.0);
}

#[test]
fn test_m5_ieee754_subnormals_and_epsilon_differences() {
    let subnormal = f64::MIN_POSITIVE / 2.0;
    // Subnormal jitter must not produce NaN or panic
    let s_lat = score_latency(0.0, subnormal, 0.0);
    assert!((s_lat - 100.0).abs() < 1e-6);

    let s_stab = score_stability(subnormal, 0.0);
    assert!((s_stab - 100.0).abs() < 1e-6);
}

#[test]
fn test_m5_throughput_u64_max_overflow_safety() {
    // u64::MAX capacity must saturate cleanly to 100.0 without overflowing or panicking
    assert_eq!(score_throughput(u64::MAX), 100.0);

    let (comp, score) = score_composite(RouteGoal::Throughput, 0.0, 0.0, 0.0, u64::MAX);
    assert_eq!(comp, 100);
    assert_eq!(score.throughput_score, 100);
}
