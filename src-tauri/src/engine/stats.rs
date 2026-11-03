//! Rolling Telemetry Statistics & Ring Buffer Engine (N=30)
//!
//! Provides fixed-capacity sliding window storage and statistical calculations:
//! - Mean Latency: arithmetic mean over valid received samples (M <= 30);
//!   returns 999.0 ms on 100% loss (M=0, N>0); returns 0.0 ms on cold start (N=0).
//! - Jitter: population standard deviation (denominator M); returns 0.0 ms for M < 2.
//! - Packet Loss: percentage of dropped probes over total attempts (0.0% to 100.0%).
//! - Bandwidth Differential Rates: bytes/sec calculation with clock-reset and counter-rollover protection.

use std::time::Instant;

/// Fixed-capacity rolling circular buffer storing latency samples.
#[derive(Debug, Clone)]
pub struct RollingBuffer {
    pub capacity: usize,
    /// Vector of latency samples: `Some(rtt_ms)` on success, `None` on dropped/timed-out probe.
    pub samples: Vec<Option<f64>>,
}

impl RollingBuffer {
    /// Creates a new rolling buffer with the specified capacity (nominally N=30).
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            samples: Vec::with_capacity(capacity),
        }
    }

    /// Appends a new sample, evicting the oldest sample if at capacity (FIFO).
    pub fn push(&mut self, sample: Option<f64>) {
        if self.samples.len() >= self.capacity {
            self.samples.remove(0);
        }
        self.samples.push(sample);
    }

    /// Clears all recorded samples in the buffer.
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// Returns the total number of recorded attempts currently in the buffer ($N_{total}$).
    pub fn count_total(&self) -> usize {
        self.samples.len()
    }

    /// Returns the number of dropped or timed-out probe samples ($N_{loss}$).
    pub fn count_loss(&self) -> usize {
        self.samples.iter().filter(|s| s.is_none()).count()
    }

    /// Extracts all valid, received RTT values ($M$ samples).
    pub fn valid_rtts(&self) -> Vec<f64> {
        self.samples.iter().filter_map(|s| *s).collect()
    }

    /// Calculates the packet loss percentage $L \in [0.0, 100.0]$.
    /// Returns 0.0 on cold start ($N_{total} = 0$).
    pub fn packet_loss_pct(&self) -> f64 {
        let total = self.count_total();
        if total == 0 {
            return 0.0;
        }
        (self.count_loss() as f64 / total as f64) * 100.0
    }

    /// Calculates the rolling mean latency $\bar{x}$ over valid received samples.
    ///
    /// - Returns 0.0 ms on cold start ($N_{total} = 0$).
    /// - Returns 999.0 ms on complete blackout / 100% packet loss ($M = 0, N_{total} > 0$).
    pub fn mean_latency(&self) -> f64 {
        let valid = self.valid_rtts();
        if valid.is_empty() {
            if self.samples.is_empty() {
                0.0
            } else {
                999.0
            }
        } else {
            let sum: f64 = valid.iter().sum();
            sum / valid.len() as f64
        }
    }

    /// Calculates the rolling jitter population standard deviation $\sigma$.
    ///
    /// Uses denominator $M$ (population std dev). Returns 0.0 ms for $M < 2$.
    pub fn jitter_stddev(&self) -> f64 {
        let valid = self.valid_rtts();
        let m = valid.len();
        if m < 2 {
            return 0.0;
        }
        let mean = self.mean_latency();
        let variance_sum: f64 = valid.iter().map(|x| (x - mean).powi(2)).sum();
        (variance_sum / m as f64).sqrt()
    }
}

/// Snapshot of interface octet counters and capture instant.
#[derive(Debug, Clone)]
pub struct BandwidthSample {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub timestamp: Instant,
}

impl BandwidthSample {
    pub fn new(rx_bytes: u64, tx_bytes: u64) -> Self {
        Self {
            rx_bytes,
            tx_bytes,
            timestamp: Instant::now(),
        }
    }
}

