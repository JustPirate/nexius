use serde::{Deserialize, Serialize};
#[cfg(any(test, feature = "test-helpers"))]
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryMetric {
    pub latency_ms: f64,
    pub jitter_ms: f64,
    pub packet_loss_pct: f64,
    #[serde(default)]
    pub bytes_rx_sec: u64,
    #[serde(default)]
    pub bytes_tx_sec: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub throughput_mbps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_updated: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryTickEvent {
    pub adapter: String,
    pub latency: f64,
    pub jitter: f64,
    pub loss: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub throughput: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<u64>,
}

#[cfg(any(test, feature = "test-helpers"))]
impl TelemetryMetric {
    #[doc(hidden)]
    #[deprecated(
        since = "0.1.0",
        note = "TelemetryMetric::mock_metrics() is deprecated under Milestone 12 and gated exclusively for test fixtures. Inaccessible in production release builds."
    )]
    pub fn mock_metrics() -> HashMap<String, Self> {
        let mut map = HashMap::new();
        map.insert(
            "Wi-Fi".to_string(),
            Self {
                latency_ms: 9.2,
                jitter_ms: 1.1,
                packet_loss_pct: 0.0,
                bytes_rx_sec: 67108864,
                bytes_tx_sec: 19398656,
                throughput_mbps: Some(512.0),
                last_updated: Some(1793235600),
            },
        );
        map.insert(
            "Ethernet".to_string(),
            Self {
                latency_ms: 21.0,
                jitter_ms: 2.4,
                packet_loss_pct: 0.0,
                bytes_rx_sec: 131072000,
                bytes_tx_sec: 131072000,
                throughput_mbps: Some(1000.0),
                last_updated: Some(1793235600),
            },
        );
        map.insert(
            "USB tethering".to_string(),
            Self {
                latency_ms: 28.0,
                jitter_ms: 4.8,
                packet_loss_pct: 0.0,
                bytes_rx_sec: 40894464,
                bytes_tx_sec: 12582912,
                throughput_mbps: Some(312.0),
                last_updated: Some(1793235600),
            },
        );
        map
    }
}
