use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;

use crate::engine::process_watcher::{count_non_allowlisted_processes, resolve_allowlist_entries};
use crate::engine::{RouteOptimizerEngine, TelemetryEngine, WatchdogEngine};
use crate::hal::{get_firewall_manager, get_process_watcher};
use crate::models::{EmergencyUnlockResult, LockdownResult};

#[derive(Debug, Clone, Default)]
struct LockdownMetadata {
    expires_at_unix: u64,
    blocked_app_count_estimate: u32,
    firewall_rules_count: u32,
    watchdog_lease_seconds: u32,
    allowed_executables: Vec<String>,
}

static LOCKDOWN_META: OnceLock<RwLock<LockdownMetadata>> = OnceLock::new();

fn meta_store() -> &'static RwLock<LockdownMetadata> {
    LOCKDOWN_META.get_or_init(|| RwLock::new(LockdownMetadata::default()))
}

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
        let running = get_process_watcher()
            .list_running_processes()
            .await
            .unwrap_or_default();
        let resolved_allowed = resolve_allowlist_entries(&allowed, &running);
        let blocked_app_count_estimate =
            count_non_allowlisted_processes(&running, &resolved_allowed);

        // Retrieve preferred active adapter from RouteOptimizerEngine.
        // The platform FirewallManager resolves friendly display names (e.g. "Ethernet")
        // against physical device interfaces (e.g. "eth0") before installing kernel rules.
        let preferred_adapter = if let Some(opt) = RouteOptimizerEngine::global() {
            let active = opt.get_active_adapter().await;
            if active.is_empty() {
                None
            } else {
                Some(active)
            }
        } else {
            None
        };

        let rules_count = fw_mgr
            .apply_lockdown(preferred_adapter.as_deref(), &resolved_allowed)
            .await?;

        watchdog.arm(lease_seconds as u64);

        if let Some(engine) = TelemetryEngine::global() {
            engine.set_gaming_session(true);
        }

        let blocked_interfaces = fw_mgr.get_blocked_interfaces().await;

        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let expires_at_unix = if timeout == 0 {
            0
        } else {
            now_unix.saturating_add(lease_seconds as u64)
        };

        {
            let mut meta = meta_store().write().await;
            meta.expires_at_unix = expires_at_unix;
            meta.blocked_app_count_estimate = blocked_app_count_estimate;
            meta.firewall_rules_count = rules_count;
            meta.watchdog_lease_seconds = lease_seconds;
            meta.allowed_executables = resolved_allowed.clone();
        }

        Ok(LockdownResult {
            status: "active".to_string(),
            blocked_app_count_estimate,
            expires_at_unix,
            active: true,
            blocked_interfaces,
            firewall_rules_count: rules_count,
            watchdog_lease_seconds: lease_seconds,
            message: format!(
                "Gaming lockdown activated with {} allowed executable entries.",
                resolved_allowed.len()
            ),
        })
    } else {
        let _ = fw_mgr.flush_lockdown().await?;
        watchdog.disarm();

        if let Some(engine) = TelemetryEngine::global() {
            engine.set_gaming_session(false);
        }

        {
            let mut meta = meta_store().write().await;
            *meta = LockdownMetadata::default();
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
pub async fn get_lockdown_status() -> Result<LockdownResult, String> {
    let fw_mgr = get_firewall_manager();
    let active = fw_mgr.is_lockdown_active().await;
    if !active {
        let mut meta = meta_store().write().await;
        *meta = LockdownMetadata::default();
        return Ok(LockdownResult {
            status: "inactive".to_string(),
            blocked_app_count_estimate: 0,
            expires_at_unix: 0,
            active: false,
            blocked_interfaces: vec![],
            firewall_rules_count: 0,
            watchdog_lease_seconds: 0,
            message: "Gaming lockdown is inactive.".to_string(),
        });
    }

    let blocked_interfaces = fw_mgr.get_blocked_interfaces().await;
    let meta = meta_store().read().await.clone();
    let blocked_app_count_estimate = match get_process_watcher().list_running_processes().await {
        Ok(running) => count_non_allowlisted_processes(&running, &meta.allowed_executables),
        Err(_) => meta.blocked_app_count_estimate,
    };

    Ok(LockdownResult {
        status: "active".to_string(),
        blocked_app_count_estimate,
        expires_at_unix: meta.expires_at_unix,
        active: true,
        blocked_interfaces,
        firewall_rules_count: meta.firewall_rules_count,
        watchdog_lease_seconds: meta.watchdog_lease_seconds,
        message: "Gaming lockdown is active.".to_string(),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn emergency_unlock() -> Result<EmergencyUnlockResult, String> {
    let watchdog = WatchdogEngine::get_or_init();
    watchdog.emergency_unlock();

    let res = watchdog.execute_emergency_flush().await?;
    {
        let mut meta = meta_store().write().await;
        *meta = LockdownMetadata::default();
    }
    Ok(res)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pulse_heartbeat() -> Result<bool, String> {
    let watchdog = WatchdogEngine::get_or_init();
    watchdog.heartbeat_pulse();
    Ok(true)
}
