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

            // 1. Build Tray Menu Items
            let show_i = MenuItem::with_id(app, "show", "Show Nexus Net", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Nexus Net", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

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
            commands::telemetry::get_live_metrics,
            commands::routes::evaluate_optimal_route,
            commands::routes::apply_preferred_route,
            commands::firewall::set_gaming_lockdown,
            commands::firewall::emergency_unlock,
            commands::firewall::pulse_heartbeat,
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

    #[tokio::test]
    async fn test_command_handlers_execution() {
        let adapters = commands::adapters::get_network_adapters().await.unwrap();
        assert!(adapters.len() >= 2);
        assert_eq!(adapters[0].name, "Ethernet");

        let metrics = commands::telemetry::get_live_metrics().await.unwrap();
        assert!(metrics.contains_key("Wi-Fi"));
        assert!(metrics.contains_key("Ethernet"));

        let opt = commands::routes::evaluate_optimal_route(Some("latency".into()), None, None)
            .await
            .unwrap();
        assert_eq!(opt.recommended_adapter, "Wi-Fi");
        assert_eq!(opt.rankings[0].score, 96);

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
    }
}
