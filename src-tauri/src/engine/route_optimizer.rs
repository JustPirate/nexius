//! Production Route Optimizer Engine & Anti-Flapping Auto-Routing Daemon
//!
//! Implements multi-objective route scoring (Lowest Latency, Balanced Gaming,
//! Maximum Throughput, Most Stable), anti-flapping hysteresis state machine
//! (15% delta threshold, 5.0s hold duration, 15.0s cooldown), fast link-failure
//! failover, and `route://auto-switched` Tauri event push streaming.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::Emitter;
use tokio::sync::RwLock;

use crate::hal::get_network_manager;
use crate::models::{
    AdapterInfo, OptimizationResult, RouteAutoSwitchedEvent, RouteGoal, RouteRanking, RouteScore,
    TelemetryMetric,
};

static GLOBAL_OPTIMIZER: OnceLock<Arc<RouteOptimizerEngine>> = OnceLock::new();

// ============================================================================
// 1. Scoring Mathematics & Goal Traits
// ============================================================================

/// Trait abstracting conversion to a `RouteGoal` enum.
pub trait IntoRouteGoal {
    fn into_route_goal(self) -> RouteGoal;
}

impl IntoRouteGoal for RouteGoal {
    fn into_route_goal(self) -> RouteGoal {
        self
    }
}

impl IntoRouteGoal for &str {
    fn into_route_goal(self) -> RouteGoal {
        RouteGoal::parse(self)
    }
}

impl IntoRouteGoal for &String {
    fn into_route_goal(self) -> RouteGoal {
        RouteGoal::parse(self.as_str())
    }
}

impl IntoRouteGoal for String {
    fn into_route_goal(self) -> RouteGoal {
        RouteGoal::parse(&self)
    }
}

/// Normalized Latency Score: S_lat = clamp(0, 100, 100 - 2*RTT - 3*Jitter - 30*Loss)
///
/// Input sanitization enforces non-negative latency, jitter, and loss.
/// Unmeasured or corrupted inputs (NaN / +Infinity) are sanitized to maximum penalty values
/// (999.0 ms / 100.0%), ensuring dead interfaces evaluate to score 0.0.
pub fn score_latency(rtt: f64, jitter: f64, loss: f64) -> f64 {
    let rtt_clean = if rtt.is_nan() || rtt == f64::INFINITY {
        999.0
    } else {
        rtt.max(0.0)
    };
    let jitter_clean = if jitter.is_nan() || jitter == f64::INFINITY {
        999.0
    } else {
        jitter.max(0.0)
    };
    let loss_clean = if loss.is_nan() || loss == f64::INFINITY {
        100.0
    } else {
        loss.max(0.0)
    };
    let raw = 100.0 - (2.0 * rtt_clean) - (3.0 * jitter_clean) - (30.0 * loss_clean);
    raw.clamp(0.0, 100.0)
}

/// Normalized Stability Score: S_stab = clamp(0, 100, 100 - 10*Jitter - 40*Loss)
///
/// RTT is omitted to reward jitter/loss consistency even across high-ping satellite/transatlantic routes.
/// Input sanitization enforces non-negative jitter and loss, sanitizing NaN / +Infinity to 999.0 / 100.0%.
pub fn score_stability(jitter: f64, loss: f64) -> f64 {
    let jitter_clean = if jitter.is_nan() || jitter == f64::INFINITY {
        999.0
    } else {
        jitter.max(0.0)
    };
    let loss_clean = if loss.is_nan() || loss == f64::INFINITY {
        100.0
    } else {
        loss.max(0.0)
    };
    let raw = 100.0 - (10.0 * jitter_clean) - (40.0 * loss_clean);
    raw.clamp(0.0, 100.0)
}

/// Normalized Throughput Score: S_tp = clamp(0, 100, Capacity / 10)
///
/// 1 Gbps (1000 Mbps) saturates the score at 100. Multi-gigabit connections clamp to 100.0.
pub fn score_throughput(capacity_mbps: u64) -> f64 {
    let raw = capacity_mbps as f64 / 10.0;
    raw.clamp(0.0, 100.0)
}

/// Computes composite multi-objective score and component score bundle.
///
/// Balanced mode uses weights: 0.55 * Latency + 0.30 * Stability + 0.15 * Throughput.
pub fn score_composite(
    goal: impl IntoRouteGoal,
    rtt: f64,
    jitter: f64,
    loss: f64,
    capacity_mbps: u64,
) -> (u32, RouteScore) {
    let s_lat = score_latency(rtt, jitter, loss);
    let s_stab = score_stability(jitter, loss);
    let s_tp = score_throughput(capacity_mbps);

    let route_goal = goal.into_route_goal();
    let composite_f64 = match route_goal {
        RouteGoal::Latency | RouteGoal::LowestLatency => s_lat,
        RouteGoal::Balanced => (0.55 * s_lat) + (0.30 * s_stab) + (0.15 * s_tp),
        RouteGoal::Throughput => s_tp,
        RouteGoal::Stability => s_stab,
    };

    let composite = composite_f64.round().clamp(0.0, 100.0) as u32;
    let score = RouteScore {
        composite,
        latency_score: s_lat.round() as u32,
        stability_score: s_stab.round() as u32,
        throughput_score: s_tp.round() as u32,
    };

    (composite, score)
}

