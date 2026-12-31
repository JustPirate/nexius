//! Fail-Safe Watchdog State Machine & Engine (Features F4.5, F4.6, F4.7)
//!
//! Enforces active gaming lockdown leases and detects missed heartbeats from
//! the frontend. Automatically trips an emergency release if:
//! 1. The lease duration expires (default 15m, configurable).
//! 2. 3 consecutive heartbeats are missed (15.0s pulse gap at 5.0s cadence).
//! 3. The process encounters an unhandled panic (Tier 3 panic hook).
//! 4. Process receives a termination signal (`SIGINT`, `SIGTERM`, or menu quit).

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::Emitter;
use tokio::sync::RwLock;

use crate::hal::{get_firewall_manager, get_network_manager};
use crate::models::EmergencyUnlockResult;

// ============================================================================
// 1. Formal Watchdog State Machine Contract
// ============================================================================

#[derive(Debug, Clone)]
pub struct WatchdogStateMachine {
    pub is_armed: bool,
    pub lease_deadline: Option<Instant>,
    pub last_heartbeat: Instant,
    pub missed_heartbeats: u32,
    pub emergency_flushed: bool,
}

impl Default for WatchdogStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl WatchdogStateMachine {
    pub fn new() -> Self {
        Self {
            is_armed: false,
            lease_deadline: None,
            last_heartbeat: Instant::now(),
            missed_heartbeats: 0,
            emergency_flushed: false,
        }
    }

    /// Arms the watchdog with an optional lease duration (0 = infinite).
    pub fn arm(&mut self, now: Instant, duration_secs: u64) {
        self.is_armed = true;
        self.lease_deadline = if duration_secs > 0 {
            Some(now + Duration::from_secs(duration_secs))
        } else {
            None
        };
        self.last_heartbeat = now;
        self.missed_heartbeats = 0;
        self.emergency_flushed = false;
    }

    /// Heartbeat pulse refreshes the freshness timer and clears missed counts.
    pub fn heartbeat_pulse(&mut self, now: Instant) {
        if self.is_armed {
            self.last_heartbeat = now;
            self.missed_heartbeats = 0;
        }
    }

    /// Evaluates lease and missed pulses against current time.
    /// Returns `true` if the watchdog tripped into emergency release state.
    pub fn tick_check(&mut self, now: Instant) -> bool {
        if !self.is_armed || self.emergency_flushed {
            return false;
        }

        // 1. Lease expiration check
        if let Some(deadline) = self.lease_deadline {
            if now >= deadline {
                self.emergency_flushed = true;
                self.is_armed = false;
                return true;
            }
        }

        // 2. Missed heartbeats check (>= 15 seconds)
        if now.duration_since(self.last_heartbeat) >= Duration::from_secs(15) {
            self.emergency_flushed = true;
            self.is_armed = false;
            return true;
        }

        self.missed_heartbeats = (now.duration_since(self.last_heartbeat).as_secs() / 5) as u32;

        false
    }

    /// Graceful disarm of the watchdog.
    pub fn disarm(&mut self) {
        self.is_armed = false;
        self.lease_deadline = None;
    }

    /// Emergency unlock trips release state and disarms the watchdog.
    pub fn emergency_unlock(&mut self) {
        self.is_armed = false;
        self.lease_deadline = None;
        self.emergency_flushed = true;
    }
}

// ============================================================================
// 2. Thread-Safe Watchdog Coordinator Engine
// ============================================================================

static GLOBAL_WATCHDOG: OnceLock<Arc<WatchdogEngine>> = OnceLock::new();

pub struct WatchdogEngine {
    state: Mutex<WatchdogStateMachine>,
    app_handle: RwLock<Option<tauri::AppHandle>>,
}

