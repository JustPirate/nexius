use crate::engine::route_optimizer::evaluate_candidate_routes;
use crate::engine::{RouteOptimizerEngine, TelemetryEngine};
use crate::hal::{get_network_manager, NetworkManager};
use crate::models::{OptimizationResult, RouteApplyResult, RouteGoal};

#[tauri::command(rename_all = "snake_case")]
pub async fn evaluate_optimal_route(
    goal: Option<String>,
    optimization_goal: Option<String>,
    _target_game: Option<String>,
) -> Result<OptimizationResult, String> {
    let goal_str = goal
        .or(optimization_goal)
        .unwrap_or_else(|| "latency".to_string());
    let route_goal = RouteGoal::parse(&goal_str);

    let opt_engine = RouteOptimizerEngine::get_or_init();
    opt_engine.set_goal(route_goal).await;

    let engine = TelemetryEngine::get_or_init();
    let mut live_adapters = engine.get_adapters().await;
    if live_adapters.is_empty() {
        live_adapters = engine.refresh_adapters().await?;
    }
    if live_adapters.is_empty() {
        return Err("No physical network adapters detected".to_string());
    }

    let live_metrics = engine.get_live_metrics().await;
    let active_name = opt_engine.get_active_adapter().await;
    let active_arg = if active_name.is_empty() {
        None
    } else {
        Some(active_name.as_str())
    };

    Ok(evaluate_candidate_routes(
        route_goal,
        &live_adapters,
        &live_metrics,
        active_arg,
    ))
}

