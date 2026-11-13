//! Background Telemetry Engine & IPC Streaming Coordinator
//!
//! Manages continuous background probing loops, adaptive cadence switching,
//! rolling statistics calculation, and live `telemetry://tick` event streaming to Tauri webviews.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::Emitter;
use tokio::sync::{broadcast, RwLock};

use super::prober::{create_pinned_udp_socket, InterfacePinConfig, UdpProber};
use super::stats::{calculate_bandwidth_rates, BandwidthSample, RollingBuffer};
use crate::hal::get_network_manager;
use crate::models::{AdapterInfo, TelemetryMetric};

static GLOBAL_ENGINE: OnceLock<Arc<TelemetryEngine>> = OnceLock::new();

/// Payload structure for `telemetry://tick` push events emitted to the webview.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TelemetryTickPayload {
    pub adapter: String,
    pub latency: f64,
    pub jitter: f64,
    pub loss: f64,
    pub bytes_rx_sec: u64,
    pub bytes_tx_sec: u64,
    pub throughput: f64,
    pub timestamp: u64,
}

pub struct TelemetryEngine {
    app_handle: RwLock<Option<tauri::AppHandle>>,
    adapters: RwLock<Vec<AdapterInfo>>,
    buffers: RwLock<HashMap<String, RollingBuffer>>,
    bandwidth_history: RwLock<HashMap<String, BandwidthSample>>,
    latest_metrics: RwLock<HashMap<String, TelemetryMetric>>,
    target_probe_endpoint: RwLock<Option<SocketAddr>>,
    session_active: AtomicBool,
    shutdown_tx: broadcast::Sender<()>,
}

impl TelemetryEngine {
    /// Obtains reference to the singleton TelemetryEngine, or initializes it if not yet created.
    pub fn get_or_init() -> Arc<Self> {
        GLOBAL_ENGINE
            .get_or_init(|| {
                let (shutdown_tx, _) = broadcast::channel(1);
                Arc::new(Self {
                    app_handle: RwLock::new(None),
                    adapters: RwLock::new(Vec::new()),
                    buffers: RwLock::new(HashMap::new()),
                    bandwidth_history: RwLock::new(HashMap::new()),
                    latest_metrics: RwLock::new(HashMap::new()),
                    target_probe_endpoint: RwLock::new(None),
                    session_active: AtomicBool::new(false),
                    shutdown_tx,
                })
            })
            .clone()
    }

    /// Retrieves the global engine instance if initialized.
    pub fn global() -> Option<Arc<Self>> {
        GLOBAL_ENGINE.get().cloned()
    }

    /// Attaches the Tauri AppHandle for webview event streaming.
    pub async fn set_app_handle(&self, handle: tauri::AppHandle) {
        let mut guard = self.app_handle.write().await;
        *guard = Some(handle.clone());
        let opt = crate::engine::RouteOptimizerEngine::get_or_init();
        opt.set_app_handle(handle).await;
    }

    /// Adjusts the probing cadence: 1.0s interval when active/gaming, 2.0s when idle.
    pub fn set_gaming_session(&self, active: bool) {
        self.session_active.store(active, Ordering::Release);
    }

    /// Checks whether high-frequency gaming cadence is currently active.
    pub fn is_gaming_session(&self) -> bool {
        self.session_active.load(Ordering::Acquire)
    }

    /// Configures a dynamic target endpoint for targeted game match probing.
    /// If None, probing reverts to the default Anycast DNS resolver (`1.1.1.1:53`).
    pub async fn set_target_probe_endpoint(&self, target: Option<SocketAddr>) {
        let mut guard = self.target_probe_endpoint.write().await;
        *guard = target;
        log::info!("TelemetryEngine dynamic probe target updated to: {:?}", target);
    }

    /// Retrieves the currently configured dynamic probe target, if any.
    pub async fn get_target_probe_endpoint(&self) -> Option<SocketAddr> {
        let guard = self.target_probe_endpoint.read().await;
        *guard
    }