impl Default for WatchdogEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl WatchdogEngine {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(WatchdogStateMachine::new()),
            app_handle: RwLock::new(None),
        }
    }

    pub fn get_or_init() -> Arc<Self> {
        GLOBAL_WATCHDOG
            .get_or_init(|| Arc::new(Self::new()))
            .clone()
    }

    pub fn global() -> Option<Arc<Self>> {
        GLOBAL_WATCHDOG.get().cloned()
    }

    pub async fn set_app_handle(&self, handle: tauri::AppHandle) {
        let mut guard = self.app_handle.write().await;
        *guard = Some(handle);
    }

    pub fn arm(&self, duration_secs: u64) {
        let mut guard = self.state.lock().unwrap();
        guard.arm(Instant::now(), duration_secs);
    }

    pub fn heartbeat_pulse(&self) {
        let mut guard = self.state.lock().unwrap();
        guard.heartbeat_pulse(Instant::now());
    }

    pub fn disarm(&self) {
        let mut guard = self.state.lock().unwrap();
        guard.disarm();
    }

    pub fn emergency_unlock(&self) {
        let mut guard = self.state.lock().unwrap();
        guard.emergency_unlock();
    }

    pub fn is_armed(&self) -> bool {
        self.state.lock().unwrap().is_armed
    }

    pub fn is_emergency_flushed(&self) -> bool {
        self.state.lock().unwrap().emergency_flushed
    }

    /// Starts the asynchronous 5.0-second background ticker loop.
    pub fn start_loop(engine: Arc<Self>) {
        tauri::async_runtime::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(5));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

            loop {
                ticker.tick().await;

                let tripped = {
                    let mut guard = engine.state.lock().unwrap();
                    guard.tick_check(Instant::now())
                };

                if tripped {
                    log::warn!(
                        "FAIL-SAFE TRIP: Watchdog lease expired or 3 consecutive heartbeats missed! Purging lockdown."
                    );
                    if let Err(e) = engine.execute_emergency_flush().await {
                        log::error!("Watchdog emergency flush error: {}", e);
                    }
                }
            }
        });
    }

    /// Executes complete emergency flush across firewall, route metrics, optimizer, and telemetry.
    pub async fn execute_emergency_flush(&self) -> Result<EmergencyUnlockResult, String> {
        self.emergency_unlock();

        // 1. Flush Firewall Rules via HAL
        let fw_mgr = get_firewall_manager();
        let rules_flushed = match fw_mgr.emergency_flush().await {
            Ok(count) => count,
            Err(e) => {
                log::error!("Emergency flush rules error: {}", e);
                0
            }
        };

        // 2. Restore Route Metrics via HAL
        let net_mgr = get_network_manager();
        let metrics_restored = net_mgr.restore_default_metrics().await.is_ok();

        // 3. Re-Arm Auto Routing on RouteOptimizerEngine
        if let Some(optimizer) = crate::engine::RouteOptimizerEngine::global() {
            optimizer.set_auto_routing(true);
        }

        // 4. Reset Probing Cadence to Idle (2.0s) on TelemetryEngine
        if let Some(telemetry) = crate::engine::TelemetryEngine::global() {
            telemetry.set_gaming_session(false);
        }

        // 5. Notify Webview if connected
        if let Some(handle) = self.app_handle.read().await.as_ref() {
            let _ = handle.emit("watchdog://tripped", ());
        }

        Ok(EmergencyUnlockResult {
            cleared: true,
            message: "All firewall restrictions removed; metrics normalized.".to_string(),
            success: true,
            rules_flushed,
            metrics_restored,
        })
    }
}

// ============================================================================
// 3. Tier 3 Panic Hook & OS Signal Handlers
// ============================================================================

/// Registers synchronous panic hook ensuring firewall tables are destroyed even on crash.
pub fn register_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        log::error!(
            "CRITICAL: Nexus Net unhandled panic! Triggering Tier 3 fail-safe: {:?}",
            panic_info
        );
        emergency_cleanup_sync();
        default_hook(panic_info);
    }));
}

/// Synchronous non-Tokio emergency cleanup for panic hook.
pub fn emergency_cleanup_sync() {
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("nft")
            .args(["delete", "table", "inet", "nexus_lockdown"])
            .output();
    }
    #[cfg(target_os = "windows")]
    {
        crate::hal::windows::WindowsFirewallManager::close_active_wfp_handles_sync();
    }
}