/// Generates human-readable explanation for winning candidate matching UI and test contracts.
pub fn generate_explanation(
    winner_name: &str,
    goal: impl IntoRouteGoal,
    rtt: f64,
    jitter: f64,
    loss: f64,
    throughput_mbps: u64,
) -> String {
    let route_goal = goal.into_route_goal();
    match route_goal {
        RouteGoal::Throughput => {
            let speed_str = if throughput_mbps >= 1000 {
                "1 Gbps".to_string()
            } else {
                format!("{} Mbps", throughput_mbps)
            };
            format!(
                "{} has the highest measured throughput at {}. This favors downloads and high-throughput tasks over minimum ping.",
                winner_name, speed_str
            )
        }
        RouteGoal::Stability => {
            format!(
                "{} has the best measured stability score from jitter and packet-loss measurements.",
                winner_name
            )
        }
        RouteGoal::Balanced => {
            format!(
                "{} scores highest when latency, stability and throughput are combined with the current balanced weights.",
                winner_name
            )
        }
        RouteGoal::Latency | RouteGoal::LowestLatency => {
            format!(
                "{} has the strongest latency-first score: {:.1} ms RTT, {:.1} ms jitter and {:.1}% measured loss.",
                winner_name, rtt, jitter, loss
            )
        }
    }
}

/// Generates per-candidate diagnostic rationale.
pub fn generate_candidate_rationale(
    name: &str,
    goal: impl IntoRouteGoal,
    score: u32,
    rtt: f64,
    jitter: f64,
    loss: f64,
    speed: u64,
) -> String {
    let route_goal = goal.into_route_goal();
    match route_goal {
        RouteGoal::Throughput => format!("{} has {} Mbps measured throughput.", name, speed),
        RouteGoal::Stability => format!(
            "{} stability score is {} based on {:.1} ms jitter and {:.1}% loss.",
            name, score, jitter, loss
        ),
        RouteGoal::Balanced => format!(
            "{} balanced score is {} combining latency, stability, and link capacity.",
            name, score
        ),
        RouteGoal::Latency | RouteGoal::LowestLatency => format!(
            "{} latency score is {} with {:.1} ms RTT and {:.1} ms jitter.",
            name, score, rtt, jitter
        ),
    }
}

// ============================================================================
// 2. Anti-Flapping Auto-Routing Daemon State Machine & Session Preservation
// ============================================================================

/// Normalized score sample for candidate adapters.
pub type ScoreSample = u32;

/// Represents a route switch held in deferred state during an active gaming session.
#[derive(Debug, Clone, PartialEq)]
pub struct DeferredSwitch {
    pub candidate_adapter: String,
    pub score_delta: f64,
    pub hold_duration_reached: Instant,
    pub reason: String,
}

pub struct AutoRoutingDaemon {
    pub active_adapter: String,
    pub previous_adapter: Option<String>,
    pub hold_time_required: Duration,
    pub cooldown_required: Duration,
    pub min_score_delta: f64,
    pub candidate_advantage_start: Option<(String, Instant)>,
    pub last_switch_time: Option<Instant>,
    pub consecutive_probe_losses: HashMap<String, u32>,
    pub link_carrier_up: HashMap<String, bool>,
    pub session_active: bool,
    pub pending_deferred_switch: Option<DeferredSwitch>,
}

impl AutoRoutingDaemon {
    pub fn new(active_adapter: String) -> Self {
        Self {
            active_adapter,
            previous_adapter: None,
            hold_time_required: Duration::from_millis(5000),
            cooldown_required: Duration::from_millis(15000),
            min_score_delta: 15.0,
            candidate_advantage_start: None,
            last_switch_time: None,
            consecutive_probe_losses: HashMap::new(),
            link_carrier_up: HashMap::new(),
            session_active: false,
            pending_deferred_switch: None,
        }
    }

    pub fn set_gaming_session(&mut self, active: bool) {
        self.session_active = active;
    }

    pub fn is_gaming_session(&self) -> bool {
        self.session_active
    }

    pub fn set_link_carrier(&mut self, adapter: &str, is_up: bool) {
        self.link_carrier_up.insert(adapter.to_string(), is_up);
    }

    pub fn record_probe_result(&mut self, adapter: &str, success: bool) {
        let entry = self
            .consecutive_probe_losses
            .entry(adapter.to_string())
            .or_insert(0);
        if success {
            *entry = 0;
        } else {
            *entry += 1;
        }
    }

