use crate::engine::TelemetryEngine;
use crate::hal::get_network_manager;
use crate::models::{AdapterInfo, AdapterTuningConfig, AdapterTuningResult};

#[tauri::command(rename_all = "snake_case")]
pub async fn get_network_adapters() -> Result<Vec<AdapterInfo>, String> {
    if let Some(engine) = TelemetryEngine::global() {
        let adapters = engine.get_adapters().await;
        if !adapters.is_empty() {
            return Ok(adapters);
        }
    }
    let manager = get_network_manager();
    let adapters = manager.enumerate_adapters().await?;
    Ok(adapters)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_adapter_hardware_config(
    adapter_name: String,
    config: AdapterTuningConfig,
) -> Result<AdapterTuningResult, String> {
    let manager = get_network_manager();
    manager.tune_adapter_hardware(&adapter_name, &config).await
}