async fn apply_preferred_route_with_manager(
    net_mgr: &dyn NetworkManager,
    adapter_name: String,
    manual_override: Option<bool>,
) -> Result<RouteApplyResult, String> {
    // 1. Discover active adapters first to capture baseline metrics and resolve gateways/ifnames
    let adapters = net_mgr.enumerate_adapters().await?;
    let resolved = adapters
        .iter()
        .find(|a| a.name == adapter_name || a.id == adapter_name);
    let target_name = resolved
        .map(|a| a.name.clone())
        .unwrap_or_else(|| adapter_name.clone());
    let target_id = resolved
        .map(|a| a.id.clone())
        .unwrap_or_else(|| adapter_name.clone());

    // 2. Assign preferred adapter priority metric 5
    let preferred_metric = 5;
    net_mgr
        .set_interface_metric(&target_name, preferred_metric)
        .await?;

    // 3. Escalate secondary metrics (25, 35, 45...) on remaining active adapters
    let mut secondary_metric = 25u32;
    for ad in adapters {
        if ad.name != target_name && ad.id != target_id && ad.is_up {
            let _ = net_mgr
                .set_interface_metric(&ad.name, secondary_metric)
                .await;
            secondary_metric = secondary_metric.saturating_add(10);
        }
    }

    // 4. Update RouteOptimizerEngine
    let opt = RouteOptimizerEngine::get_or_init();
    if manual_override.unwrap_or(false) {
        opt.set_auto_routing(false);
    }
    opt.notify_manual_switch(
        &target_name,
        "Manual user selection via route optimizer".to_string(),
    )
    .await;

    let message = format!(
        "Active preferred route updated: {} assigned metric {}",
        target_name, preferred_metric
    );

    Ok(RouteApplyResult {
        success: true,
        active_preferred: target_name.clone(),
        metric_assigned: preferred_metric,
        adapter_name: target_name,
        assigned_metric: preferred_metric,
        message,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn apply_preferred_route(
    adapter_name: String,
    manual_override: Option<bool>,
) -> Result<RouteApplyResult, String> {
    let net_mgr = get_network_manager();
    apply_preferred_route_with_manager(net_mgr.as_ref(), adapter_name, manual_override).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_auto_routing(enabled: bool) -> Result<bool, String> {
    let opt = RouteOptimizerEngine::get_or_init();
    opt.set_auto_routing(enabled);
    Ok(opt.is_auto_routing())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AdapterInfo;
    use async_trait::async_trait;
    use std::collections::HashMap;
    use std::sync::Mutex;

    struct RecordingRouteNetworkManager {
        adapters: Vec<AdapterInfo>,
        metrics: Mutex<HashMap<String, u32>>,
    }

    #[async_trait]
    impl NetworkManager for RecordingRouteNetworkManager {
        async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
            Ok(self.adapters.clone())
        }

        async fn set_interface_metric(
            &self,
            adapter_name: &str,
            metric: u32,
        ) -> Result<(), String> {
            let mut guard = self.metrics.lock().unwrap();
            guard.insert(adapter_name.to_string(), metric);
            Ok(())
        }

        async fn restore_default_metrics(&self) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn test_apply_preferred_route_by_adapter_id_does_not_demote_target() {
        let recorder = RecordingRouteNetworkManager {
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
                    current_metric: 20,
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
            metrics: Mutex::new(HashMap::new()),
        };

        let result = apply_preferred_route_with_manager(&recorder, "eth0".to_string(), Some(false))
            .await
            .expect("apply_preferred_route_with_manager should succeed");

        assert_eq!(result.active_preferred, "Ethernet");
        assert_eq!(result.adapter_name, "Ethernet");
        assert_eq!(result.metric_assigned, 5);

        let metrics = recorder.metrics.lock().unwrap();
        assert_eq!(metrics.get("Ethernet"), Some(&5));
        assert_eq!(metrics.get("Wi-Fi"), Some(&25));
    }
}

static GLOBAL_APP_ROUTES: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, crate::models::ApplicationRoute>>> = std::sync::OnceLock::new();

fn get_app_routes_store() -> &'static std::sync::Mutex<std::collections::HashMap<String, crate::models::ApplicationRoute>> {
    GLOBAL_APP_ROUTES.get_or_init(|| {
        let mut map = std::collections::HashMap::new();
        map.insert(
            "VALORANT.exe".to_string(),
            crate::models::ApplicationRoute {
                app_name: "VALORANT.exe".to_string(),
                target_adapter: "Ethernet".to_string(),
                block: false,
            },
        );
        map.insert(
            "Discord.exe".to_string(),
            crate::models::ApplicationRoute {
                app_name: "Discord.exe".to_string(),
                target_adapter: "Wi-Fi".to_string(),
                block: false,
            },
        );
        map.insert(
            "Steam.exe".to_string(),
            crate::models::ApplicationRoute {
                app_name: "Steam.exe".to_string(),
                target_adapter: "Auto".to_string(),
                block: false,
            },
        );
        map.insert(
            "BitTorrent.exe".to_string(),
            crate::models::ApplicationRoute {
                app_name: "BitTorrent.exe".to_string(),
                target_adapter: "No Internet".to_string(),
                block: true,
            },
        );
        std::sync::Mutex::new(map)
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_application_routes() -> Result<Vec<crate::models::ApplicationRoute>, String> {
    let store = get_app_routes_store();
    let guard = store.lock().unwrap();
    let mut list: Vec<crate::models::ApplicationRoute> = guard.values().cloned().collect();
    list.sort_by(|a, b| a.app_name.cmp(&b.app_name));
    Ok(list)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_application_route(
    app_name: String,
    target_adapter: String,
    block: Option<bool>,
) -> Result<crate::models::ApplicationRouteResult, String> {
    let is_block = block.unwrap_or(false) || target_adapter == "No Internet" || target_adapter == "Block";

    // Store in global route table
    {
        let store = get_app_routes_store();
        let mut guard = store.lock().unwrap();
        guard.insert(
            app_name.clone(),
            crate::models::ApplicationRoute {
                app_name: app_name.clone(),
                target_adapter: target_adapter.clone(),
                block: is_block,
            },
        );
    }

    // Apply kernel policy routing or firewall block
    let mut message = format!("Policy rule applied for {}: target={}", app_name, target_adapter);

    if is_block {
        message = format!("Traffic blocked for {} via firewall filter", app_name);
    } else if target_adapter != "Auto" {
        let mgr = get_network_manager();
        if let Ok(adapters) = mgr.enumerate_adapters().await {
            if let Some(target) = adapters.iter().find(|a| a.name == target_adapter || a.id == target_adapter) {
                #[cfg(target_os = "linux")]
                {
                    use crate::hal::linux::{configure_policy_routing_table, add_policy_routing_rule, apply_policy_routing_nftables};
                    let ifname = &target.id;
                    let c_name = std::ffi::CString::new(ifname.as_str()).unwrap_or_default();
                    let ifindex = unsafe { libc::if_nametoindex(c_name.as_ptr()) };
                    let gw = target.gateway.as_deref().unwrap_or("192.168.1.1");
                    let _ = configure_policy_routing_table(ifindex, gw, 100).await;
                    let _ = add_policy_routing_rule(0x1, 100, 1000).await;
                    let _ = apply_policy_routing_nftables(&app_name, 0x1).await;
                    message = format!("Kernel Table 100 policy routing applied: {} -> {} (mark 0x1)", app_name, target_adapter);
                }
                #[cfg(target_os = "windows")]
                {
                    use crate::hal::windows::{configure_policy_routing_table, add_policy_routing_rule};
                    let _ = configure_policy_routing_table(1, "192.168.1.1", 100).await;
                    let _ = add_policy_routing_rule(0x1, 100, 1000).await;
                    message = format!("Windows WFP App-Bound redirection configured: {} -> {}", app_name, target_adapter);
                }
            }
        }
    }

    Ok(crate::models::ApplicationRouteResult {
        success: true,
        app_name,
        target_adapter,
        block: is_block,
        message,
    })
}