    /// Evaluates candidate scores against state machine rules.
    /// Returns Some((old_adapter, new_adapter, reason)) if a route switch must be executed.
    pub fn evaluate_switch(
        &mut self,
        now: Instant,
        scores: &HashMap<String, u32>,
    ) -> Option<(String, String, String)> {
        // 1. FAST FAILOVER CHECK ON ACTIVE ADAPTER (Highest Priority)
        // Instant failover overrides gaming session lock because the active interface is dead.
        let active_down = self
            .link_carrier_up
            .get(&self.active_adapter)
            .map(|up| !*up)
            .unwrap_or(false);
        let active_consec_losses = self
            .consecutive_probe_losses
            .get(&self.active_adapter)
            .copied()
            .unwrap_or(0);
        let active_failed = active_down || active_consec_losses >= 3;

        if active_failed {
            // Find highest scoring healthy candidate immediately
            let mut candidates: Vec<_> = scores
                .iter()
                .filter(|(name, _)| *name != &self.active_adapter)
                .filter(|(name, _)| {
                    let down = self
                        .link_carrier_up
                        .get(*name)
                        .map(|up| !*up)
                        .unwrap_or(false);
                    let losses = self
                        .consecutive_probe_losses
                        .get(*name)
                        .copied()
                        .unwrap_or(0);
                    !down && losses < 3
                })
                .collect();
            candidates.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));

            if let Some((best, _)) = candidates.first() {
                let old = self.active_adapter.clone();
                let new_adapter = (*best).clone();
                self.previous_adapter = Some(old.clone());
                self.active_adapter = new_adapter.clone();
                self.last_switch_time = Some(now);
                self.candidate_advantage_start = None;
                self.pending_deferred_switch = None;
                let reason = if active_down {
                    format!("Carrier loss detected on active interface {}", old)
                } else {
                    format!(
                        "3 consecutive lost probes detected on active interface {}",
                        old
                    )
                };
                return Some((old, new_adapter, reason));
            } else {
                // All candidates down: cannot switch; suppress panic
                return None;
            }
        }

        // 2. CHECK COOLDOWN WINDOW (15.0s)
        if let Some(last_switch) = self.last_switch_time {
            if now.saturating_duration_since(last_switch) < self.cooldown_required {
                return None; // Cooldown active, suppress flapping
            }
        }

        let active_score = *scores.get(&self.active_adapter).unwrap_or(&0) as f64;

        // 3. FIND CANDIDATE WITH GREATEST ADVANTAGE OVER ACTIVE
        let mut best_candidate: Option<(&String, f64)> = None;
        for (cand, &score) in scores.iter() {
            if cand == &self.active_adapter {
                continue;
            }
            // Candidate must also be healthy
            let down = self
                .link_carrier_up
                .get(cand)
                .map(|up| !*up)
                .unwrap_or(false);
            let losses = self
                .consecutive_probe_losses
                .get(cand)
                .copied()
                .unwrap_or(0);
            if down || losses >= 3 {
                continue;
            }

            let delta = score as f64 - active_score;
            if delta >= self.min_score_delta {
                if let Some((current_cand, current_max)) = best_candidate {
                    if delta > current_max
                        || ((delta - current_max).abs() < f64::EPSILON && cand < current_cand)
                    {
                        best_candidate = Some((cand, delta));
                    }
                } else {
                    best_candidate = Some((cand, delta));
                }
            }
        }

        // 4. DEBOUNCE HOLD TIMER EVALUATION & SESSION HYSTERESIS
        if let Some((cand, delta)) = best_candidate {
            if let Some((ref tracking_cand, start_time)) = self.candidate_advantage_start {
                if tracking_cand == cand {
                    if now.saturating_duration_since(start_time) >= self.hold_time_required {
                        // Hold duration (>= 5.0s) satisfied!
                        if self.session_active {
                            // Mid-match session preservation: DEFER physical default route switch!
                            let reason = format!(
                                "{} score exceeded {} by {:.0}% for > 5.0s, holding mid-match",
                                cand, self.active_adapter, delta
                            );
                            self.pending_deferred_switch = Some(DeferredSwitch {
                                candidate_adapter: cand.clone(),
                                score_delta: delta,
                                hold_duration_reached: now,
                                reason,
                            });
                            log::info!(
                                "AutoRoutingDaemon: Route switch to {} deferred to preserve active game session",
                                cand
                            );
                            return None;
                        } else {
                            // Hold duration satisfied and not in active session: execute switch!
                            let old = self.active_adapter.clone();
                            let new_adapter = cand.clone();
                            self.previous_adapter = Some(old.clone());
                            self.active_adapter = new_adapter.clone();
                            self.last_switch_time = Some(now);
                            self.candidate_advantage_start = None;
                            self.pending_deferred_switch = None;
                            let reason = format!(
                                "{} score exceeded {} by {:.0}% for > 5.0s",
                                new_adapter, old, delta
                            );
                            return Some((old, new_adapter, reason));
                        }
                    }
                } else {
                    // Different candidate became top contender; reset timer
                    self.candidate_advantage_start = Some((cand.clone(), now));
                    self.pending_deferred_switch = None;
                }
            } else {
                // Advantage first detected: start 5.0s timer
                self.candidate_advantage_start = Some((cand.clone(), now));
            }
        } else {
            // Delta dropped below threshold: reset hold timer and pending switch
            self.candidate_advantage_start = None;
            self.pending_deferred_switch = None;
        }

        None
    }

    /// Called when an active gaming match concludes: commits any deferred route switch (soft handover).
    pub fn notify_session_ended(&mut self) -> Option<(String, String, String)> {
        self.session_active = false;
        if let Some(deferred) = self.pending_deferred_switch.take() {
            let is_down = self
                .link_carrier_up
                .get(&deferred.candidate_adapter)
                .map(|up| !*up)
                .unwrap_or(false);
            let consec_losses = self
                .consecutive_probe_losses
                .get(&deferred.candidate_adapter)
                .copied()
                .unwrap_or(0);
            if !is_down && consec_losses < 3 {
                let old = self.active_adapter.clone();
                let new_adapter = deferred.candidate_adapter;
                self.previous_adapter = Some(old.clone());
                self.active_adapter = new_adapter.clone();
                self.last_switch_time = Some(Instant::now());
                self.candidate_advantage_start = None;
                let reason = format!("Post-match handover: {}", deferred.reason);
                return Some((old, new_adapter, reason));
            }
        }
        None
    }
}

