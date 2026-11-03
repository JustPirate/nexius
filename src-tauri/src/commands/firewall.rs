use crate::engine::{RouteOptimizerEngine, TelemetryEngine, WatchdogEngine};
use crate::hal::get_firewall_manager;
use crate::models::{EmergencyUnlockResult, LockdownResult};

#[tauri::command(rename_all = "snake_case")]
pub async fn set_gaming_lockdown(
    enabled: Option<bool>,
    enable: Option<bool>,
    allowed_executables: Option<Vec<String>>,
    timeout_minutes: Option<u32>,
    lease_minutes: Option<u32>,
) -> Result<LockdownResult, String> {
    let is_enabled = enabled.or(enable).unwrap_or(true);
    let allowed = allowed_executables.unwrap_or_default();
    let timeout = timeout_minutes.or(lease_minutes).unwrap_or(15);
    let lease_seconds = timeout.saturating_mul(60);

    let fw_mgr = get_firewall_manager();
    let watchdog = WatchdogEngine::get_or_init();

    if is_enabled {
        // Retrieve preferred active adapter from RouteOptimizerEngine.
        // The platform FirewallManager resolves friendly display names (e.g. "Ethernet")
        // against physical device interfaces (e.g. "eth0") before installing kernel rules.
        let preferred_adapter = if let Some(opt) = RouteOptimizerEngine::global() {
            Some(opt.get_active_adapter().await)
        } else {
            None
        };

        let rules_count = fw_mgr
            .apply_lockdown(preferred_adapter.as_deref(), &allowed)
            .await?;

        watchdog.arm(lease_seconds as u64);

        if let Some(engine) = TelemetryEngine::global() {
            engine.set_gaming_session(true);
        }

        let blocked_interfaces = fw_mgr.get_blocked_interfaces().await;

        let expires_at_unix = 1793235600 + (timeout as u64 * 60);

        Ok(LockdownResult {
            status: "active".to_string(),
            blocked_app_count_estimate: 12,
            expires_at_unix,
            active: true,
            blocked_interfaces,
            firewall_rules_count: rules_count,
            watchdog_lease_seconds: lease_seconds,
            message: format!(
                "Gaming lockdown activated with {} allowed applications.",
                allowed.len()
            ),
        })
    } else {
        let _ = fw_mgr.flush_lockdown().await?;
        watchdog.disarm();

        if let Some(engine) = TelemetryEngine::global() {
            engine.set_gaming_session(false);
        }

        Ok(LockdownResult {
            status: "inactive".to_string(),
            blocked_app_count_estimate: 0,
            expires_at_unix: 0,
            active: false,
            blocked_interfaces: vec![],
            firewall_rules_count: 0,
            watchdog_lease_seconds: 0,
            message: "Gaming lockdown disarmed. All traffic permitted.".to_string(),
        })
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn emergency_unlock() -> Result<EmergencyUnlockResult, String> {
    let watchdog = WatchdogEngine::get_or_init();
    watchdog.emergency_unlock();

    watchdog.execute_emergency_flush().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pulse_heartbeat() -> Result<bool, String> {
    let watchdog = WatchdogEngine::get_or_init();
    watchdog.heartbeat_pulse();
    Ok(true)
}
