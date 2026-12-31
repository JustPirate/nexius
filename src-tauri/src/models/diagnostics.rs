use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticStage {
    pub name: String,
    pub description: String,
    /// `"passed" | "warn" | "failed"`
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticReport {
    pub adapter: String,
    pub measured_latency_ms: f64,
    pub measured_jitter_ms: f64,
    pub measured_loss_pct: f64,
    pub measured_throughput_mbps: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bufferbloat_delta_ms: Option<f64>,
    pub interface_status: String,
    pub bottleneck_summary: String,
    pub stages: Vec<DiagnosticStage>,
    pub timestamp_unix: u64,
}
