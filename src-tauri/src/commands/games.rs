use crate::engine::GameDetectorEngine;
use crate::models::game::{DetectedProcess, InstalledGame};

/// Discovers installed games on the host system across Steam and desktop applications.
#[tauri::command]
pub async fn get_installed_games() -> Result<Vec<InstalledGame>, String> {
    Ok(GameDetectorEngine::scan_installed_games())
}

/// Discovers currently running gaming, launcher, and anti-cheat processes.
#[tauri::command]
pub async fn get_running_games() -> Result<Vec<DetectedProcess>, String> {
    Ok(GameDetectorEngine::scan_running_processes())
}
