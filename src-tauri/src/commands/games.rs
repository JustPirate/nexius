use crate::engine::{GameDetectorEngine, ProcessWatcherEngine};
use crate::models::game::{DetectedProcess, InstalledGame};
use crate::models::{AppConfig, RunningProcess, SavedProfile};

#[tauri::command(rename_all = "snake_case")]
pub async fn scan_running_processes() -> Result<Vec<RunningProcess>, String> {
    let engine = ProcessWatcherEngine::get_or_init();
    engine.scan_running_processes().await
}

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

#[tauri::command(rename_all = "snake_case")]
pub async fn load_app_config() -> Result<AppConfig, String> {
    AppConfig::load_from_disk()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn save_app_config(config: AppConfig) -> Result<(), String> {
    config.save_to_disk()?;
    let adaptive_probes = config
        .settings
        .get("adaptiveProbes")
        .copied()
        .unwrap_or(true);
    crate::engine::TelemetryEngine::get_or_init().set_adaptive_probes(adaptive_probes);

    let opt = crate::engine::RouteOptimizerEngine::get_or_init();
    opt.set_auto_routing(config.auto_route);
    opt.set_goal(crate::models::RouteGoal::parse(&config.optimizer_goal))
        .await;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_saved_profiles() -> Result<Vec<SavedProfile>, String> {
    SavedProfile::list_from_disk()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn import_profile_json(json_content: String) -> Result<SavedProfile, String> {
    SavedProfile::import_json(&json_content)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_saved_profile(name: String) -> Result<(), String> {
    SavedProfile::delete_by_name(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::RouteOptimizerEngine;
    use crate::models::RouteGoal;

    struct ConfigEnvGuard {
        _lock: tokio::sync::MutexGuard<'static, ()>,
        prev: Option<std::ffi::OsString>,
        tmp_dir: std::path::PathBuf,
    }

    impl ConfigEnvGuard {
        async fn new(tmp_dir: std::path::PathBuf) -> Self {
            let lock = crate::test_global_state_lock().lock().await;
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let prev = std::env::var_os("NEXUS_NET_CONFIG_DIR");
            std::env::set_var("NEXUS_NET_CONFIG_DIR", &tmp_dir);
            Self {
                _lock: lock,
                prev,
                tmp_dir,
            }
        }
    }

    impl Drop for ConfigEnvGuard {
        fn drop(&mut self) {
            match &self.prev {
                Some(v) => std::env::set_var("NEXUS_NET_CONFIG_DIR", v),
                None => std::env::remove_var("NEXUS_NET_CONFIG_DIR"),
            }
            let _ = std::fs::remove_dir_all(&self.tmp_dir);
        }
    }

    #[tokio::test]
    async fn test_save_app_config_updates_route_optimizer_goal_and_auto_route() {
        let tmp_dir =
            std::env::temp_dir().join(format!("nexus_net_games_cfg_test_{}", std::process::id()));
        let _guard = ConfigEnvGuard::new(tmp_dir).await;

        let opt = RouteOptimizerEngine::get_or_init();

        let mut cfg = AppConfig::default();
        cfg.auto_route = false;
        cfg.optimizer_goal = "throughput".to_string();
        save_app_config(cfg).await.unwrap();

        assert!(!opt.is_auto_routing());
        assert_eq!(opt.get_goal().await, RouteGoal::Throughput);

        let mut cfg2 = AppConfig::default();
        cfg2.auto_route = true;
        cfg2.optimizer_goal = "stability".to_string();
        save_app_config(cfg2).await.unwrap();

        assert!(opt.is_auto_routing());
        assert_eq!(opt.get_goal().await, RouteGoal::Stability);
    }
}
