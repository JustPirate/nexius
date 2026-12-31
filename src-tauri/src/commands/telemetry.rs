use crate::engine::TelemetryEngine;
use crate::models::TelemetryMetric;
use std::collections::HashMap;

#[tauri::command(rename_all = "snake_case")]
pub async fn get_live_metrics() -> Result<HashMap<String, TelemetryMetric>, String> {
    if let Some(engine) = TelemetryEngine::global() {
        return Ok(engine.get_live_metrics().await);
    }
    Ok(HashMap::new())
}