// ============================================================================
// 3. Thread-Safe Engine Coordinator
// ============================================================================

pub struct RouteOptimizerEngine {
    app_handle: RwLock<Option<tauri::AppHandle>>,
    daemon: RwLock<AutoRoutingDaemon>,
    current_goal: RwLock<RouteGoal>,
    auto_routing_enabled: AtomicBool,
}

impl RouteOptimizerEngine {
    pub fn get_or_init() -> Arc<Self> {
        GLOBAL_OPTIMIZER
            .get_or_init(|| {
                Arc::new(Self {
                    app_handle: RwLock::new(None),
                    daemon: RwLock::new(AutoRoutingDaemon::new(String::new())),
                    current_goal: RwLock::new(RouteGoal::Latency),
                    auto_routing_enabled: AtomicBool::new(true),
                })
            })
            .clone()
    }

    pub fn global() -> Option<Arc<Self>> {
        GLOBAL_OPTIMIZER.get().cloned()
    }

    pub async fn set_app_handle(&self, handle: tauri::AppHandle) {
        let mut guard = self.app_handle.write().await;
        *guard = Some(handle);
    }

    /// Reconciles the active adapter against newly enumerated adapters when empty or absent.
    pub async fn reconcile_adapters(&self, adapters: &[AdapterInfo]) {
        let mut daemon = self.daemon.write().await;
        for ad in adapters {
            daemon.set_link_carrier(&ad.name, ad.is_up);
        }
        let matched_name = if daemon.active_adapter.is_empty() {
            None
        } else {
            adapters
                .iter()
                .find(|a| a.name == daemon.active_adapter || a.id == daemon.active_adapter)
                .map(|a| a.name.clone())
        };
        if let Some(canonical_name) = matched_name {
            daemon.active_adapter = canonical_name;
        } else {
            daemon.active_adapter = select_default_adapter_name(adapters);
            daemon.candidate_advantage_start = None;
        }
    }

    pub fn set_auto_routing(&self, enabled: bool) {
        self.auto_routing_enabled.store(enabled, Ordering::Release);
    }

    pub fn is_auto_routing(&self) -> bool {
        self.auto_routing_enabled.load(Ordering::Acquire)
    }

    pub async fn set_goal(&self, goal: RouteGoal) {
        let mut guard = self.current_goal.write().await;
        *guard = goal;
    }

    pub async fn get_goal(&self) -> RouteGoal {
        *self.current_goal.read().await
    }

    pub async fn get_active_adapter(&self) -> String {
        let guard = self.daemon.read().await;
        guard.active_adapter.clone()
    }

    pub async fn get_previous_adapter(&self) -> Option<String> {
        let guard = self.daemon.read().await;
        guard.previous_adapter.clone()
    }

    pub async fn set_gaming_session(&self, active: bool) {
        let mut guard = self.daemon.write().await;
        guard.set_gaming_session(active);
    }

    pub async fn is_gaming_session_active(&self) -> bool {
        let guard = self.daemon.read().await;
        guard.session_active
    }

    pub async fn get_pending_deferred_switch(&self) -> Option<DeferredSwitch> {
        let guard = self.daemon.read().await;
        guard.pending_deferred_switch.clone()
    }

