use crate::engine::TelemetryEngine;
use crate::hal::{get_adapter_tuner, get_network_manager};
use crate::models::{AdapterInfo, AdapterProperty, AdapterTuningConfig, AdapterTuningResult};

#[tauri::command(rename_all = "snake_case")]
pub async fn get_network_adapters() -> Result<Vec<AdapterInfo>, String> {
    if let Some(engine) = TelemetryEngine::global() {
        let adapters = engine.get_adapters().await;
        if !adapters.is_empty() {
            return Ok(adapters);
        }
    }
    let manager = get_network_manager();
    manager.enumerate_adapters().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn refresh_network_adapters() -> Result<Vec<AdapterInfo>, String> {
    let engine = TelemetryEngine::get_or_init();
    engine.refresh_adapters().await
}

async fn resolve_tuner_adapter_id(adapter_name: &str) -> Result<String, String> {
    let trimmed = adapter_name.trim();
    if trimmed.is_empty() {
        return Err("Adapter name must not be empty".to_string());
    }
    let adapters = get_network_adapters().await?;
    if let Some(matched) = adapters
        .iter()
        .find(|a| a.name == trimmed || a.id == trimmed)
    {
        #[cfg(target_os = "windows")]
        {
            return Ok(matched.name.clone());
        }
        #[cfg(not(target_os = "windows"))]
        {
            return Ok(matched.id.clone());
        }
    }
    Ok(trimmed.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_adapter_properties(adapter_name: String) -> Result<Vec<AdapterProperty>, String> {
    let resolved = resolve_tuner_adapter_id(&adapter_name).await?;
    let tuner = get_adapter_tuner();
    tuner.get_advanced_properties(&resolved).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_adapter_property(
    adapter_name: String,
    key: String,
    value: String,
) -> Result<(), String> {
    let resolved = resolve_tuner_adapter_id(&adapter_name).await?;
    let tuner = get_adapter_tuner();
    tuner.set_property(&resolved, &key, &value).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reset_adapter_properties(
    adapter_name: String,
) -> Result<Vec<AdapterProperty>, String> {
    let resolved = resolve_tuner_adapter_id(&adapter_name).await?;
    let tuner = get_adapter_tuner();
    tuner.reset_properties(&resolved).await?;
    tuner.get_advanced_properties(&resolved).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_adapter_hardware_config(
    adapter_name: String,
    config: AdapterTuningConfig,
) -> Result<AdapterTuningResult, String> {
    let manager = get_network_manager();
    manager.tune_adapter_hardware(&adapter_name, &config).await
}

