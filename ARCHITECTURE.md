# System Architecture — Nexus Net

---

## 1. High-Level Architecture

Nexus Net employs a layered, decoupled architecture separating the presentation layer from the performance-critical and OS-privileged networking core.

```
┌────────────────────────────────────────────────────────────────────────┐
│                          PRESENTATION LAYER                            │
│           Embedded Webview (HTML5 / CSS Tokens / Vanilla JS)           │
│        • Dashboard HUD              • Gaming Mode / Allowlist          │
│        • Candidate Route Rankings   • Diagnostics & Adapter Center     │
└───────────────────────────────────▲────────────────────────────────────┘
                                    │ IPC (Tauri Commands / Events)
┌───────────────────────────────────▼────────────────────────────────────┐
│                       NEXUS CORE (Rust / Tauri)                        │
│                                                                        │
│   ┌─────────────────────┐  ┌─────────────────────┐  ┌──────────────┐  │
│   │    Probe Engine     │  │   Scoring Engine    │  │ Game Watcher │  │
│   │ (UDP DNS telemetry) │  │ (Objective weights) │  │(Process scan)│  │
│   └──────────┬──────────┘  └──────────┬──────────┘  └───────┬──────┘  │
│              │                        │                     │         │
│   ┌──────────┴──────────┐  ┌──────────┴──────────┐  ┌───────┴──────┐  │
│   │ Diagnostics Engine  │  │   Watchdog Engine   │  │  AppConfig   │  │
│   │ (4-stage pipeline)  │  │ (15m lease / 5s hb) │  │ (JSON store) │  │
│   └──────────┬──────────┘  └──────────┬──────────┘  └───────┬──────┘  │
│              │                        │                     │         │
│              ▼                        ▼                     ▼         │
│   ┌────────────────────────────────────────────────────────────────┐  │
│   │              OS Hardware Abstraction Layer (HAL)               │  │
│   │        trait NetworkManager    │    trait FirewallManager      │  │
│   │        trait ProcessWatcher    │    trait AdapterTuner         │  │
│   └───────────────────────────────┬────────────────────────────────┘  │
└───────────────────────────────────┼────────────────────────────────────┘
                                    │ Native OS System Calls
                   ┌────────────────┴────────────────┐
                   ▼                                 ▼
┌──────────────────────────────────────┐ ┌───────────────────────────────┐
│           LINUX PLATFORM             │ │       WINDOWS PLATFORM        │
│ • Netlink (rtnetlink)                │ │ • Win32 IP Helper (IPHLPAPI)  │
│ • nftables (transient ruleset)       │ │ • Windows Filtering Platform  │
│ • /proc process & UID tracking       │ │ • Toolhelp32 snapshot         │
│ • sysfs, ip link & iw                │ │ • NetAdapter PowerShell       │
└──────────────────────────────────────┘ └───────────────────────────────┘
```

---

## 2. Core Subsystems

### 2.1. Probe & Telemetry Engine
* **Purpose:** Continuously monitor real round-trip time (RTT), latency jitter, and packet loss across every candidate interface without causing link congestion.
* **Mechanism:**
  * Uses unprivileged UDP Echo / DNS query probes (to public low-latency endpoints: Cloudflare `1.1.1.1`, Google `8.8.8.8`, and major gaming datacenters) and raw ICMP when permissions permit.
  * Measures rolling sample window ($N = 30$ samples) to compute:
    * **Latency:** Mean RTT in milliseconds.
    * **Jitter:** Standard deviation of RTT ($\sigma = \sqrt{\frac{1}{N}\sum(x_i - \bar{x})^2}$).
    * **Loss Rate:** Ratio of timed-out packets to total packets sent ($L = \frac{Loss}{Total} \times 100\%$).