/// Calculates differential transfer rates (bytes/second) between two octet counter readings.
///
/// Includes protection against:
/// - Counter reset / rollover ($\text{curr} < \text{prev} \implies \Delta = 0$)
/// - Clock step backward ($\Delta t \le 0.0 \implies \text{rates} = (0, 0)$)
pub fn calculate_bandwidth_rates(
    prev: &BandwidthSample,
    curr_rx: u64,
    curr_tx: u64,
    curr_time: Instant,
) -> (u64, u64) {
    if curr_time <= prev.timestamp {
        return (0, 0);
    }

    let delta_secs = (curr_time - prev.timestamp).as_secs_f64();
    if delta_secs <= 0.0 {
        return (0, 0);
    }

    let delta_rx = curr_rx.saturating_sub(prev.rx_bytes);
    let delta_tx = curr_tx.saturating_sub(prev.tx_bytes);

    let rx_rate = (delta_rx as f64 / delta_secs) as u64;
    let tx_rate = (delta_tx as f64 / delta_secs) as u64;

    (rx_rate, tx_rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_buffer_capacity_fixed_30() {
        let buf = RollingBuffer::new(30);
        assert_eq!(buf.capacity, 30);
        assert_eq!(buf.count_total(), 0);
    }

    #[test]
    fn test_fifo_eviction_on_overflow() {
        let mut buf = RollingBuffer::new(30);
        for i in 1..=35 {
            buf.push(Some(i as f64));
        }
        assert_eq!(buf.count_total(), 30);
        assert_eq!(buf.samples[0], Some(6.0));
        assert_eq!(buf.samples[29], Some(35.0));
    }

    #[test]
    fn test_mean_latency_normal() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(10.0));
        buf.push(Some(20.0));
        buf.push(Some(30.0));
        assert_eq!(buf.mean_latency(), 20.0);
    }

    #[test]
    fn test_jitter_standard_deviation_identical() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..10 {
            buf.push(Some(15.0));
        }
        assert_eq!(buf.jitter_stddev(), 0.0);
    }

    #[test]
    fn test_jitter_standard_deviation_calculated() {
        let mut buf = RollingBuffer::new(30);
        buf.push(Some(10.0));
        buf.push(Some(20.0));
        // mean = 15. variance = ((10-15)^2 + (20-15)^2)/2 = (25 + 25)/2 = 25. stddev = 5.0
        assert_eq!(buf.jitter_stddev(), 5.0);
    }

    #[test]
    fn test_packet_loss_percentage() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..8 {
            buf.push(Some(12.0));
        }
        buf.push(None);
        buf.push(None);
        assert_eq!(buf.packet_loss_pct(), 20.0);
    }

    #[test]
    fn test_saturated_latency_on_complete_blackout() {
        let mut buf = RollingBuffer::new(30);
        for _ in 0..5 {
            buf.push(None);
        }
        assert_eq!(buf.mean_latency(), 999.0);
    }

    #[test]
    fn test_bandwidth_rate_calculation() {
        let t0 = Instant::now();
        let prev = BandwidthSample {
            rx_bytes: 100_000,
            tx_bytes: 50_000,
            timestamp: t0,
        };
        let t1 = t0 + std::time::Duration::from_secs(2);
        let (rx_rate, tx_rate) = calculate_bandwidth_rates(&prev, 200_000, 70_000, t1);
        assert_eq!(rx_rate, 50_000);
        assert_eq!(tx_rate, 10_000);
    }

    #[test]
    fn test_bandwidth_rollover_protection() {
        let t0 = Instant::now();
        let prev = BandwidthSample {
            rx_bytes: 500_000,
            tx_bytes: 300_000,
            timestamp: t0,
        };
        let t1 = t0 + std::time::Duration::from_secs(1);
        let (rx_rate, tx_rate) = calculate_bandwidth_rates(&prev, 100_000, 300_000, t1);
        assert_eq!(rx_rate, 0);
        assert_eq!(tx_rate, 0);
    }
}