    /// Retrieves current snapshot of all active adapter telemetry metrics.
    pub async fn get_live_metrics(&self) -> HashMap<String, TelemetryMetric> {
        let guard = self.latest_metrics.read().await;
        guard.clone()
    }

    /// Retrieves current snapshot of discovered network adapters.
    pub async fn get_adapters(&self) -> Vec<AdapterInfo> {
        let guard = self.adapters.read().await;
        guard.clone()
    }

    /// Re-enumerates physical network interfaces via the platform HAL.
    pub async fn refresh_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        let manager = get_network_manager();
        let list = manager.enumerate_adapters().await?;
        let mut guard = self.adapters.write().await;
        *guard = list.clone();
        Ok(list)
    }

    /// Records a probe sample and updates rolling metrics and differential bandwidth rates.
    pub async fn record_probe_sample(
        &self,
        adapter_name: &str,
        sample: Option<f64>,
        curr_rx: u64,
        curr_tx: u64,
        link_speed_mbps: u64,
    ) {
        let now = Instant::now();
        let unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        // 1. Calculate differential bandwidth rates
        let (rx_rate, tx_rate) = {
            let mut hist = self.bandwidth_history.write().await;
            if let Some(prev) = hist.get_mut(adapter_name) {
                let rates = calculate_bandwidth_rates(prev, curr_rx, curr_tx, now);
                prev.rx_bytes = curr_rx;
                prev.tx_bytes = curr_tx;
                prev.timestamp = now;
                rates
            } else {
                hist.insert(
                    adapter_name.to_string(),
                    BandwidthSample {
                        rx_bytes: curr_rx,
                        tx_bytes: curr_tx,
                        timestamp: now,
                    },
                );
                (0, 0)
            }
        };

        // 2. Ingest probe sample into RollingBuffer (N=30)
        let (latency, jitter, loss) = {
            let mut buffers = self.buffers.write().await;
            let buf = buffers
                .entry(adapter_name.to_string())
                .or_insert_with(|| RollingBuffer::new(30));
            buf.push(sample);
            (
                buf.mean_latency(),
                buf.jitter_stddev(),
                buf.packet_loss_pct(),
            )
        };

        // 3. Update latest_metrics
        {
            let mut metrics = self.latest_metrics.write().await;
            metrics.insert(
                adapter_name.to_string(),
                TelemetryMetric {
                    latency_ms: latency,
                    jitter_ms: jitter,
                    packet_loss_pct: loss,
                    bytes_rx_sec: rx_rate,
                    bytes_tx_sec: tx_rate,
                    throughput_mbps: Some(link_speed_mbps as f64),
                    last_updated: Some(unix_ms / 1000),
                },
            );
        }

        // 4. Emit live `telemetry://tick` event to the webview
        let app_handle_opt = self.app_handle.read().await.clone();
        if let Some(handle) = app_handle_opt {
            let payload = TelemetryTickPayload {
                adapter: adapter_name.to_string(),
                latency,
                jitter,
                loss,
                bytes_rx_sec: rx_rate,
                bytes_tx_sec: tx_rate,
                throughput: link_speed_mbps as f64,
                timestamp: unix_ms,
            };

            if let Err(e) = handle.emit("telemetry://tick", &payload) {
                log::debug!("Telemetry tick emit returned with no active listeners: {e}");
            }
        }

        // 5. Feed probe sample outcome to RouteOptimizerEngine
        let is_up = {
            let adapters = self.adapters.read().await;
            adapters
                .iter()
                .find(|a| a.name == adapter_name)
                .map(|a| a.is_up)
                .unwrap_or(sample.is_some())
        };

        if let Some(opt) = crate::engine::RouteOptimizerEngine::global() {
            let adapter_name_owned = adapter_name.to_string();
            let sample_success = sample.is_some();
            tokio::spawn(async move {
                opt.on_probe_sample(&adapter_name_owned, sample_success, is_up)
                    .await;
            });
        }
    }

    /// Starts the background asynchronous probing loop.
    pub fn start_background_loop(engine: Arc<Self>) -> tokio::task::JoinHandle<()> {
        let mut shutdown_rx = engine.shutdown_tx.subscribe();

        tokio::spawn(async move {
            // Initial adapter discovery
            let _ = engine.refresh_adapters().await;

            loop {
                // Adaptive cadence
                let cadence = if engine.is_gaming_session() {
                    Duration::from_millis(1000)
                } else {
                    Duration::from_millis(2000)
                };

                tokio::select! {
                    _ = shutdown_rx.recv() => {
                        log::info!("TelemetryEngine background loop received shutdown signal");
                        break;
                    }
                    _ = tokio::time::sleep(cadence) => {
                        let adapters = engine.get_adapters().await;
                        if adapters.is_empty() {
                            let _ = engine.refresh_adapters().await;
                            continue;
                        }

                        // Concurrently probe all candidate adapters
                        let mut set = tokio::task::JoinSet::new();
                        let target_opt = engine.get_target_probe_endpoint().await;

                        for adapter in adapters {
                            let eng = engine.clone();
                            let target = target_opt;
                            set.spawn(async move {
                                let (sample, curr_rx, curr_tx) =
                                    Self::probe_adapter(&adapter, target).await;
                                eng.record_probe_sample(
                                    &adapter.name,
                                    sample,
                                    curr_rx,
                                    curr_tx,
                                    adapter.link_speed_mbps,
                                )
                                .await;
                            });
                        }

                        while let Some(res) = set.join_next().await {
                            if let Err(e) = res {
                                log::error!("Telemetry probe worker task panicked: {e}");
                            }
                        }
                    }
                }
            }
        })
    }

    /// Executes an isolated probe and counter read for a specific candidate adapter.
    async fn probe_adapter(
        adapter: &AdapterInfo,
        target_opt: Option<SocketAddr>,
    ) -> (Option<f64>, u64, u64) {
        let mut curr_rx = 0u64;
        let mut curr_tx = 0u64;

        #[cfg(target_os = "linux")]
        {
            let rx_path = format!("/sys/class/net/{}/statistics/rx_bytes", adapter.id);
            let tx_path = format!("/sys/class/net/{}/statistics/tx_bytes", adapter.id);
            if let Ok(rx_s) = std::fs::read_to_string(rx_path) {
                curr_rx = rx_s.trim().parse::<u64>().unwrap_or(0);
            }
            if let Ok(tx_s) = std::fs::read_to_string(tx_path) {
                curr_tx = tx_s.trim().parse::<u64>().unwrap_or(0);
            }
        }

        // If the interface is down or has no carrier, record as dropped probe
        if !adapter.is_up {
            return (None, curr_rx, curr_tx);
        }

        // Parse interface index
        let ifindex: u32 = {
            #[cfg(target_os = "linux")]
            {
                let idx_path = format!("/sys/class/net/{}/ifindex", adapter.id);
                std::fs::read_to_string(idx_path)
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(0)
            }
            #[cfg(not(target_os = "linux"))]
            {
                0
            }
        };

        let local_ip = adapter
            .ip_addresses
            .first()
            .and_then(|ip| ip.parse::<IpAddr>().ok());

        let pin_config = InterfacePinConfig {
            ifindex,
            adapter_name: adapter.id.clone(),
            local_ip,
        };

        // Create interface-pinned socket
        let socket_res = create_pinned_udp_socket(&pin_config);
        let sample = match socket_res {
            Ok(socket) => {
                let prober = UdpProber::new(socket, target_opt);
                match prober.execute_probe().await {
                    Ok(rtt) => Some(rtt.as_secs_f64() * 1000.0),
                    Err(e) => {
                        log::debug!("Probe failed on adapter {} to {:?}: {e}", adapter.name, target_opt);
                        None
                    }
                }
            }
            Err(e) => {
                log::debug!("Failed to bind socket on adapter {}: {e}", adapter.name);
                None
            }
        };

        (sample, curr_rx, curr_tx)
    }

    /// Stops the background loop.
    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(());
    }
}