    pub async fn notify_session_ended(&self) -> Option<(String, String, String)> {
        let switch_action = {
            let mut daemon = self.daemon.write().await;
            daemon.notify_session_ended()
        };
        if let Some((old_adapter, new_adapter, reason)) = switch_action.clone() {
            self.execute_route_switch(&old_adapter, &new_adapter, reason)
                .await;
        }
        switch_action
    }

    pub async fn notify_manual_switch(&self, adapter: &str, _reason: String) {
        let mut guard = self.daemon.write().await;
        if guard.active_adapter != adapter {
            guard.previous_adapter = Some(guard.active_adapter.clone());
        }
        guard.active_adapter = adapter.to_string();
        guard.last_switch_time = Some(Instant::now());
        guard.candidate_advantage_start = None;
    }

    /// Invoked whenever TelemetryEngine records a probe result or link status change.
    pub async fn on_probe_sample(&self, adapter: &str, success: bool, is_up: bool) {
        let now = Instant::now();
        let goal = *self.current_goal.read().await;

        let switch_action = {
            let mut daemon = self.daemon.write().await;
            daemon.set_link_carrier(adapter, is_up);
            daemon.record_probe_result(adapter, success);

            if !self.is_auto_routing() {
                return;
            }

            // Calculate current scores from TelemetryEngine
            let te = crate::engine::TelemetryEngine::get_or_init();
            let metrics = te.get_live_metrics().await;
            let adapters = te.get_adapters().await;

            if adapters.is_empty() {
                return;
            }

            if daemon.active_adapter.is_empty()
                || !adapters.iter().any(|a| a.name == daemon.active_adapter)
            {
                daemon.active_adapter = select_default_adapter_name(&adapters);
            }

            let mut scores = HashMap::new();
            for ad in &adapters {
                if let Some(m) = metrics.get(&ad.name) {
                    let (composite, _) = score_composite(
                        goal,
                        m.latency_ms,
                        m.jitter_ms,
                        m.packet_loss_pct,
                        ad.link_speed_mbps,
                    );
                    scores.insert(ad.name.clone(), composite);
                } else {
                    scores.insert(ad.name.clone(), 0);
                }
            }

            daemon.evaluate_switch(now, &scores)
        };

        if let Some((old_adapter, new_adapter, reason)) = switch_action {
            self.execute_route_switch(&old_adapter, &new_adapter, reason)
                .await;
        }
    }

    /// Executes the physical OS route metric switch and emits push event.
    pub async fn execute_route_switch(&self, old_adapter: &str, new_adapter: &str, reason: String) {
        {
            let mut guard = self.daemon.write().await;
            guard.active_adapter = new_adapter.to_string();
            guard.previous_adapter = Some(old_adapter.to_string());
            guard.last_switch_time = Some(Instant::now());
            guard.candidate_advantage_start = None;
        }

        log::info!(
            "AutoRoutingDaemon switching route: {} -> {} ({})",
            old_adapter,
            new_adapter,
            reason
        );

        // 1. Update OS route metrics via HAL:
        // Prioritize new optimal route (metric 5) first, then demote old route (metric 25)
        let net_mgr = get_network_manager();
        if let Err(e) = net_mgr.set_interface_metric(new_adapter, 5).await {
            log::error!("Failed to assign preferred metric 5 to {new_adapter}: {e}");
        }
        if !old_adapter.is_empty() && old_adapter != new_adapter {
            if let Err(e) = net_mgr.set_interface_metric(old_adapter, 25).await {
                log::warn!("Failed to demote metric for {old_adapter}: {e}");
            }
        }

        // 2. Emit `route://auto-switched` push event to UI
        let unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let payload = RouteAutoSwitchedEvent {
            new_adapter: new_adapter.to_string(),
            old_adapter: old_adapter.to_string(),
            reason,
            timestamp: Some(unix_ms),
        };

        if let Some(handle) = self.app_handle.read().await.clone() {
            if let Err(e) = handle.emit("route://auto-switched", &payload) {
                log::debug!("Emit route://auto-switched without listeners: {e}");
            }
        }
    }
}

fn select_default_adapter_name(adapters: &[AdapterInfo]) -> String {
    adapters
        .iter()
        .find(|a| a.is_default.unwrap_or(false))
        .or_else(|| {
            adapters
                .iter()
                .filter(|a| a.is_up)
                .min_by_key(|a| a.current_metric)
        })
        .or_else(|| adapters.iter().min_by_key(|a| a.current_metric))
        .map(|a| a.name.clone())
        .unwrap_or_default()
}

