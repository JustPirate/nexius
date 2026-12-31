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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticStageResult {
    pub stage_name: String,
    pub passed: bool,
    pub value: String,
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetworkDiagnosticReport {
    pub adapter: String,
    pub latency: f64,
    pub jitter: f64,
    pub loss: f64,
    pub throughput: f64,
    pub bufferbloat_delta_ms: f64,
    pub bottleneck_analysis: String,
    pub stages: Vec<DiagnosticStageResult>,
    pub timestamp: String,
}
