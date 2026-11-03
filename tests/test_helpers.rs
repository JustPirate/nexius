//! Shared Test Fixtures, Mock Subsystems, and Mathematical Models
//! Opaque-box E2E testing framework for Nexus Net

#![allow(dead_code, unused_imports)]

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ============================================================================
// 1. Data Transfer Objects & Schemas (PROTOCOL.md & PROJECT.md)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdapterInfo {
    pub id: String,
    pub name: String,
    pub adapter_type: String, // "Ethernet" | "Wi-Fi" | "Cellular"
    pub ip_address: String,
    pub is_active: bool,
    pub is_default: bool,
    pub current_metric: u32,
    pub link_speed_mbps: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NetworkAdapterInfo {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub ip_addresses: Vec<String>,
    pub gateway: Option<String>,
    pub is_up: bool,
    pub is_wireless: bool,
    pub link_speed_mbps: u64,
    pub current_metric: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TelemetryMetric {
    pub latency_ms: f64,
    pub jitter_ms: f64,
    pub packet_loss_pct: f64,
    pub throughput_mbps: f64,
    pub last_updated: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LiveMetrics {
    pub latency_ms: f64,
    pub jitter_ms: f64,
    pub packet_loss_pct: f64,
    pub bytes_rx_sec: u64,
    pub bytes_tx_sec: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RouteScore {
    pub composite: u32,
    pub latency_score: u32,
    pub stability_score: u32,
    pub throughput_score: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RouteRanking {
    pub name: String,
    pub score: u32,
    pub latency_score: u32,
    pub stability_score: u32,
    pub throughput_score: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OptimizationResult {
    pub recommended_adapter: String,
    pub current_adapter: String,
    pub confidence_score: u32,
    pub scores: HashMap<String, RouteScore>,
    pub rationales: HashMap<String, String>,
    pub should_switch: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RouteEvaluationResponse {
    pub recommended_adapter: String,
    pub explanation: String,
    pub rankings: Vec<RouteRanking>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ApplyRouteRequest {
    pub adapter_name: String,
    pub manual_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ApplyRouteResponse {
    pub success: bool,
    pub active_preferred: String,
    pub metric_assigned: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RouteApplyResult {
    pub success: bool,
    pub adapter_name: String,
    pub assigned_metric: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetGamingLockdownRequest {
    pub enabled: bool,
    pub allowed_executables: Vec<String>,
    pub timeout_minutes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetGamingLockdownResponse {
    pub status: String,
    pub blocked_app_count_estimate: u32,
    pub expires_at_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LockdownResult {
    pub active: bool,
    pub blocked_interfaces: Vec<String>,
    pub firewall_rules_count: u32,
    pub watchdog_lease_seconds: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EmergencyUnlockResponse {
    pub cleared: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EmergencyUnlockResult {
    pub success: bool,
    pub rules_flushed: u32,
    pub metrics_restored: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TelemetryTickEvent {
    pub adapter: String,
    pub latency: f64,
    pub jitter: f64,
    pub loss: f64,
    pub bytes_rx_sec: u64,
    pub bytes_tx_sec: u64,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RouteAutoSwitchedEvent {
    pub new_adapter: String,
    pub old_adapter: String,
    pub reason: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GameDetectedEvent {
    pub game_title: String,
    pub executable_path: String,
    pub profile_applied: String,
}

// ============================================================================
// 2. Mathematical Engine & Sliding Window Buffer (N = 30)
// ============================================================================

#[derive(Debug, Clone)]
pub struct RollingBuffer {
    pub capacity: usize,
    pub samples: Vec<Option<f64>>, // Some(rtt_ms) or None for dropped probe
}

impl RollingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            samples: Vec::with_capacity(capacity),
        }
    }

    pub fn push(&mut self, sample: Option<f64>) {
        if self.samples.len() >= self.capacity {
            self.samples.remove(0);
        }
        self.samples.push(sample);
    }

    pub fn count_total(&self) -> usize {
        self.samples.len()
    }

    pub fn count_loss(&self) -> usize {
        self.samples.iter().filter(|s| s.is_none()).count()
    }

    pub fn valid_rtts(&self) -> Vec<f64> {
        self.samples.iter().filter_map(|s| *s).collect()
    }

    pub fn packet_loss_pct(&self) -> f64 {
        let total = self.count_total();
        if total == 0 {
            return 0.0;
        }
        (self.count_loss() as f64 / total as f64) * 100.0
    }

    pub fn mean_latency(&self) -> f64 {
        let valid = self.valid_rtts();
        if valid.is_empty() {
            if self.samples.is_empty() {
                0.0
            } else {
                999.0 // Saturated timeout constant on 100% loss
            }
        } else {
            let sum: f64 = valid.iter().sum();
            sum / valid.len() as f64
        }
    }

    pub fn jitter_stddev(&self) -> f64 {
        let valid = self.valid_rtts();
        let m = valid.len();
        if m < 2 {
            return 0.0;
        }
        let mean = self.mean_latency();
        let variance_sum: f64 = valid.iter().map(|x| (x - mean).powi(2)).sum();
        (variance_sum / m as f64).sqrt()
    }

    pub fn compute_metrics(&self, bytes_rx_sec: u64, bytes_tx_sec: u64) -> LiveMetrics {
        LiveMetrics {
            latency_ms: self.mean_latency(),
            jitter_ms: self.jitter_stddev(),
            packet_loss_pct: self.packet_loss_pct(),
            bytes_rx_sec,
            bytes_tx_sec,
        }
    }
}

// Route Scoring Functions
pub fn score_latency(rtt: f64, jitter: f64, loss: f64) -> f64 {
    let raw = 100.0 - (2.0 * rtt) - (3.0 * jitter) - (30.0 * loss);
    raw.clamp(0.0, 100.0)
}

pub fn score_stability(jitter: f64, loss: f64) -> f64 {
    let raw = 100.0 - (10.0 * jitter) - (40.0 * loss);
    raw.clamp(0.0, 100.0)
}

pub fn score_throughput(capacity_mbps: u64) -> f64 {
    let raw = capacity_mbps as f64 / 10.0;
    raw.clamp(0.0, 100.0)
}

pub fn score_composite(
    goal: &str,
    rtt: f64,
    jitter: f64,
    loss: f64,
    capacity_mbps: u64,
) -> (u32, RouteScore) {
    let s_lat = score_latency(rtt, jitter, loss);
    let s_stab = score_stability(jitter, loss);
    let s_tp = score_throughput(capacity_mbps);

    let composite_f64 = match goal {
        "latency" | "lowest-latency" => s_lat,
        "balanced" => (0.55 * s_lat) + (0.30 * s_stab) + (0.15 * s_tp),
        "throughput" => s_tp,
        "stability" => s_stab,
        _ => s_lat,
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

pub fn generate_explanation(
    winner_name: &str,
    goal: &str,
    rtt: f64,
    jitter: f64,
    loss: f64,
    throughput_mbps: u64,
) -> String {
    match goal {
        "throughput" => {
            let speed_str = if throughput_mbps >= 1000 {
                "1 Gbps".to_string()
            } else {
                format!("{} Mbps", throughput_mbps)
            };
            format!(
                "{} has the highest sample throughput at {}. This favors downloads and high-throughput tasks over minimum ping.",
                winner_name, speed_str
            )
        }
        "stability" => {
            format!(
                "{} has the best sample stability score from jitter and packet-loss measurements.",
                winner_name
            )
        }
        "balanced" => {
            format!(
                "{} scores highest when latency, stability and throughput are combined with the current balanced weights.",
                winner_name
            )
        }
        _ => {
            format!(
                "{} has the strongest latency-first score: {:.1} ms RTT, {:.1} ms jitter and {:.1}% sample loss.",
                winner_name, rtt, jitter, loss
            )
        }
    }
}

// DNS Query Synthesizer (48 bytes unprivileged probe)
pub fn synthesize_dns_query_48_bytes(query_id: u16) -> [u8; 48] {
    let mut packet = [0u8; 48];
    // Query ID
    packet[0] = (query_id >> 8) as u8;
    packet[1] = (query_id & 0xFF) as u8;
    // Flags: 0x0100 (Standard Query, Recursion Desired)
    packet[2] = 0x01;
    packet[3] = 0x00;
    // QDCOUNT: 1
    packet[4] = 0x00;
    packet[5] = 0x01;
    // ANCOUNT: 0, NSCOUNT: 0
    // ARCOUNT: 1 (EDNS0 OPT RR)
    packet[10] = 0x00;
    packet[11] = 0x01;
    // QNAME: \x0a cloudflare \x03 com \x00 (16 bytes)
    let qname = b"\x0Acloudflare\x03com\x00";
    packet[12..28].copy_from_slice(qname);
    // QTYPE: 0x0001 (A), QCLASS: 0x0001 (IN)
    packet[28] = 0x00;
    packet[29] = 0x01;
    packet[30] = 0x00;
    packet[31] = 0x01;
    // EDNS0 OPT RR Header: Name 0x00, Type 41 (0x0029), Payload 4096 (0x1000)
    packet[32] = 0x00;
    packet[33] = 0x00;
    packet[34] = 0x29;
    packet[35] = 0x10;
    packet[36] = 0x00;
    // Flags & DataLen: 0
    // Padding: remaining bytes are zero
    packet
}

pub fn is_physical_interface_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower == "lo"
        || lower.starts_with("docker")
        || lower.starts_with("br-")
        || lower.starts_with("veth")
        || lower.starts_with("tun")
        || lower.starts_with("tap")
        || lower.contains("wireguard")
        || lower.contains("vmware")
        || lower.contains("hyper-v")
        || lower.contains("virtual")
        || lower.starts_with("p2p-")
    {
        return false;
    }
    true
}

// ============================================================================
// 3. Anti-Flapping Auto-Routing Daemon Model
// ============================================================================

pub struct AutoRoutingDaemon {
    pub active_adapter: String,
    pub hold_time_required: Duration,
    pub cooldown_required: Duration,
    pub min_score_delta: f64,
    // State
    pub candidate_advantage_start: Option<(String, Instant)>,
    pub last_switch_time: Option<Instant>,
    pub consecutive_probe_losses: HashMap<String, u32>,
    pub link_carrier_up: HashMap<String, bool>,
}

impl AutoRoutingDaemon {
    pub fn new(active_adapter: String) -> Self {
        Self {
            active_adapter,
            hold_time_required: Duration::from_millis(5000),
            cooldown_required: Duration::from_millis(15000),
            min_score_delta: 15.0,
            candidate_advantage_start: None,
            last_switch_time: None,
            consecutive_probe_losses: HashMap::new(),
            link_carrier_up: HashMap::new(),
        }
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

    pub fn evaluate_switch(
        &mut self,
        now: Instant,
        scores: &HashMap<String, u32>,
    ) -> Option<(String, String)> {
        // Returns Some((new_adapter, reason))
        // 1. Hard link-failure / 3 lost probes check on active adapter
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
            candidates.sort_by(|a, b| b.1.cmp(a.1));

            if let Some((best, _)) = candidates.first() {
                let old = self.active_adapter.clone();
                let new_adapter = (*best).clone();
                self.active_adapter = new_adapter.clone();
                self.last_switch_time = Some(now);
                self.candidate_advantage_start = None;
                let reason = if active_down {
                    format!("Carrier loss detected on active interface {}", old)
                } else {
                    format!(
                        "3 consecutive lost probes detected on active interface {}",
                        old
                    )
                };
                return Some((new_adapter, reason));
            }
        }

        // 2. Check cooldown window (15.0s)
        if let Some(last_switch) = self.last_switch_time {
            if now.duration_since(last_switch) < self.cooldown_required {
                return None; // Cooldown active, suppress flapping
            }
        }

        let active_score = *scores.get(&self.active_adapter).unwrap_or(&0) as f64;

        // Find candidate with greatest delta
        let mut best_candidate: Option<(&String, f64)> = None;
        for (cand, &score) in scores.iter() {
            if cand == &self.active_adapter {
                continue;
            }
            let delta = score as f64 - active_score;
            if delta >= self.min_score_delta {
                if let Some((_, current_max)) = best_candidate {
                    if delta > current_max {
                        best_candidate = Some((cand, delta));
                    }
                } else {
                    best_candidate = Some((cand, delta));
                }
            }
        }

        if let Some((cand, delta)) = best_candidate {
            if let Some((ref tracking_cand, start_time)) = self.candidate_advantage_start {
                if tracking_cand == cand {
                    if now.duration_since(start_time) >= self.hold_time_required {
                        // Hold timer satisfied! Trigger switch!
                        let old = self.active_adapter.clone();
                        let new_adapter = cand.clone();
                        self.active_adapter = new_adapter.clone();
                        self.last_switch_time = Some(now);
                        self.candidate_advantage_start = None;
                        let reason = format!(
                            "{} score exceeded {} by {:.0}% for > 5.0s",
                            new_adapter, old, delta
                        );
                        return Some((new_adapter, reason));
                    }
                } else {
                    // Different candidate became better; reset hold timer
                    self.candidate_advantage_start = Some((cand.clone(), now));
                }
            } else {
                // Start hold timer
                self.candidate_advantage_start = Some((cand.clone(), now));
            }
        } else {
            // Delta dropped below threshold; reset hold timer
            self.candidate_advantage_start = None;
        }

        None
    }
}

// ============================================================================
// 4. Fail-Safe Watchdog State Machine Model
// ============================================================================

pub struct WatchdogStateMachine {
    pub is_armed: bool,
    pub lease_deadline: Option<Instant>,
    pub last_heartbeat: Instant,
    pub missed_heartbeats: u32,
    pub emergency_flushed: bool,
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

    pub fn arm(&mut self, now: Instant, duration_secs: u64) {
        self.is_armed = true;
        self.lease_deadline = if duration_secs > 0 {
            Some(now + Duration::from_secs(duration_secs))
        } else {
            None // No timeout option
        };
        self.last_heartbeat = now;
        self.missed_heartbeats = 0;
        self.emergency_flushed = false;
    }

    pub fn heartbeat_pulse(&mut self, now: Instant) {
        if self.is_armed {
            self.last_heartbeat = now;
            self.missed_heartbeats = 0;
        }
    }

    pub fn tick_check(&mut self, now: Instant) -> bool {
        // Returns true if emergency tripped
        if !self.is_armed || self.emergency_flushed {
            return false;
        }

        // Check lease expiration
        if let Some(deadline) = self.lease_deadline {
            if now >= deadline {
                self.emergency_flushed = true;
                self.is_armed = false;
                return true;
            }
        }

        // Check missed heartbeat pulses (each check is 5s, 3 checks = 15s)
        if now.duration_since(self.last_heartbeat) >= Duration::from_secs(15) {
            self.emergency_flushed = true;
            self.is_armed = false;
            return true;
        }

        false
    }

    pub fn disarm(&mut self) {
        self.is_armed = false;
        self.lease_deadline = None;
    }

    pub fn emergency_unlock(&mut self) {
        self.is_armed = false;
        self.lease_deadline = None;
        self.emergency_flushed = true;
    }
}

// ============================================================================
// 5. Mock Subsystems (HAL Traits & Test Doubles)
// ============================================================================

#[async_trait]
pub trait NetworkManager: Send + Sync {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String>;
    async fn set_interface_metric(&self, adapter_name: &str, metric: u32) -> Result<(), String>;
    async fn restore_default_metrics(&self) -> Result<(), String>;
}

#[async_trait]
pub trait FirewallManager: Send + Sync {
    async fn enable_lockdown(&self, allowed_executables: &[String]) -> Result<(), String>;
    async fn disable_lockdown(&self) -> Result<(), String>;
    async fn emergency_flush(&self) -> Result<(), String>;
    async fn is_lockdown_active(&self) -> bool;
}

pub struct MockNetworkManager {
    pub adapters: Mutex<Vec<AdapterInfo>>,
    pub metric_assignments: Mutex<HashMap<String, u32>>,
    pub baseline_metrics: Mutex<HashMap<String, u32>>,
    pub should_fail: AtomicBool,
}

impl MockNetworkManager {
    pub fn new() -> Self {
        let default_adapters = vec![
            AdapterInfo {
                id: "eth0".to_string(),
                name: "Ethernet".to_string(),
                adapter_type: "Ethernet".to_string(),
                ip_address: "192.168.1.50".to_string(),
                is_active: true,
                is_default: true,
                current_metric: 25,
                link_speed_mbps: 1000,
            },
            AdapterInfo {
                id: "wlan0".to_string(),
                name: "Wi-Fi".to_string(),
                adapter_type: "Wi-Fi".to_string(),
                ip_address: "192.168.1.51".to_string(),
                is_active: true,
                is_default: false,
                current_metric: 35,
                link_speed_mbps: 512,
            },
            AdapterInfo {
                id: "usb0".to_string(),
                name: "USB Tethering".to_string(),
                adapter_type: "Cellular".to_string(),
                ip_address: "192.168.42.10".to_string(),
                is_active: false,
                is_default: false,
                current_metric: 50,
                link_speed_mbps: 312,
            },
        ];

        let mut baseline = HashMap::new();
        for a in &default_adapters {
            baseline.insert(a.name.clone(), a.current_metric);
        }

        Self {
            adapters: Mutex::new(default_adapters),
            metric_assignments: Mutex::new(HashMap::new()),
            baseline_metrics: Mutex::new(baseline),
            should_fail: AtomicBool::new(false),
        }
    }
}

#[async_trait]
impl NetworkManager for MockNetworkManager {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Netlink enumeration failed: EPERM".to_string());
        }
        let list = self.adapters.lock().unwrap().clone();
        Ok(list)
    }

    async fn set_interface_metric(&self, adapter_name: &str, metric: u32) -> Result<(), String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Failed to set interface metric: Permission denied".to_string());
        }
        let mut map = self.metric_assignments.lock().unwrap();
        map.insert(adapter_name.to_string(), metric);
        Ok(())
    }

    async fn restore_default_metrics(&self) -> Result<(), String> {
        let baseline = self.baseline_metrics.lock().unwrap().clone();
        let mut current = self.metric_assignments.lock().unwrap();
        for (name, metric) in baseline {
            current.insert(name, metric);
        }
        Ok(())
    }
}

pub struct MockFirewallManager {
    pub is_active: AtomicBool,
    pub allowed_apps: Mutex<Vec<String>>,
    pub rule_handles: Mutex<HashMap<String, u32>>,
    pub enable_calls: AtomicU32,
    pub disable_calls: AtomicU32,
    pub emergency_flush_calls: AtomicU32,
    pub should_fail: AtomicBool,
}

impl MockFirewallManager {
    pub fn new() -> Self {
        Self {
            is_active: AtomicBool::new(false),
            allowed_apps: Mutex::new(Vec::new()),
            rule_handles: Mutex::new(HashMap::new()),
            enable_calls: AtomicU32::new(0),
            disable_calls: AtomicU32::new(0),
            emergency_flush_calls: AtomicU32::new(0),
            should_fail: AtomicBool::new(false),
        }
    }
}

#[async_trait]
impl FirewallManager for MockFirewallManager {
    async fn enable_lockdown(&self, allowed_executables: &[String]) -> Result<(), String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Insufficient privilege".to_string());
        }
        self.enable_calls.fetch_add(1, Ordering::SeqCst);
        let mut apps = self.allowed_apps.lock().unwrap();
        apps.clear();
        apps.extend_from_slice(allowed_executables);

        let mut handles = self.rule_handles.lock().unwrap();
        handles.clear();
        let mut next_h = 10u32;
        for app in allowed_executables {
            handles.insert(app.clone(), next_h);
            next_h += 1;
        }

        self.is_active.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn disable_lockdown(&self) -> Result<(), String> {
        if self.should_fail.load(Ordering::SeqCst) {
            return Err("Firewall engine error: Failed to purge rules".to_string());
        }
        self.disable_calls.fetch_add(1, Ordering::SeqCst);
        self.allowed_apps.lock().unwrap().clear();
        self.rule_handles.lock().unwrap().clear();
        self.is_active.store(false, Ordering::SeqCst);
        Ok(())
    }

    async fn emergency_flush(&self) -> Result<(), String> {
        self.emergency_flush_calls.fetch_add(1, Ordering::SeqCst);
        self.allowed_apps.lock().unwrap().clear();
        self.rule_handles.lock().unwrap().clear();
        self.is_active.store(false, Ordering::SeqCst);
        Ok(())
    }

    async fn is_lockdown_active(&self) -> bool {
        self.is_active.load(Ordering::SeqCst)
    }
}

// ============================================================================
// 6. Integrated Test Harness Controller
// ============================================================================

pub struct TestHarness {
    pub net_mgr: Arc<MockNetworkManager>,
    pub fw_mgr: Arc<MockFirewallManager>,
    pub watchdog: Arc<Mutex<WatchdogStateMachine>>,
    pub buffers: Arc<Mutex<HashMap<String, RollingBuffer>>>,
}

impl TestHarness {
    pub fn new() -> Self {
        let mut buffers = HashMap::new();
        buffers.insert("Ethernet".to_string(), RollingBuffer::new(30));
        buffers.insert("Wi-Fi".to_string(), RollingBuffer::new(30));
        buffers.insert("USB Tethering".to_string(), RollingBuffer::new(30));

        Self {
            net_mgr: Arc::new(MockNetworkManager::new()),
            fw_mgr: Arc::new(MockFirewallManager::new()),
            watchdog: Arc::new(Mutex::new(WatchdogStateMachine::new())),
            buffers: Arc::new(Mutex::new(buffers)),
        }
    }

    pub fn feed_probe_sample(&self, adapter: &str, rtt: Option<f64>) {
        let mut map = self.buffers.lock().unwrap();
        if let Some(buf) = map.get_mut(adapter) {
            buf.push(rtt);
        }
    }

    pub fn get_metrics(&self, adapter: &str) -> Option<LiveMetrics> {
        let map = self.buffers.lock().unwrap();
        map.get(adapter).map(|buf| buf.compute_metrics(1024, 512))
    }
}