/// Helper function to perform route evaluation on a provided set of adapters and metrics.
pub fn evaluate_candidate_routes(
    goal: RouteGoal,
    adapters: &[AdapterInfo],
    metrics: &HashMap<String, TelemetryMetric>,
    active_adapter_name: Option<&str>,
) -> OptimizationResult {
    let current_active = active_adapter_name
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .and_then(|s| {
            adapters
                .iter()
                .find(|a| a.name == s || a.id == s)
                .map(|a| a.name.clone())
        })
        .unwrap_or_else(|| select_default_adapter_name(adapters));

    let mut rankings = Vec::new();
    let mut scores = HashMap::new();
    let mut rationales = HashMap::new();

    for adapter in adapters {
        let speed = adapter.link_speed_mbps;
        if let Some(m) = metrics.get(&adapter.name) {
            let (composite, route_score) =
                score_composite(goal, m.latency_ms, m.jitter_ms, m.packet_loss_pct, speed);

            rankings.push(RouteRanking {
                name: adapter.name.clone(),
                score: composite,
                latency_score: route_score.latency_score,
                stability_score: route_score.stability_score,
                throughput_score: route_score.throughput_score,
            });

            scores.insert(adapter.name.clone(), route_score);
            rationales.insert(
                adapter.name.clone(),
                generate_candidate_rationale(
                    &adapter.name,
                    goal,
                    composite,
                    m.latency_ms,
                    m.jitter_ms,
                    m.packet_loss_pct,
                    speed,
                ),
            );
        } else {
            let zero_score = RouteScore {
                composite: 0,
                latency_score: 0,
                stability_score: 0,
                throughput_score: 0,
            };
            rankings.push(RouteRanking {
                name: adapter.name.clone(),
                score: 0,
                latency_score: 0,
                stability_score: 0,
                throughput_score: 0,
            });
            scores.insert(adapter.name.clone(), zero_score);
            rationales.insert(
                adapter.name.clone(),
                format!("{} has no measured telemetry yet.", adapter.name),
            );
        }
    }

    // Sort rankings descending with tie-breaker preferring current active
    rankings.sort_by(|a, b| {
        b.score.cmp(&a.score).then_with(|| {
            if a.name == current_active {
                std::cmp::Ordering::Less
            } else if b.name == current_active {
                std::cmp::Ordering::Greater
            } else {
                a.name.cmp(&b.name)
            }
        })
    });

    let winner = rankings.first().cloned().unwrap_or_else(|| RouteRanking {
        name: current_active.clone(),
        score: 0,
        latency_score: 0,
        stability_score: 0,
        throughput_score: 0,
    });

    let explanation = if let Some(m) = metrics.get(&winner.name) {
        let sp = adapters
            .iter()
            .find(|a| a.name == winner.name)
            .map(|a| a.link_speed_mbps)
            .unwrap_or(0);
        generate_explanation(
            &winner.name,
            goal,
            m.latency_ms,
            m.jitter_ms,
            m.packet_loss_pct,
            sp,
        )
    } else if winner.name.is_empty() {
        "No network adapters available for route evaluation.".to_string()
    } else {
        format!(
            "{} has no measured telemetry yet; waiting for live probe results.",
            winner.name
        )
    };
    let should_switch = !winner.name.is_empty()
        && winner.name != current_active
        && metrics.contains_key(&winner.name);

    OptimizationResult {
        recommended_adapter: winner.name,
        explanation,
        rankings,
        current_adapter: current_active,
        confidence_score: winner.score,
        scores,
        rationales,
        should_switch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_score_latency_normal() {
        assert_eq!(score_latency(0.0, 0.0, 0.0), 100.0);
        assert_eq!(score_latency(10.0, 0.0, 0.0), 80.0);
        assert_eq!(score_latency(0.0, 5.0, 0.0), 85.0);
        assert_eq!(score_latency(0.0, 0.0, 1.0), 70.0);
        assert_eq!(score_latency(100.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn test_score_stability_normal() {
        assert_eq!(score_stability(0.0, 0.0), 100.0);
        assert_eq!(score_stability(2.0, 0.0), 80.0);
        assert_eq!(score_stability(0.0, 1.0), 60.0);
        assert_eq!(score_stability(10.0, 0.0), 0.0);
    }

    #[test]
    fn test_score_throughput_normal() {
        assert_eq!(score_throughput(1000), 100.0);
        assert_eq!(score_throughput(500), 50.0);
        assert_eq!(score_throughput(2500), 100.0);
        assert_eq!(score_throughput(0), 0.0);
    }

    #[test]
    fn test_score_composite_balanced() {
        let (comp, s) = score_composite("balanced", 10.0, 0.0, 0.0, 1000);
        // S_lat = 80, S_stab = 100, S_tp = 100
        // Comp = 0.55*80 + 0.30*100 + 0.15*100 = 44 + 30 + 15 = 89
        assert_eq!(comp, 89);
        assert_eq!(s.latency_score, 80);
        assert_eq!(s.stability_score, 100);
        assert_eq!(s.throughput_score, 100);
    }

    #[test]
    fn test_explanations() {
        let exp_lat = generate_explanation("Ethernet", "latency", 11.2, 1.0, 0.0, 1000);
        assert!(exp_lat.contains("Ethernet has the strongest latency-first score"));
        assert!(exp_lat.contains("11.2 ms RTT"));

        let exp_tp = generate_explanation("Ethernet", "throughput", 10.0, 0.5, 0.0, 1000);
        assert!(exp_tp.contains("1 Gbps"));

        let exp_tp2 = generate_explanation("Wi-Fi", "throughput", 20.0, 2.0, 0.0, 512);
        assert!(exp_tp2.contains("512 Mbps"));

        let exp_stab = generate_explanation("Wi-Fi", "stability", 15.0, 0.5, 0.0, 300);
        assert!(exp_stab.contains("best measured stability score"));

        let exp_bal = generate_explanation("Ethernet", "balanced", 12.0, 1.0, 0.0, 1000);
        assert!(exp_bal.contains("combined with the current balanced weights"));
    }

    #[test]
    fn test_evaluate_candidate_routes_unmeasured_scores_zero() {
        let adapters = vec![AdapterInfo {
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
        }];
        let metrics = HashMap::new();
        let res = evaluate_candidate_routes(RouteGoal::Latency, &adapters, &metrics, None);
        assert_eq!(res.rankings.len(), 1);
        assert_eq!(res.rankings[0].score, 0);
        assert_eq!(res.rankings[0].latency_score, 0);
        assert_eq!(res.rankings[0].stability_score, 0);
        assert_eq!(res.rankings[0].throughput_score, 0);
        assert!(!res.should_switch);
        assert!(res.explanation.contains("no measured telemetry yet"));
        assert!(res.rationales["Ethernet"].contains("no measured telemetry yet"));
    }

    #[test]
    fn test_daemon_hysteresis_and_failover() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 90);

        // t0: starts hold timer
        assert!(daemon.evaluate_switch(t0, &scores).is_none());
        assert!(daemon.candidate_advantage_start.is_some());

        // t0 + 5.1s: switch!
        let t1 = t0 + Duration::from_millis(5100);
        let res = daemon.evaluate_switch(t1, &scores);
        assert!(res.is_some());
        let (old_ad, new_ad, _) = res.unwrap();
        assert_eq!(old_ad, "Ethernet");
        assert_eq!(new_ad, "Wi-Fi");
        assert_eq!(daemon.active_adapter, "Wi-Fi");

        // Carrier drop on Wi-Fi: instant failover back to Ethernet
        daemon.set_link_carrier("Wi-Fi", false);
        daemon.set_link_carrier("Ethernet", true);
        scores.insert("Wi-Fi".to_string(), 0);
        scores.insert("Ethernet".to_string(), 80);

        let res_failover = daemon.evaluate_switch(t1 + Duration::from_secs(1), &scores);
        assert!(res_failover.is_some());
        let (old_ad_failover, reverted, reason) = res_failover.unwrap();
        assert_eq!(old_ad_failover, "Wi-Fi");
        assert_eq!(reverted, "Ethernet");
        assert!(reason.contains("Carrier loss detected"));
    }

    #[test]
    fn test_score_nan_and_infinity_sanitization() {
        // NaN inputs must evaluate to 0.0, never 100.0
        assert_eq!(score_latency(f64::NAN, 0.0, 0.0), 0.0);
        assert_eq!(score_latency(0.0, f64::NAN, 0.0), 0.0);
        assert_eq!(score_latency(0.0, 0.0, f64::NAN), 0.0);
        assert_eq!(score_latency(f64::NAN, f64::NAN, f64::NAN), 0.0);

        assert_eq!(score_stability(f64::NAN, 0.0), 0.0);
        assert_eq!(score_stability(0.0, f64::NAN), 0.0);
        assert_eq!(score_stability(f64::NAN, f64::NAN), 0.0);

        // +Infinity inputs must clamp to 0.0
        assert_eq!(score_latency(f64::INFINITY, 0.0, 0.0), 0.0);
        assert_eq!(score_latency(0.0, f64::INFINITY, 0.0), 0.0);
        assert_eq!(score_latency(0.0, 0.0, f64::INFINITY), 0.0);
        assert_eq!(score_stability(f64::INFINITY, 0.0), 0.0);
        assert_eq!(score_stability(0.0, f64::INFINITY), 0.0);

        // Negative inputs (including -Infinity) clamp to 0.0 ms -> score 100.0
        assert_eq!(score_latency(-50.0, 0.0, 0.0), 100.0);
        assert_eq!(score_latency(f64::NEG_INFINITY, 0.0, 0.0), 100.0);
        assert_eq!(score_stability(f64::NEG_INFINITY, 0.0), 100.0);
    }

    #[test]
    fn test_evaluate_switch_deterministic_tie_breaking() {
        let mut daemon = AutoRoutingDaemon::new("Cellular".to_string());
        let now = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Cellular".to_string(), 50);
        scores.insert("Wi-Fi".to_string(), 80); // delta 30
        scores.insert("Ethernet".to_string(), 80); // delta 30 (tied)

        // Across repeated evaluations, Ethernet must consistently be selected
        // as best candidate because "Ethernet" < "Wi-Fi" lexicographically.
        for _ in 0..10 {
            let _ = daemon.evaluate_switch(now, &scores);
            assert_eq!(
                daemon
                    .candidate_advantage_start
                    .as_ref()
                    .map(|(cand, _)| cand.as_str()),
                Some("Ethernet"),
                "Tie-breaking must deterministically select Ethernet without flipping"
            );
        }
    }

    #[test]
    fn test_evaluate_switch_clock_backward_jump_safety() {
        let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Ethernet".to_string(), 70);
        scores.insert("Wi-Fi".to_string(), 90);

        // Start hold timer at t0
        assert!(daemon.evaluate_switch(t0, &scores).is_none());
        assert!(daemon.candidate_advantage_start.is_some());

        // Backward clock jump: now < start_time
        let t_past = t0 - Duration::from_secs(10);
        // saturating_duration_since must return Duration::ZERO without panicking
        let res = daemon.evaluate_switch(t_past, &scores);
        assert!(res.is_none());
        // Hold timer tracking remains intact
        assert!(daemon.candidate_advantage_start.is_some());
    }

    #[test]
    fn test_daemon_mid_match_session_preservation_deferral() {
        let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
        daemon.set_gaming_session(true);
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Wi-Fi".to_string(), 60);
        scores.insert("Ethernet".to_string(), 85); // +25 delta

        // t0: hold timer starts
        assert!(daemon.evaluate_switch(t0, &scores).is_none());
        assert!(daemon.pending_deferred_switch.is_none());

        // t0 + 5.1s: hold duration reached, but gaming session active -> DEFERRED!
        let t1 = t0 + Duration::from_millis(5100);
        let res = daemon.evaluate_switch(t1, &scores);
        assert!(res.is_none(), "Must not switch default route mid-match");
        assert!(daemon.pending_deferred_switch.is_some());
        let deferred = daemon.pending_deferred_switch.as_ref().unwrap();
        assert_eq!(deferred.candidate_adapter, "Ethernet");
        assert_eq!(daemon.active_adapter, "Wi-Fi", "Active adapter must remain unchanged");

        // When match concludes: commit soft handover
        let handover = daemon.notify_session_ended();
        assert!(handover.is_some());
        let (old, new_ad, reason) = handover.unwrap();
        assert_eq!(old, "Wi-Fi");
        assert_eq!(new_ad, "Ethernet");
        assert!(reason.contains("Post-match handover"));
        assert_eq!(daemon.active_adapter, "Ethernet");
        assert!(daemon.pending_deferred_switch.is_none());
    }

    #[test]
    fn test_daemon_emergency_failover_during_match_overrides_session() {
        let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
        daemon.set_gaming_session(true);
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Wi-Fi".to_string(), 80);
        scores.insert("Ethernet".to_string(), 75);

        // Active carrier drops during active match
        daemon.set_link_carrier("Wi-Fi", false);
        daemon.set_link_carrier("Ethernet", true);

        let res = daemon.evaluate_switch(t0, &scores);
        assert!(res.is_some(), "Carrier drop must trigger immediate failover even mid-match");
        let (old, new_ad, reason) = res.unwrap();
        assert_eq!(old, "Wi-Fi");
        assert_eq!(new_ad, "Ethernet");
        assert!(reason.contains("Carrier loss detected"));
        assert_eq!(daemon.active_adapter, "Ethernet");
    }

    #[test]
    fn test_daemon_emergency_failover_3_probe_losses_during_match() {
        let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
        daemon.set_gaming_session(true);
        let t0 = Instant::now();
        let mut scores = HashMap::new();
        scores.insert("Wi-Fi".to_string(), 80);
        scores.insert("Ethernet".to_string(), 75);

        daemon.set_link_carrier("Wi-Fi", true);
        daemon.set_link_carrier("Ethernet", true);
        daemon.record_probe_result("Wi-Fi", false);
        daemon.record_probe_result("Wi-Fi", false);
        daemon.record_probe_result("Wi-Fi", false);

        let res = daemon.evaluate_switch(t0, &scores);
        assert!(res.is_some(), "3 probe losses must trigger immediate failover even mid-match");
        let (old, new_ad, reason) = res.unwrap();
        assert_eq!(old, "Wi-Fi");
        assert_eq!(new_ad, "Ethernet");
        assert!(reason.contains("3 consecutive lost probes detected"));
        assert_eq!(daemon.active_adapter, "Ethernet");
    }
}
