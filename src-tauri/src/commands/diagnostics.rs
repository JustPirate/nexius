use crate::engine::diagnostics;
use crate::models::DiagnosticReport;

#[tauri::command(rename_all = "snake_case")]
pub async fn run_diagnostics(adapter_name: Option<String>) -> Result<DiagnosticReport, String> {
    diagnostics::run_diagnostics(adapter_name).await
}