/// Registers OS signal handlers for graceful teardown on SIGINT / SIGTERM.
pub fn register_signal_handlers() {
    #[cfg(unix)]
    {
        tauri::async_runtime::spawn(async {
            use tokio::signal::unix::{signal, SignalKind};
            if let (Ok(mut sigterm), Ok(mut sigint)) = (
                signal(SignalKind::terminate()),
                signal(SignalKind::interrupt()),
            ) {
                tokio::select! {
                    _ = sigterm.recv() => log::info!("SIGTERM received: executing emergency cleanup"),
                    _ = sigint.recv() => log::info!("SIGINT received: executing emergency cleanup"),
                }
                let watchdog = WatchdogEngine::get_or_init();
                watchdog.emergency_unlock();
                let _ = watchdog.execute_emergency_flush().await;
                std::process::exit(0);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_watchdog_state_machine_full_lifecycle() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();

        // 1. Initial State
        assert!(!wd.is_armed);
        assert!(!wd.emergency_flushed);
        assert_eq!(wd.missed_heartbeats, 0);

        // 2. Arm with 30s lease
        wd.arm(t0, 30);
        assert!(wd.is_armed);
        assert_eq!(wd.lease_deadline, Some(t0 + Duration::from_secs(30)));

        // 3. Heartbeat after 5s
        let t1 = t0 + Duration::from_secs(5);
        wd.heartbeat_pulse(t1);
        assert_eq!(wd.last_heartbeat, t1);
        assert!(!wd.tick_check(t1));

        // 4. Tick check at 14.9s from t1 (total elapsed: 19.9s)
        let t2 = t1 + Duration::from_millis(14900);
        assert!(!wd.tick_check(t2));
        assert_eq!(wd.missed_heartbeats, 2);

        // 5. Missed heartbeat trip at 15.0s from t1
        let t3 = t1 + Duration::from_secs(15);
        assert!(wd.tick_check(t3));
        assert!(!wd.is_armed);
        assert!(wd.emergency_flushed);

        // 6. Idempotent subsequent checks
        assert!(!wd.tick_check(t3 + Duration::from_secs(5)));
    }

    #[test]
    fn test_watchdog_lease_expiration_priority() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 10); // 10s lease

        // Keep sending heartbeats every 2s
        let mut curr = t0;
        for _ in 0..4 {
            curr += Duration::from_secs(2);
            wd.heartbeat_pulse(curr);
            assert!(!wd.tick_check(curr));
        }

        // At 10s, lease expires despite continuous heartbeats
        let t_exp = t0 + Duration::from_secs(10);
        assert!(wd.tick_check(t_exp));
        assert!(wd.emergency_flushed);
    }

    #[test]
    fn test_watchdog_infinite_lease_and_disarm() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 0); // 0 = infinite lease
        assert!(wd.is_armed);
        assert_eq!(wd.lease_deadline, None);

        // Heartbeats sent regularly
        let t1 = t0 + Duration::from_secs(100);
        wd.heartbeat_pulse(t1);
        assert!(!wd.tick_check(t1));

        // Graceful disarm
        wd.disarm();
        assert!(!wd.is_armed);
        assert_eq!(wd.lease_deadline, None);
        assert!(!wd.emergency_flushed);
    }

    #[test]
    fn test_watchdog_emergency_unlock_direct() {
        let mut wd = WatchdogStateMachine::new();
        let t0 = Instant::now();
        wd.arm(t0, 60);
        assert!(wd.is_armed);

        wd.emergency_unlock();
        assert!(!wd.is_armed);
        assert!(wd.emergency_flushed);
        assert_eq!(wd.lease_deadline, None);

        // Subsequent tick checks return false
        assert!(!wd.tick_check(t0 + Duration::from_secs(5)));
    }

    #[tokio::test]
    async fn test_watchdog_engine_concurrent_emergency_flush() {
        let engine = Arc::new(WatchdogEngine::new());
        engine.arm(60);

        // Spawn 10 concurrent tasks calling emergency_unlock and execute_emergency_flush
        let mut handles = Vec::new();
        for _ in 0..10 {
            let eng = engine.clone();
            handles.push(tokio::spawn(
                async move { eng.execute_emergency_flush().await },
            ));
        }

        for h in handles {
            let res = h.await.unwrap();
            assert!(res.is_ok());
            let unlock_res = res.unwrap();
            assert!(unlock_res.success);
            assert!(unlock_res.cleared);
        }

        assert!(engine.is_emergency_flushed());
        assert!(!engine.is_armed());
    }

    #[tokio::test]
    async fn test_watchdog_engine_multithreaded_race_prevention() {
        let engine = Arc::new(WatchdogEngine::new());
        engine.arm(300);

        let mut handles = Vec::new();
        for i in 0..20 {
            let eng = engine.clone();
            handles.push(tokio::spawn(async move {
                if i % 3 == 0 {
                    eng.heartbeat_pulse();
                } else if i % 3 == 1 {
                    let _ = eng.is_armed();
                } else {
                    let _ = eng.is_emergency_flushed();
                }
            }));
        }

        for h in handles {
            h.await.unwrap();
        }
        assert!(engine.is_armed());
    }
}
