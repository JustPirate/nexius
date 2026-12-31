use crate::engine::diagnostics::{self, DiagnosticsEngine};
use crate::models::{DiagnosticReport, NetworkDiagnosticReport};

#[tauri::command(rename_all = "snake_case")]
pub async fn run_diagnostics(adapter_name: Option<String>) -> Result<DiagnosticReport, String> {
    diagnostics::run_diagnostics(adapter_name).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn run_network_diagnostics(
    adapter_name: Option<String>,
) -> Result<NetworkDiagnosticReport, String> {
    DiagnosticsEngine::run_diagnostics(adapter_name).await
}
