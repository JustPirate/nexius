use crate::engine::diagnostics::DiagnosticsEngine;
use crate::models::DiagnosticReport;

#[tauri::command(rename_all = "snake_case")]
pub async fn run_network_diagnostics(
    adapter_name: Option<String>,
) -> Result<DiagnosticReport, String> {
    DiagnosticsEngine::run_diagnostics(adapter_name).await
}
