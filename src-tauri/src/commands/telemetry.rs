use crate::engine::TelemetryEngine;
use crate::models::TelemetryMetric;
use std::collections::HashMap;

#[tauri::command(rename_all = "snake_case")]
pub async fn get_live_metrics() -> Result<HashMap<String, TelemetryMetric>, String> {
    if let Some(engine) = TelemetryEngine::global() {
        let metrics = engine.get_live_metrics().await;
        if !metrics.is_empty() {
            return Ok(metrics);
        }
    }
    Ok(TelemetryMetric::mock_metrics())
}
