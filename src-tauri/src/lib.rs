use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};

pub mod commands;
pub mod engine;
pub mod hal;
pub mod models;

#[cfg(test)]
pub(crate) fn test_global_state_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

async fn initialize_telemetry_and_optimizer_from_config(
    te: std::sync::Arc<engine::TelemetryEngine>,
    opt: std::sync::Arc<engine::RouteOptimizerEngine>,
    handle: Option<tauri::AppHandle>,
    cfg: Option<models::AppConfig>,
) -> tokio::task::JoinHandle<()> {
    if let Some(h) = handle {
        te.set_app_handle(h).await;
    }

    if let Some(ref c) = cfg {
        let adaptive_probes = c.settings.get("adaptiveProbes").copied().unwrap_or(true);
        te.set_adaptive_probes(adaptive_probes);
        opt.set_auto_routing(c.auto_route);
        opt.set_goal(models::RouteGoal::parse(&c.optimizer_goal))
            .await;
    }

    // Complete initial adapter enumeration and RouteOptimizerEngine reconciliation BEFORE
    // restoring persisted preferred_network or starting the background probe loop.
    let discovered = te.refresh_adapters().await.unwrap_or_default();

    if let Some(ref c) = cfg {
        let preferred_network = c.preferred_network.trim();
        if !preferred_network.is_empty() {
            if let Some(matched) = discovered
                .iter()
                .find(|a| a.name == preferred_network || a.id == preferred_network)
            {
                opt.notify_manual_switch(
                    &matched.name,
                    "Restored persisted preferred network from config".to_string(),
                )
                .await;
            }
        }
    }

    engine::TelemetryEngine::start_background_loop(te)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // Reconcile any stale nftables lockdown table from a prior crash
            #[cfg(target_os = "linux")]
            hal::LinuxFirewallManager::reconcile_startup();

            // Initialize Background TelemetryEngine & RouteOptimizerEngine sequentially
            let te = engine::TelemetryEngine::get_or_init();
            let opt = engine::RouteOptimizerEngine::get_or_init();
            let cfg = models::AppConfig::load_from_disk().ok();
            if let Some(ref c) = cfg {
                let adaptive_probes = c.settings.get("adaptiveProbes").copied().unwrap_or(true);
                te.set_adaptive_probes(adaptive_probes);
                opt.set_auto_routing(c.auto_route);
            }

            let te_clone = te.clone();
            let opt_clone = opt.clone();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let _loop_handle = initialize_telemetry_and_optimizer_from_config(
                    te_clone,
                    opt_clone,
                    Some(handle),
                    cfg,
                )
                .await;
            });
            app.manage(te);

            // Initialize Background ProcessWatcherEngine
            let pw = engine::ProcessWatcherEngine::get_or_init();
            let pw_clone = pw.clone();
            let handle_pw = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                pw_clone.set_app_handle(handle_pw).await;
            });
            engine::ProcessWatcherEngine::start_background_loop(pw.clone());
            app.manage(pw);

            // Initialize Background WatchdogEngine
            let watchdog = engine::WatchdogEngine::get_or_init();
            let watchdog_clone = watchdog.clone();
            let handle_wd = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                watchdog_clone.set_app_handle(handle_wd).await;
            });
            engine::WatchdogEngine::start_loop(watchdog.clone());
            engine::watchdog::register_panic_hook();
            engine::watchdog::register_signal_handlers();
            app.manage(watchdog);

            // Initialize Background GameDetectorEngine
            let handle_gd = app.handle().clone();
            engine::GameDetectorEngine::start_background_monitor(handle_gd);

            // 1. Build Tray Menu Items
            let show_i = MenuItem::with_id(app, "show", "Show Nexus Net", true, None::<&str>)?;
            let toggle_lockdown_i = MenuItem::with_id(app, "toggle_lockdown", "Toggle Gaming Lockdown", true, None::<&str>)?;
            let toggle_autoroute_i = MenuItem::with_id(app, "toggle_autoroute", "Toggle Auto-Route", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Nexus Net", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &toggle_lockdown_i, &toggle_autoroute_i, &quit_i])?;

            // 2. Resolve Window / Tray Icon with Infallible Fallback
            static FALLBACK_RGBA: [u8; 32 * 32 * 4] = [239; 32 * 32 * 4];
            let icon = app
                .default_window_icon()
                .cloned()
                .unwrap_or_else(|| tauri::image::Image::new(&FALLBACK_RGBA, 32, 32));

            // 3. Construct System Tray Icon
            let _tray = TrayIconBuilder::with_id("main")
                .tooltip("Nexus Net - Route Optimizer & Gaming Lockdown")
                .icon(icon)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    "toggle_lockdown" => {
                        use tauri::Emitter;
                        let _ = app.emit("tray://toggle-lockdown", ());
                    }
                    "toggle_autoroute" => {
                        use tauri::Emitter;
                        let _ = app.emit("tray://toggle-autoroute", ());
                    }
                    "quit" => {
                        tauri::async_runtime::block_on(async {
                            let _ = commands::firewall::emergency_unlock().await;
                        });
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            // Minimize to tray: Intercept window close request and hide window
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::adapters::get_network_adapters,
            commands::adapters::set_adapter_hardware_config,
            commands::diagnostics::run_network_diagnostics,
            commands::telemetry::get_live_metrics,
            commands::routes::evaluate_optimal_route,
            commands::routes::apply_preferred_route,
            commands::routes::get_application_routes,
            commands::routes::set_application_route,
            commands::firewall::set_gaming_lockdown,
            commands::firewall::emergency_unlock,
            commands::firewall::pulse_heartbeat,
            commands::adapters::refresh_network_adapters,
            commands::routes::set_auto_routing,
            commands::firewall::get_lockdown_status,
            commands::adapters::get_adapter_properties,
            commands::adapters::set_adapter_property,
            commands::adapters::reset_adapter_properties,
            commands::diagnostics::run_diagnostics,
            commands::games::scan_running_processes,
            commands::games::load_app_config,
            commands::games::save_app_config,
            commands::games::list_saved_profiles,
            commands::games::import_profile_json,
            commands::games::delete_saved_profile,
            commands::games::get_installed_games,
            commands::games::get_running_games,
            commands::privilege::get_privilege_status,
            commands::privilege::request_privilege_elevation,
            commands::system::set_autostart_enabled,
            commands::system::get_autostart_enabled,
            commands::system::send_desktop_notification,
            commands::system::pick_game_executable,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::*;
    use std::collections::HashMap;

    #[test]
    fn test_adapter_info_serde_protocol_compliance() {
        let json_data = r#"[
            {
                "id": "eth0",
                "name": "Ethernet",
                "display_name": "Intel(R) Ethernet Controller I225-V",
                "ip_addresses": ["192.168.1.150"],
                "gateway": "192.168.1.1",
                "is_up": true,
                "is_wireless": false,
                "link_speed_mbps": 1000,
                "current_metric": 25
            },
            {
                "id": "wlan0",
                "name": "Wi-Fi",
                "display_name": "Intel(R) Wi-Fi 6E AX211 160MHz",
                "ip_addresses": ["192.168.1.151"],
                "gateway": "192.168.1.1",
                "is_up": true,
                "is_wireless": true,
                "link_speed_mbps": 512,
                "current_metric": 10
            }
        ]"#;

        let adapters: Vec<AdapterInfo> =
            serde_json::from_str(json_data).expect("Must parse protocol JSON");
        assert_eq!(adapters.len(), 2);
        assert_eq!(adapters[0].id, "eth0");
        assert_eq!(adapters[0].name, "Ethernet");
        assert_eq!(adapters[0].link_speed_mbps, 1000);
        assert_eq!(adapters[1].name, "Wi-Fi");
        assert!(adapters[1].is_wireless);
        assert_eq!(adapters[1].current_metric, 10);

        let serialized = serde_json::to_string(&adapters).unwrap();
        let back: Vec<AdapterInfo> = serde_json::from_str(&serialized).unwrap();
        assert_eq!(adapters, back);
    }

    #[test]
    fn test_live_metrics_serde_protocol_compliance() {
        let json_data = r#"{
            "Wi-Fi": {
                "latency_ms": 9.2,
                "jitter_ms": 1.1,
                "packet_loss_pct": 0.0,
                "bytes_rx_sec": 67108864,
                "bytes_tx_sec": 19398656
            },
            "Ethernet": {
                "latency_ms": 21.0,
                "jitter_ms": 2.4,
                "packet_loss_pct": 0.0,
                "bytes_rx_sec": 131072000,
                "bytes_tx_sec": 131072000
            }
        }"#;

        let metrics: HashMap<String, TelemetryMetric> =
            serde_json::from_str(json_data).expect("Must parse metrics JSON");
        assert_eq!(metrics.len(), 2);
        let wifi = metrics.get("Wi-Fi").unwrap();
        assert_eq!(wifi.latency_ms, 9.2);
        assert_eq!(wifi.jitter_ms, 1.1);
        assert_eq!(wifi.bytes_rx_sec, 67108864);
    }

    #[test]
    fn test_lockdown_result_protocol_compliance() {
        let json_data = r#"{
            "status": "active",
            "blocked_app_count_estimate": 12,
            "expires_at_unix": 1735689600
        }"#;

        let result: LockdownResult =
            serde_json::from_str(json_data).expect("Must parse lockdown JSON");
        assert_eq!(result.status, "active");
        assert_eq!(result.blocked_app_count_estimate, 12);
        assert_eq!(result.expires_at_unix, 1735689600);
    }

    #[test]
    fn test_emergency_unlock_protocol_compliance() {
        let json_data = r#"{
            "cleared": true,
            "message": "All firewall restrictions removed; metrics normalized."
        }"#;

        let result: EmergencyUnlockResult =
            serde_json::from_str(json_data).expect("Must parse unlock JSON");
        assert!(result.cleared);
        assert_eq!(
            result.message,
            "All firewall restrictions removed; metrics normalized."
        );
    }

    #[test]
    fn test_route_rankings_protocol_compliance() {
        let json_data = r#"{
            "recommended_adapter": "Wi-Fi",
            "explanation": "Wi-Fi has the strongest latency-first score: 9.2 ms RTT, 1.1 ms jitter, and 0.0% measured loss.",
            "rankings": [
                {
                    "name": "Wi-Fi",
                    "score": 96,
                    "latency_score": 96,
                    "stability_score": 98,
                    "throughput_score": 51
                },
                {
                    "name": "Ethernet",
                    "score": 75,
                    "latency_score": 75,
                    "stability_score": 90,
                    "throughput_score": 100
                }
            ]
        }"#;

        let opt: OptimizationResult = serde_json::from_str(json_data).expect("Must parse opt JSON");
        assert_eq!(opt.recommended_adapter, "Wi-Fi");
        assert_eq!(opt.rankings.len(), 2);
        assert_eq!(opt.rankings[0].score, 96);
    }

    static TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[tokio::test]
    async fn test_command_handlers_execution() {
        let _state_guard = crate::test_global_state_lock().lock().await;
        let adapters = commands::adapters::get_network_adapters().await.unwrap();
        let refreshed = commands::adapters::refresh_network_adapters()
            .await
            .unwrap();
        assert_eq!(adapters.len(), refreshed.len());
        for ad in &adapters {
            assert!(!ad.id.is_empty());
            assert!(!ad.name.is_empty());
        }

        let engine = crate::engine::TelemetryEngine::get_or_init();
        engine
            .record_probe_sample("Wi-Fi", Some(8.1), 30_000_000, 10_000_000, 512)
            .await;
        engine
            .record_probe_sample("Wi-Fi", Some(10.3), 67_108_864, 19_398_656, 512)
            .await;
        engine
            .record_probe_sample("Ethernet", Some(18.6), 60_000_000, 60_000_000, 1000)
            .await;
        engine
            .record_probe_sample("Ethernet", Some(23.4), 131_072_000, 131_072_000, 1000)
            .await;
        let metrics = commands::telemetry::get_live_metrics().await.unwrap();
        for key in metrics.keys() {
            assert!(adapters.iter().any(|a| &a.name == key));
        }

        let opt_res =
            commands::routes::evaluate_optimal_route(Some("latency".into()), None, None).await;
        if adapters.is_empty() {
            assert!(opt_res.is_err());
        } else {
            let opt = opt_res.unwrap();
            assert_eq!(opt.rankings.len(), adapters.len());
            assert!(!opt.recommended_adapter.is_empty());
        }

        assert!(!commands::routes::set_auto_routing(false).await.unwrap());
        assert!(commands::routes::set_auto_routing(true).await.unwrap());

        let procs = commands::games::scan_running_processes().await.unwrap();
        assert!(!procs.is_empty());

        let lock_status = commands::firewall::get_lockdown_status().await.unwrap();
        assert!(!lock_status.active);

        #[cfg(target_os = "linux")]
        if !hal::linux::LinuxNetworkManager::has_net_admin_capability() {
            if let Some(ad) = adapters.first() {
                assert!(
                    commands::routes::apply_preferred_route(ad.name.clone(), Some(true))
                        .await
                        .is_err(),
                    "apply_preferred_route must fail without CAP_NET_ADMIN"
                );
                assert!(
                    commands::adapters::set_adapter_property(
                        ad.name.clone(),
                        "mtu".to_string(),
                        "1480".to_string(),
                    )
                    .await
                    .is_err(),
                    "set_adapter_property must fail without CAP_NET_ADMIN"
                );
            }
            assert!(
                commands::firewall::set_gaming_lockdown(
                    Some(true),
                    None,
                    Some(vec!["cs2.exe".into()]),
                    Some(15),
                    None,
                )
                .await
                .is_err(),
                "set_gaming_lockdown must fail without CAP_NET_ADMIN"
            );
        }

        let pulse = commands::firewall::pulse_heartbeat().await.unwrap();
        assert!(pulse);

        let unlock = commands::firewall::emergency_unlock().await.unwrap();
        assert!(unlock.cleared);
        assert!(unlock.success);

        crate::hal::set_network_manager_override(None);
    }

    #[tokio::test]
    async fn test_get_network_adapters_empty_hal_returns_empty_vec_never_mock() {
        let _guard = crate::test_global_state_lock().lock().await;

        let empty_mgr = std::sync::Arc::new(
            crate::hal::LinuxNetworkManager::new_with_sysfs("/nonexistent_sysfs_test_dir"),
        );
        crate::hal::set_network_manager_override(Some(empty_mgr));

        if let Some(engine) = crate::engine::TelemetryEngine::global() {
            let _ = engine.refresh_adapters().await;
        }

        let result = commands::adapters::get_network_adapters().await;
        assert!(result.is_ok(), "Expected Ok result when HAL returns empty adapters");
        let adapters = result.unwrap();
        assert!(
            adapters.is_empty(),
            "Expected empty vector from live HAL enumeration, but got {} adapters",
            adapters.len()
        );

        crate::hal::set_network_manager_override(None);
    }

    #[tokio::test]
    async fn test_get_network_adapters_hal_error_propagates() {
        let _guard = crate::test_global_state_lock().lock().await;

        struct FailingNetMgr;
        #[async_trait::async_trait]
        impl crate::hal::NetworkManager for FailingNetMgr {
            async fn enumerate_adapters(&self) -> Result<Vec<crate::models::AdapterInfo>, String> {
                Err("Netlink enumeration failed".to_string())
            }
            async fn set_interface_metric(&self, _: &str, _: u32) -> Result<(), String> {
                Err("Netlink enumeration failed".to_string())
            }
            async fn restore_default_metrics(&self) -> Result<(), String> {
                Ok(())
            }
        }

        let fail_mgr = std::sync::Arc::new(FailingNetMgr);
        crate::hal::set_network_manager_override(Some(fail_mgr.clone()));

        if let Some(engine) = crate::engine::TelemetryEngine::global() {
            let empty_mgr = std::sync::Arc::new(
                crate::hal::LinuxNetworkManager::new_with_sysfs("/nonexistent_sysfs_test_dir"),
            );
            crate::hal::set_network_manager_override(Some(empty_mgr));
            let _ = engine.refresh_adapters().await;
            crate::hal::set_network_manager_override(Some(fail_mgr));
        }

        let result = commands::adapters::get_network_adapters().await;
        assert!(
            result.is_err(),
            "Expected error to propagate from HAL, but got Ok({:?})",
            result
        );
        let err_msg = result.unwrap_err();
        assert!(
            err_msg.contains("Netlink enumeration failed"),
            "Expected netlink failure message, got: {}",
            err_msg
        );

        crate::hal::set_network_manager_override(None);
    }

    #[tokio::test]
    async fn test_get_live_metrics_returns_live_or_empty_never_mock() {
        let _guard = TEST_LOCK.lock().await;

        let result = commands::telemetry::get_live_metrics().await;
        assert!(result.is_ok(), "Expected Ok result from get_live_metrics");
        let metrics = result.unwrap();

        // If TelemetryEngine::global() is None in this process context, the returned map must be empty
        if crate::engine::TelemetryEngine::global().is_none() {
            assert!(
                metrics.is_empty(),
                "Expected empty metrics from get_live_metrics when engine is uninitialized, got {} items",
                metrics.len()
            );
            let mock_keys = ["Wi-Fi", "Ethernet", "USB tethering"];
            for key in &mock_keys {
                assert!(
                    !metrics.contains_key(*key),
                    "Found unexpected mock metric key in uninitialized response: {}",
                    key
                );
            }
        }
    }

    #[tokio::test]
    async fn test_get_live_metrics_live_probes_returned() {
        let _guard = TEST_LOCK.lock().await;

        let engine = crate::engine::TelemetryEngine::get_or_init();
        let test_adapter = "test-live-probe-adapter";

        // Record a distinctive live probe sample
        engine
            .record_probe_sample(test_adapter, Some(15.5), 100_000, 50_000, 1000)
            .await;

        let result = commands::telemetry::get_live_metrics().await;
        assert!(
            result.is_ok(),
            "Expected Ok result when TelemetryEngine is active"
        );
        let metrics = result.unwrap();

        assert!(
            metrics.contains_key(test_adapter),
            "Expected live metrics to contain test adapter '{}'",
            test_adapter
        );

        let metric = metrics.get(test_adapter).unwrap();
        assert_eq!(metric.latency_ms, 15.5);
        assert_eq!(metric.throughput_mbps, Some(1000.0));
    }

    struct ConfigDirEnvGuard {
        _lock: tokio::sync::MutexGuard<'static, ()>,
        prev: Option<std::ffi::OsString>,
        tmp_dir: std::path::PathBuf,
    }

    impl ConfigDirEnvGuard {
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

    impl Drop for ConfigDirEnvGuard {
        fn drop(&mut self) {
            match &self.prev {
                Some(v) => std::env::set_var("NEXUS_NET_CONFIG_DIR", v),
                None => std::env::remove_var("NEXUS_NET_CONFIG_DIR"),
            }
            let _ = std::fs::remove_dir_all(&self.tmp_dir);
        }
    }

    #[tokio::test]
    async fn test_config_and_profile_commands_roundtrip() {
        let tmp_dir =
            std::env::temp_dir().join(format!("nexus_net_lib_test_{}", std::process::id()));
        let _env_guard = ConfigDirEnvGuard::new(tmp_dir).await;

        let mut cfg = commands::games::load_app_config().await.unwrap();
        cfg.optimizer_goal = "balanced".to_string();
        cfg.custom_games.push("TestGame.exe".to_string());
        commands::games::save_app_config(cfg.clone()).await.unwrap();

        let loaded = commands::games::load_app_config().await.unwrap();
        assert_eq!(loaded.optimizer_goal, "balanced");
        assert!(loaded.custom_games.contains(&"TestGame.exe".to_string()));

        let profile_json = r#"{
            "name": "Lib Test Profile",
            "version": "1.0.0",
            "game": "Counter-Strike 2",
            "target_executables": ["cs2", "cs2.exe"],
            "recommended_objective": "latency",
            "suggested_allowlist": ["Selected game", "Voice chat"],
            "author": "Tester",
            "verified": false
        }"#;
        let imported = commands::games::import_profile_json(profile_json.to_string())
            .await
            .unwrap();
        assert_eq!(imported.name, "Lib Test Profile");

        let listed = commands::games::list_saved_profiles().await.unwrap();
        assert_eq!(listed.len(), 1);

        commands::games::delete_saved_profile("Lib Test Profile".to_string())
            .await
            .unwrap();
        let listed_after = commands::games::list_saved_profiles().await.unwrap();
        assert!(listed_after.is_empty());
    }

    #[tokio::test]
    async fn test_startup_config_ordering_refreshes_adapters_before_preferred_network() {
        use async_trait::async_trait;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        struct StartupOrderNetworkManager {
            enumerate_calls: AtomicUsize,
            adapters: Vec<AdapterInfo>,
        }

        #[async_trait]
        impl hal::NetworkManager for StartupOrderNetworkManager {
            async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
                self.enumerate_calls.fetch_add(1, Ordering::SeqCst);
                Ok(self.adapters.clone())
            }

            async fn set_interface_metric(
                &self,
                _adapter_name: &str,
                _metric: u32,
            ) -> Result<(), String> {
                Ok(())
            }

            async fn restore_default_metrics(&self) -> Result<(), String> {
                Ok(())
            }
        }

        let _state_guard = crate::test_global_state_lock().lock().await;

        let mgr = Arc::new(StartupOrderNetworkManager {
            enumerate_calls: AtomicUsize::new(0),
            adapters: vec![
                AdapterInfo {
                    id: "eth0".to_string(),
                    name: "Ethernet".to_string(),
                    display_name: "Ethernet".to_string(),
                    ip_addresses: vec!["192.168.1.10".to_string()],
                    gateway: Some("192.168.1.1".to_string()),
                    is_up: true,
                    is_wireless: false,
                    link_speed_mbps: 1000,
                    current_metric: 10,
                    adapter_type: Some("Ethernet".to_string()),
                    ip_address: Some("192.168.1.10".to_string()),
                    is_active: Some(true),
                    is_default: Some(true),
                },
                AdapterInfo {
                    id: "wlan0".to_string(),
                    name: "Wi-Fi".to_string(),
                    display_name: "Wi-Fi".to_string(),
                    ip_addresses: vec!["192.168.1.11".to_string()],
                    gateway: Some("192.168.1.1".to_string()),
                    is_up: true,
                    is_wireless: true,
                    link_speed_mbps: 500,
                    current_metric: 35,
                    adapter_type: Some("Wi-Fi".to_string()),
                    ip_address: Some("192.168.1.11".to_string()),
                    is_active: Some(true),
                    is_default: Some(false),
                },
            ],
        });

        let te = Arc::new(engine::TelemetryEngine::with_network_manager(mgr.clone()));
        let opt = engine::RouteOptimizerEngine::get_or_init();

        let mut cfg = AppConfig::default();
        cfg.auto_route = false;
        cfg.optimizer_goal = "balanced".to_string();
        cfg.preferred_network = "wlan0".to_string();

        let loop_handle = initialize_telemetry_and_optimizer_from_config(
            te.clone(),
            opt.clone(),
            None,
            Some(cfg),
        )
        .await;

        assert!(mgr.enumerate_calls.load(Ordering::SeqCst) >= 1);
        assert_eq!(te.get_adapters().await.len(), 2);
        assert_eq!(opt.get_active_adapter().await, "Wi-Fi");
        assert_eq!(opt.get_goal().await, RouteGoal::Balanced);
        assert!(!opt.is_auto_routing());

        te.shutdown();
        let _ = loop_handle.await;

        // If preferred_network does not match any discovered adapter from a cold start,
        // reconcile selects the default adapter cleanly instead of adopting "missing0".
        opt.notify_manual_switch("", "Reset to cold-start empty adapter".to_string())
            .await;
        let te2 = Arc::new(engine::TelemetryEngine::with_network_manager(mgr.clone()));
        let mut cfg2 = AppConfig::default();
        cfg2.auto_route = true;
        cfg2.optimizer_goal = "latency".to_string();
        cfg2.preferred_network = "missing0".to_string();

        let loop_handle2 = initialize_telemetry_and_optimizer_from_config(
            te2.clone(),
            opt.clone(),
            None,
            Some(cfg2),
        )
        .await;

        assert_eq!(opt.get_active_adapter().await, "Ethernet");
        assert_eq!(opt.get_goal().await, RouteGoal::Latency);
        assert!(opt.is_auto_routing());

        te2.shutdown();
        let _ = loop_handle2.await;
    }
}
