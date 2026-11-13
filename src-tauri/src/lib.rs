use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};

pub mod commands;
pub mod engine;
pub mod hal;
pub mod models;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // Initialize Background TelemetryEngine
            let te = engine::TelemetryEngine::get_or_init();
            let te_clone = te.clone();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                te_clone.set_app_handle(handle).await;
            });
            engine::TelemetryEngine::start_background_loop(te.clone());
            app.manage(te);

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
            "expires_at_unix": 1793235600
        }"#;

        let result: LockdownResult =
            serde_json::from_str(json_data).expect("Must parse lockdown JSON");
        assert_eq!(result.status, "active");
        assert_eq!(result.blocked_app_count_estimate, 12);
        assert_eq!(result.expires_at_unix, 1793235600);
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
            "explanation": "Wi-Fi has the strongest latency-first score: 9.2 ms RTT, 1.1 ms jitter, and 0.0% sample loss.",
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
        let _guard = TEST_LOCK.lock().await;
        crate::hal::set_network_manager_override(Some(std::sync::Arc::new(
            crate::hal::mock::MockNetworkManager::new(),
        )));
        let adapters = commands::adapters::get_network_adapters().await.unwrap();
        assert!(adapters.len() >= 2);
        assert_eq!(adapters[0].name, "Ethernet");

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
        assert!(metrics.contains_key("Wi-Fi"));
        assert!(metrics.contains_key("Ethernet"));

        let opt = commands::routes::evaluate_optimal_route(Some("latency".into()), None, None)
            .await
            .unwrap();
        assert_eq!(opt.recommended_adapter, "Wi-Fi");
        assert_eq!(opt.rankings[0].score, 78);

        let opt_tp =
            commands::routes::evaluate_optimal_route(Some("throughput".into()), None, None)
                .await
                .unwrap();
        assert_eq!(opt_tp.recommended_adapter, "Ethernet");
        assert_eq!(opt_tp.rankings[0].score, 100);

        let apply = commands::routes::apply_preferred_route("Wi-Fi".into(), Some(true))
            .await
            .unwrap();
        assert!(apply.success);
        assert_eq!(apply.active_preferred, "Wi-Fi");
        assert_eq!(apply.metric_assigned, 5);

        let lock = commands::firewall::set_gaming_lockdown(
            Some(true),
            None,
            Some(vec!["valorant.exe".into(), "Discord.exe".into()]),
            Some(15),
            None,
        )
        .await
        .unwrap();
        assert_eq!(lock.status, "active");
        assert_eq!(lock.blocked_app_count_estimate, 12);
        assert_eq!(lock.watchdog_lease_seconds, 900);

        let pulse = commands::firewall::pulse_heartbeat().await.unwrap();
        assert!(pulse);

        let unlock = commands::firewall::emergency_unlock().await.unwrap();
        assert!(unlock.cleared);
        assert!(unlock.success);

        crate::hal::set_network_manager_override(None);
    }

    #[tokio::test]
    async fn test_get_network_adapters_empty_hal_returns_empty_vec_never_mock() {
        let _guard = TEST_LOCK.lock().await;

        let mock_mgr = std::sync::Arc::new(crate::hal::mock::MockNetworkManager::new());
        // Clear all adapters in mock manager to simulate 0 physical interfaces discovered
        mock_mgr.adapters.lock().unwrap().clear();
        crate::hal::set_network_manager_override(Some(mock_mgr.clone()));

        // Ensure TelemetryEngine's adapter cache (if initialized) is refreshed with empty list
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

        // Explicitly assert that none of the Priority 1/2 mock adapters are returned
        let mock_ids = ["eth0", "wlan0", "usb0"];
        for adapter in &adapters {
            assert!(
                !mock_ids.contains(&adapter.id.as_str()),
                "Found unexpected mock adapter ID: {}",
                adapter.id
            );
        }

        crate::hal::set_network_manager_override(None);
    }

    #[tokio::test]
    async fn test_get_network_adapters_hal_error_propagates() {
        let _guard = TEST_LOCK.lock().await;

        let mock_mgr = std::sync::Arc::new(crate::hal::mock::MockNetworkManager::new());
        // Configure mock manager to return an error on enumerate_adapters
        mock_mgr
            .should_fail
            .store(true, std::sync::atomic::Ordering::SeqCst);
        crate::hal::set_network_manager_override(Some(mock_mgr.clone()));

        // Ensure TelemetryEngine's adapter cache does not mask HAL failure
        if let Some(engine) = crate::engine::TelemetryEngine::global() {
            let empty_mgr = std::sync::Arc::new(crate::hal::mock::MockNetworkManager::new());
            empty_mgr.adapters.lock().unwrap().clear();
            crate::hal::set_network_manager_override(Some(empty_mgr));
            let _ = engine.refresh_adapters().await;
            crate::hal::set_network_manager_override(Some(mock_mgr.clone()));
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
}