### 2.2. Decision & Scoring Engine
* **Purpose:** Convert raw telemetry into a normalized score ($0 - 100$) for each available network connection based on the user's selected optimization goal.
* **Scoring Formulas:**
  * **Latency Score ($S_{lat}$):**
    $$S_{lat} = \max(0, 100 - (2 \times \text{RTT}) - (3 \times \text{Jitter}) - (30 \times \text{Loss}))$$
  * **Stability Score ($S_{stab}$):**
    $$S_{stab} = \max(0, 100 - (10 \times \text{Jitter}) - (40 \times \text{Loss}))$$
  * **Throughput Score ($S_{tp}$):**
    $$S_{tp} = \min(100, \frac{\text{Capacity Mbps}}{10})$$
  * **Composite Objectives:**
    * *Lowest Latency Goal:* $\text{Score} = S_{lat}$
    * *Balanced Gaming Goal:* $\text{Score} = (0.55 \times S_{lat}) + (0.30 \times S_{stab}) + (0.15 \times S_{tp})$
    * *Maximum Throughput Goal:* $\text{Score} = S_{tp}$
    * *Maximum Stability Goal:* $\text{Score} = S_{stab}$

### 2.3. Route Metric Controller
* Rather than intercepting and rerouting individual IP packets at the user level (which adds latency), Nexus Net manipulates **Interface Routing Metrics** on the host.
* By assigning a lower routing metric (higher priority) to the preferred interface (e.g. Metric 5 for 5 GHz Wi-Fi vs Metric 25 for Ethernet), the OS kernel automatically routes all default internet and game traffic through the winning adapter.

### 2.4. Gaming Lockdown (Firewall Controller)
* **Linux Implementation (`nftables`):**
  Creates a transient table with priority `-150`:
  ```nft
  table inet nexus_lockdown {
      chain egress_filter {
          type filter hook output priority -150; policy drop;
          # Allow loopback & local DNS
          oif "lo" accept
          udp dport 53 accept
          # Allow verified game cgroup or socket owners
          meta skuid $ALLOWED_UID accept
          # Allow established traffic
          ct state established,related accept
      }
  }
  ```
* **Windows Implementation (WFP):**
  Uses the Windows Filtering Platform (WFP) with an ephemeral sublayer:
  * Adds an outbound filter at `FWPM_LAYER_ALE_AUTH_CONNECT_V4`.
  * Blocks all connections by default *except* where `FWPM_CONDITION_ALE_APP_ID` matches the path of allowlisted executables (e.g., `valorant.exe`, `Discord.exe`).
  * Bound to a dynamic session (`FWPM_SESSION_FLAG_DYNAMIC`), ensuring that if Nexus Net exits, the OS immediately releases all firewall blocks.

### 2.5. Process & Game Watcher (`engine/process_watcher.rs`)
* Periodically inspects running system processes via `ProcessWatcher` (`/proc/<pid>/{comm,cmdline,exe}` on Linux, `CreateToolhelp32Snapshot` on Windows) against known game executables (*VALORANT*, *Counter-Strike 2*, *Apex Legends*, *Fortnite*, *Overwatch 2*) and custom user titles.
* Emits `game://detected` push events when a newly launched game is detected and resolves UI allowlist categories (*Game launcher*, *Voice chat*, *Anti-cheat / helper*) to real running executables.

### 2.6. Diagnostics Engine (`engine/diagnostics.rs`) & Persistence (`AppConfig`)
* Executes a 4-stage pipeline (`run_diagnostics`): (1) link/gateway validation, (2) unprivileged UDP DNS probe reachability and loss measurement, (3) hop-by-hop path / bufferbloat inspection (`mtr` / `ping` / probe delta), and (4) interface throughput verification.
* Persists user preferences, custom games, allowlists, and imported JSON profiles (`SavedProfile`) via `AppConfig` under `NEXUS_NET_CONFIG_DIR` or platform config directory (`$XDG_CONFIG_HOME/nexus-net` / `%APPDATA%\nexus-net`).

---

## 3. Hardware Abstraction Layer (HAL) Trait Definitions

To ensure complete cross-platform portability between Linux and Windows, all platform-specific logic is implemented behind Rust traits:

```rust
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkAdapter {
    pub id: String,
    pub name: String,
    pub ip_addresses: Vec<String>,
    pub gateway: Option<String>,
    pub is_up: bool,
    pub is_wireless: bool,
    pub current_metric: u32,
    pub link_speed_mbps: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryReading {
    pub latency_ms: f64,
    pub jitter_ms: f64,
    pub packet_loss_pct: f64,
}

/// Abstract contract for managing network interfaces and routing
#[async_trait]
pub trait NetworkManager: Send + Sync {
    async fn enumerate_adapters(&self) -> Result<Vec<AdapterInfo>, String>;
    async fn set_interface_metric(&self, adapter_name: &str, metric: u32) -> Result<(), String>;
    async fn restore_default_metrics(&self) -> Result<(), String>;
}

/// Abstract contract for strict Gaming Lockdown firewall enforcement
#[async_trait]
pub trait FirewallManager: Send + Sync {
    async fn apply_lockdown(
        &self,
        preferred_adapter: Option<&str>,
        allowed_executables: &[String],
    ) -> Result<u32, String>;
    async fn flush_lockdown(&self) -> Result<u32, String>;
    async fn is_lockdown_active(&self) -> bool;
    async fn get_blocked_interfaces(&self) -> Vec<String>;
    async fn enable_lockdown(&self, allowed_executables: &[String]) -> Result<(), String>;
    async fn disable_lockdown(&self) -> Result<u32, String>;
    async fn emergency_flush(&self) -> Result<u32, String>;
}

/// Abstract contract for observing running game processes
#[async_trait]
pub trait ProcessWatcher: Send + Sync {
    async fn list_running_processes(&self) -> Result<Vec<RunningProcess>, String>;
    async fn scan_running_games(
        &self,
        known_executables: &[String],
    ) -> Result<Vec<RunningProcess>, String>;
}

/// Abstract contract for querying and applying adapter properties
#[async_trait]
pub trait AdapterTuner: Send + Sync {
    async fn get_advanced_properties(
        &self,
        adapter_id: &str,
    ) -> Result<Vec<AdapterProperty>, String>;
    async fn set_property(&self, adapter_id: &str, key: &str, value: &str) -> Result<(), String>;
    async fn reset_properties(&self, adapter_id: &str) -> Result<(), String>;
}
```

---

## 4. IPC Command Surface & Session Runtime Flow

The Tauri v2 backend exposes 20 strongly-typed IPC commands (`get_network_adapters`, `refresh_network_adapters`, `get_live_metrics`, `evaluate_optimal_route`, `apply_preferred_route`, `set_auto_routing`, `set_gaming_lockdown`, `get_lockdown_status`, `emergency_unlock`, `pulse_heartbeat`, `get_adapter_properties`, `set_adapter_property`, `reset_adapter_properties`, `run_diagnostics`, `scan_running_processes`, `load_app_config`, `save_app_config`, `list_saved_profiles`, `import_profile_json`, `delete_saved_profile`) and emits 4 push events (`telemetry://tick`, `route://auto-switched`, `game://detected`, `watchdog://tripped`).

```mermaid
sequenceDiagram
    autonumber
    actor User
    participant UI as Frontend (Webview)
    participant Core as Tauri Core Engine
    participant Watchdog as Watchdog Timer
    participant HAL as OS HAL (WFP/nftables)

    User->>UI: Selects "VALORANT" & clicks START SESSION
    UI->>Core: invoke('evaluate_optimal_route', { goal })
    Core->>HAL: enumerate_adapters() / scan_running_processes()
    Core->>HAL: set_interface_metric(best_adapter, 5)
    
    opt Gaming Lockdown Active
        UI->>Core: invoke('set_gaming_lockdown', { enabled: true, allowed_executables, timeout_minutes })
        Core->>HAL: apply_lockdown(preferred_adapter, resolved_allowed)
        Core->>Watchdog: arm(lease_seconds)
    end
    
    loop Every 2 Seconds (1s when active gaming session + adaptiveProbes)
        Core-->>UI: emit('telemetry://tick', live_metrics)
    end

    loop Every 5 Seconds (while Gaming Lockdown is active)
        UI->>Core: invoke('pulse_heartbeat')
        Core->>Watchdog: refresh heartbeat lease
    end
    
    User->>UI: Clicks END SESSION (or emergency_unlock)
    UI->>Core: invoke('set_gaming_lockdown', { enabled: false })
    Core->>Watchdog: disarm()
    Core->>HAL: flush_lockdown()
    Core->>HAL: restore_default_metrics()
```
