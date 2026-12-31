//! Background Telemetry Engine & IPC Streaming Coordinator
//!
//! Manages continuous background probing loops, adaptive cadence switching,
//! rolling statistics calculation, and live `telemetry://tick` event streaming to Tauri webviews.

use std::collections::{HashMap, HashSet};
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
    adaptive_probes: AtomicBool,
    shutdown_tx: broadcast::Sender<()>,
    #[cfg(test)]
    test_network_manager: Option<Arc<dyn crate::hal::NetworkManager>>,
}

impl Default for TelemetryEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryEngine {
    /// Creates a new isolated TelemetryEngine instance.
    pub fn new() -> Self {
        let (shutdown_tx, _) = broadcast::channel(1);
        Self {
            app_handle: RwLock::new(None),
            adapters: RwLock::new(Vec::new()),
            buffers: RwLock::new(HashMap::new()),
            bandwidth_history: RwLock::new(HashMap::new()),
            latest_metrics: RwLock::new(HashMap::new()),
            target_probe_endpoint: RwLock::new(None),
            session_active: AtomicBool::new(false),
            adaptive_probes: AtomicBool::new(true),
            shutdown_tx,
            #[cfg(test)]
            test_network_manager: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_network_manager(mgr: Arc<dyn crate::hal::NetworkManager>) -> Self {
        let mut engine = Self::new();
        engine.test_network_manager = Some(mgr);
        engine
    }

    #[cfg(test)]
    fn network_manager(&self) -> Arc<dyn crate::hal::NetworkManager> {
        if let Some(ref mgr) = self.test_network_manager {
            mgr.clone()
        } else {
            get_network_manager()
        }
    }

    #[cfg(not(test))]
    fn network_manager(&self) -> Arc<dyn crate::hal::NetworkManager> {
        get_network_manager()
    }

    /// Obtains reference to the singleton TelemetryEngine, or initializes it if not yet created.
    pub fn get_or_init() -> Arc<Self> {
        GLOBAL_ENGINE.get_or_init(|| Arc::new(Self::new())).clone()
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

    /// Enables or disables adaptive 1.0s high-frequency probing during gaming sessions.
    pub fn set_adaptive_probes(&self, enabled: bool) {
        self.adaptive_probes.store(enabled, Ordering::Release);
    }

    /// Checks whether adaptive high-frequency probing during gaming sessions is enabled.
    pub fn is_adaptive_probes(&self) -> bool {
        self.adaptive_probes.load(Ordering::Acquire)
    }

    /// Returns the effective probe cadence (1000ms only when gaming session and adaptive probes are both active).
    pub fn probe_cadence(&self) -> Duration {
        if self.is_gaming_session() && self.is_adaptive_probes() {
            Duration::from_millis(1000)
        } else {
            Duration::from_millis(2000)
        }
    }

    /// Configures a dynamic target endpoint for targeted game match probing.
    /// If None, probing reverts to the default Anycast DNS resolver (`1.1.1.1:53`).
    pub async fn set_target_probe_endpoint(&self, target: Option<SocketAddr>) {
        let mut guard = self.target_probe_endpoint.write().await;
        *guard = target;
        log::info!(
            "TelemetryEngine dynamic probe target updated to: {:?}",
            target
        );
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

    /// Re-enumerates physical network interfaces via the platform HAL and reconciles stale caches.
    pub async fn refresh_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        let manager = self.network_manager();
        let list = manager.enumerate_adapters().await?;
        let active_names: HashSet<String> = list.iter().map(|a| a.name.clone()).collect();

        {
            let mut metrics = self.latest_metrics.write().await;
            metrics.retain(|name, _| active_names.contains(name));
        }
        {
            let mut buffers = self.buffers.write().await;
            buffers.retain(|name, _| active_names.contains(name));
        }
        {
            let mut hist = self.bandwidth_history.write().await;
            hist.retain(|name, _| active_names.contains(name));
        }
        {
            let mut guard = self.adapters.write().await;
            *guard = list.clone();
        }

        if let Some(opt) = crate::engine::RouteOptimizerEngine::global() {
            opt.reconcile_adapters(&list).await;
        }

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
                let cadence = engine.probe_cadence();

                tokio::select! {
                    _ = shutdown_rx.recv() => {
                        log::info!("TelemetryEngine background loop received shutdown signal");
                        break;
                    }
                    _ = tokio::time::sleep(cadence) => {
                        let adapters = match engine.refresh_adapters().await {
                            Ok(list) => list,
                            Err(e) => {
                                log::debug!("TelemetryEngine periodic adapter refresh failed: {e}");
                                engine.get_adapters().await
                            }
                        };
                        if adapters.is_empty() {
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

                        while !set.is_empty() {
                            tokio::select! {
                                _ = shutdown_rx.recv() => {
                                    log::info!("TelemetryEngine background loop received shutdown signal");
                                    set.abort_all();
                                    return;
                                }
                                res = set.join_next() => {
                                    if let Some(Err(e)) = res {
                                        log::error!("Telemetry probe worker task panicked: {e}");
                                    }
                                }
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
        #[cfg(target_os = "linux")]
        let (ifindex, curr_rx, curr_tx) = {
            let mut rx = 0u64;
            let mut tx = 0u64;
            let rx_path = format!("/sys/class/net/{}/statistics/rx_bytes", adapter.id);
            let tx_path = format!("/sys/class/net/{}/statistics/tx_bytes", adapter.id);
            if let Ok(rx_s) = std::fs::read_to_string(rx_path) {
                rx = rx_s.trim().parse::<u64>().unwrap_or(0);
            }
            if let Ok(tx_s) = std::fs::read_to_string(tx_path) {
                tx = tx_s.trim().parse::<u64>().unwrap_or(0);
            }
            let idx_path = format!("/sys/class/net/{}/ifindex", adapter.id);
            let idx = std::fs::read_to_string(idx_path)
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .unwrap_or(0);
            (idx, rx, tx)
        };

        #[cfg(target_os = "windows")]
        let (ifindex, curr_rx, curr_tx) = query_windows_if_stats(adapter);

        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        let (ifindex, curr_rx, curr_tx) = (0u32, 0u64, 0u64);

        // If the interface is down or has no carrier, record as dropped probe
        if !adapter.is_up {
            return (None, curr_rx, curr_tx);
        }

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

#[cfg(target_os = "windows")]
pub(crate) fn query_windows_if_stats(adapter: &AdapterInfo) -> (u32, u64, u64) {
    use windows::core::PCWSTR;
    use windows::Win32::NetworkManagement::IpHelper::{
        ConvertInterfaceAliasToLuid, ConvertInterfaceLuidToIndex, ConvertInterfaceNameToLuidW,
        GetIfEntry2, MIB_IF_ROW2,
    };
    use windows::Win32::NetworkManagement::Ndis::NET_LUID_LH;

    let mut luid = NET_LUID_LH::default();
    let alias_wide: Vec<u16> = adapter
        .name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut luid_ok =
        unsafe { ConvertInterfaceAliasToLuid(PCWSTR(alias_wide.as_ptr()), &mut luid).is_ok() };

    if !luid_ok && !adapter.id.is_empty() {
        let id_wide: Vec<u16> = adapter
            .id
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        luid_ok =
            unsafe { ConvertInterfaceNameToLuidW(PCWSTR(id_wide.as_ptr()), &mut luid).is_ok() };
    }

    if !luid_ok {
        return (0, 0, 0);
    }

    let mut ifindex = 0u32;
    let idx_res = unsafe { ConvertInterfaceLuidToIndex(&luid, &mut ifindex) };
    if idx_res.is_err() {
        ifindex = 0;
    }

    let mut row = MIB_IF_ROW2 {
        InterfaceLuid: luid,
        ..Default::default()
    };
    let entry_res = unsafe { GetIfEntry2(&mut row) };
    if entry_res.is_ok() {
        if ifindex == 0 {
            ifindex = row.InterfaceIndex;
        }
        (ifindex, row.InOctets, row.OutOctets)
    } else {
        (ifindex, 0, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adaptive_probes_gating_cadence() {
        let engine = TelemetryEngine::new();
        assert!(engine.is_adaptive_probes());
        assert!(!engine.is_gaming_session());
        assert_eq!(engine.probe_cadence(), Duration::from_millis(2000));

        // Gaming session + adaptive probes enabled => 1000ms
        engine.set_gaming_session(true);
        assert_eq!(engine.probe_cadence(), Duration::from_millis(1000));

        // Gaming session + adaptive probes disabled => 2000ms
        engine.set_adaptive_probes(false);
        assert!(!engine.is_adaptive_probes());
        assert_eq!(engine.probe_cadence(), Duration::from_millis(2000));

        // Re-enabled while gaming session active => 1000ms
        engine.set_adaptive_probes(true);
        assert_eq!(engine.probe_cadence(), Duration::from_millis(1000));

        // Idle session + adaptive probes enabled => 2000ms
        engine.set_gaming_session(false);
        assert_eq!(engine.probe_cadence(), Duration::from_millis(2000));
    }

    #[tokio::test]
    async fn test_background_loop_detects_hotplug_and_carrier_changes() {
        use async_trait::async_trait;
        use std::sync::Mutex;

        struct DynamicTestNetworkManager {
            adapters: Mutex<Vec<AdapterInfo>>,
        }

        #[async_trait]
        impl crate::hal::NetworkManager for DynamicTestNetworkManager {
            async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
                Ok(self.adapters.lock().unwrap().clone())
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

        let eth0_up = AdapterInfo {
            id: "eth0".to_string(),
            name: "Ethernet".to_string(),
            display_name: "Ethernet (eth0)".to_string(),
            ip_addresses: vec!["192.168.10.2".to_string()],
            gateway: Some("192.168.10.1".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 1000,
            current_metric: 25,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("192.168.10.2".to_string()),
            is_active: Some(true),
            is_default: Some(true),
        };

        let mgr = Arc::new(DynamicTestNetworkManager {
            adapters: Mutex::new(vec![eth0_up]),
        });
        let te = Arc::new(TelemetryEngine::with_network_manager(mgr.clone()));
        let loop_handle = TelemetryEngine::start_background_loop(te.clone());

        // Wait for initial adapter discovery
        let init_deadline = Instant::now() + Duration::from_secs(1);
        loop {
            let current = te.get_adapters().await;
            if current.len() == 1 && current[0].id == "eth0" && current[0].is_up {
                break;
            }
            assert!(
                Instant::now() < init_deadline,
                "Initial eth0 adapter was not discovered in time: {:?}",
                current
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        // Simulate hotplugging usb0 (is_up=true) and carrier drop on eth0 (is_up=false)
        {
            let mut guard = mgr.adapters.lock().unwrap();
            guard[0].is_up = false;
            guard[0].is_active = Some(false);
            guard.push(AdapterInfo {
                id: "usb0".to_string(),
                name: "USB tethering".to_string(),
                display_name: "USB tethering (usb0)".to_string(),
                ip_addresses: vec!["192.168.42.2".to_string()],
                gateway: Some("192.168.42.1".to_string()),
                is_up: true,
                is_wireless: false,
                link_speed_mbps: 480,
                current_metric: 35,
                adapter_type: Some("Cellular".to_string()),
                ip_address: Some("192.168.42.2".to_string()),
                is_active: Some(true),
                is_default: Some(false),
            });
        }

        // Verify hotplug and carrier transition are reflected within <= 2.5s
        let deadline = Instant::now() + Duration::from_millis(2500);
        loop {
            let current = te.get_adapters().await;
            let eth0_down = current.iter().any(|a| a.id == "eth0" && !a.is_up);
            let usb0_up = current.iter().any(|a| a.id == "usb0" && a.is_up);
            if current.len() == 2 && eth0_down && usb0_up {
                break;
            }
            if Instant::now() >= deadline {
                te.shutdown();
                let _ = loop_handle.await;
                panic!(
                    "Hotplug/carrier change not reflected within 2.5s; adapters={:?}",
                    current
                );
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        te.shutdown();
        let _ = loop_handle.await;
    }
}
