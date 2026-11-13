# Nexus Net — Comprehensive Mock Data Inventory & Priority Audit

> **Generated:** 2026-11-06  
> **Scope:** Recursive codebase audit across backend (`src-tauri`), frontend (`src-ui`), prototype mockup (`NexusNet_RouteOptimizer.html`), shared integration tests (`tests/`), backend test suite (`src-tauri/tests/`), and automation scripts (`scripts/`).

---

## 1. Executive Summary & Priority Classification

Nexus Net currently relies on simulated and mock data across four architectural tiers:
1. **Frontend browser preview mode** when executing outside Tauri's webview.
2. **Backend engine fallbacks** when running unprivileged or without active physical network interfaces.
3. **Hardware Abstraction Layer (HAL) test doubles** for deterministic cross-platform CI testing without touching host firewall or routing tables.
4. **Adversarial stress-testing harnesses** and standalone HTML prototype demos.

### Priority Ranking Criteria

| Priority Level | Category | Description | Production Impact |
|---|---|---|---|
| **Priority 1: Critical** | **Runtime & IPC Fallback Mock Data** | Executable in live user environments. Returned by Tauri IPC commands or browser IPC fallback when live telemetry or physical adapters are unavailable. | **High**: Directly visible to end users; must be replaced by live probing and OS netlink APIs before shipping production build. |
| **Priority 2: High** | **Architectural HAL Test Doubles & Core Model Mocks** | Trait implementations (`MockNetworkManager`, `MockFirewallManager`) and model factory methods (`AdapterInfo::mock_adapters()`, `TelemetryMetric::mock_metrics()`). | **Medium-High**: Serves as baseline test fixtures and backend fallback source; governs system behavior in unprivileged container/sandbox runs. |
| **Priority 3: Medium** | **UI Preset Catalogs & Standalone Prototype Mockups** | Static game libraries, community profiles, hardware tuning options, and standalone single-file prototype (`NexusNet_RouteOptimizer.html`). | **Medium**: Drives UI rendering and demonstration flows; requires database/cloud integration for real dynamic content. |
| **Priority 4: Low** | **Test Harnesses, Fuzzing Vectors & Adversarial Fixtures** | Synthetic DOM mocks, virtual SVG paths, loopback DNS responders, and stress test generators in automated test suites. | **Low**: Isolated strictly to unit/integration/stress test execution; no production runtime footprint. |

---

## 2. Priority 1 (Critical): Runtime & IPC Fallback Mock Data

These mock data sources operate inside active application code paths. When running without root/admin privileges, inside headless CI, or in a web browser, the application falls back directly to these datasets.

---

### 1. Dual-Mode IPC Bridge Browser Mock
- **Location:** [`src-ui/js/ipc.js`](file:///home/maya/nexius/src-ui/js/ipc.js#L84-L287) (Lines 84–287)
- **Functions:** `mockInvoke(command, args)` (Lines 84–252), `mockListen(event, callback)` (Lines 257–287)
- **Which Mock Data:**
  - **`get_network_adapters` (Lines 91–139):** Returns 3 simulated network adapters:
    - `eth0` ("Ethernet"): Intel I225-V, IP `192.168.1.150`, Gateway `192.168.1.1`, Speed `1000 Mbps`, Metric `25`.
    - `wlan0` ("Wi-Fi"): Intel Wi-Fi 6E AX211, IP `192.168.1.151`, Gateway `192.168.1.1`, Speed `512 Mbps`, Metric `10`, Default `true`.
    - `usb0` ("USB tethering"): Remote NDIS Device, IP `192.168.42.129`, Gateway `192.168.42.1`, Speed `312 Mbps`, Metric `35`.
  - **`get_live_metrics` (Lines 140–146):** Hardcoded telemetry snapshot:
    - `Wi-Fi`: RTT `9.2 ms`, Jitter `1.1 ms`, Loss `0.0%`, Rx `67,108,864 B/s`, Tx `19,398,656 B/s`, Throughput `512 Mbps`.
    - `Ethernet`: RTT `21.0 ms`, Jitter `2.4 ms`, Loss `0.0%`, Rx/Tx `131,072,000 B/s`, Throughput `1000 Mbps`.
    - `USB tethering`: RTT `28.0 ms`, Jitter `4.8 ms`, Loss `0.0%`, Rx `40,894,464 B/s`, Tx `12,582,912 B/s`, Throughput `312 Mbps`.
  - **`evaluate_optimal_route` (Lines 147–207):** Hardcoded scoring candidate array and mock ranking engine for latency, balanced, throughput, and stability goals.
  - **`apply_preferred_route` (Lines 209–219):** Simulated routing response returning `metric_assigned: 5`.
  - **`set_gaming_lockdown` (Lines 221–237):** Returns mock lockdown state (`blocked_app_count_estimate: 12`, `firewall_rules_count: 4`, lease timer calculation).
  - **`emergency_unlock` (Lines 239–247):** Returns simulated reset state (`rules_flushed: 4`, `metrics_restored: true`).
  - **`mockListen('telemetry://tick')` (Lines 257–287):** Timer loop (1500 ms) generating randomized fluctuating RTT (`baseLat ± 0.8ms`), jitter, and periodic synthetic packet loss.
  - **Window Controls (Lines 55, 65, 75):** Mock titlebar button debug handlers (`minimize`, `toggleMaximize`, `close`).
- **Production Replacement:** Hook into live Tauri IPC bindings (`window.__TAURI__.core.invoke` and `window.__TAURI__.event.listen`).

---

### 2. Backend Command Fallback: Network Adapters
- **Location:** [`src-tauri/src/commands/adapters.rs`](file:///home/maya/nexius/src-tauri/src/commands/adapters.rs#L6-L20) (Lines 6–20)
- **Function:** `get_network_adapters()`
- **Which Mock Data:**
  - If `TelemetryEngine::global().get_adapters()` is empty and `HAL::enumerate_adapters()` yields no devices, line 18 explicitly executes:
    ```rust
    Ok(AdapterInfo::mock_adapters())
    ```
- **Production Replacement:** Return empty array or specific error message (`NoAdaptersFound`) rather than substituting mock hardware data in production.

---

### 3. Backend Command Fallback: Live Telemetry Metrics
- **Location:** [`src-tauri/src/commands/telemetry.rs`](file:///home/maya/nexius/src-tauri/src/commands/telemetry.rs#L6-L14) (Lines 6–14)
- **Function:** `get_live_metrics()`
- **Which Mock Data:**
  - If `TelemetryEngine::global().get_live_metrics()` is empty or uninitialized, line 13 returns:
    ```rust
    Ok(TelemetryMetric::mock_metrics())
    ```
- **Production Replacement:** Await first probe batch completion from `UdpProber` before resolving, or return empty map with status indicator.

---

### 4. Backend Command Fallback: Route Optimizer
- **Location:** [`src-tauri/src/commands/routes.rs`](file:///home/maya/nexius/src-tauri/src/commands/routes.rs#L37-L128) (Lines 37–128)
- **Function:** `evaluate_optimal_route()`
- **Which Mock Data:**
  - Fallback array of mock candidates when telemetry engine metrics are absent:
    - `Wi-Fi`: RTT `9.2`, Jitter `1.1`, Loss `0.0`, Speed `512`, LatencyScore `96`, StabilityScore `98`, ThroughputScore `51`.
    - `Ethernet`: RTT `21.0`, Jitter `2.4`, Loss `0.0`, Speed `1000`, LatencyScore `75`, StabilityScore `90`, ThroughputScore `100`.
    - `USB tethering`: RTT `28.0`, Jitter `4.8`, Loss `0.0`, Speed `312`, LatencyScore `62`, StabilityScore `76`, ThroughputScore `31`.
- **Production Replacement:** Perform real mathematical calculation against live adapter rolling buffers.

---

### 5. Telemetry Engine Initial Singleton State
- **Location:** [`src-tauri/src/engine/telemetry.rs`](file:///home/maya/nexius/src-tauri/src/engine/telemetry.rs#L46-L61) (Lines 46–61)
- **Field:** `TelemetryEngine::latest_metrics`
- **Which Mock Data:**
  - Line 55 seeds the initial memory buffer with `TelemetryMetric::mock_metrics()`:
    ```rust
    latest_metrics: RwLock::new(TelemetryMetric::mock_metrics())
    ```
- **Production Replacement:** Initialize with an empty `HashMap::new()` until background probe tasks deliver initial RTT samples.

---

### 6. Linux & Windows HAL Platform Fallbacks
- **Locations:**
  - [`src-tauri/src/hal/linux.rs`](file:///home/maya/nexius/src-tauri/src/hal/linux.rs#L173-L206) (Lines 173–206, 349–354)
  - [`src-tauri/src/hal/windows.rs`](file:///home/maya/nexius/src-tauri/src/hal/windows.rs#L39-L52) (Lines 39–52)
  - [`src-tauri/src/hal/mod.rs`](file:///home/maya/nexius/src-tauri/src/hal/mod.rs#L24-L26) (Lines 24–26, 104, 182)
- **Which Mock Data:**
  - `linux.rs` contains `populate_mock_baseline()`: when `rtnetlink` socket creation fails or 0 physical interfaces are discovered (e.g. containers), it populates interface indices and routing tables from `AdapterInfo::mock_adapters()`.
  - `windows.rs` lines 40–51: `enumerate_adapters()` fills the adapter cache directly from `AdapterInfo::mock_adapters()`.
  - `hal/mod.rs` lines 24–26: Currently aliases `MockFirewallManager` directly as `LinuxFirewallManager` and `WindowsFirewallManager`.
- **Production Replacement:** Integrate actual netlink route sockets on Linux and Win32 `GetAdaptersAddresses` / Windows Filtering Platform (WFP) sessions.

---

### 7. UI Reactive Initial State Store
- **Location:** [`src-ui/js/state.js`](file:///home/maya/nexius/src-ui/js/state.js#L5-L70) (Lines 5–70)
- **Object:** `state`
- **Which Mock Data:**
  - `networkData`: Initial latency, jitter, loss numbers for `'Wi-Fi'`, `'Ethernet'`, `'USB tethering'` (Lines 21–25).
  - `throughputMap`: Capacities `512`, `1000`, `312` Mbps (Lines 26–30).
  - `allowedApps`: Default allowlist `['Selected game', 'Game launcher', 'Voice chat']` (Line 33).
  - `appRoutes`: Hardcoded per-app interface bindings (Lines 34–39).
  - `adapterSettings`: Default driver presets (Lines 42–50).
  - `communityInstalled`: `['VALORANT Low-Latency']` (Line 64).
  - `logs`: Two pre-populated audit log entries (Lines 66–69).
- **Production Replacement:** Query Tauri backend upon startup via `invoke('get_network_adapters')` and read user preferences from local storage or config file.

---

## 3. Priority 2 (High): Architectural HAL Test Doubles & Core Data Models

These datasets form the structural backbone of backend test isolation and fallback data synthesis.

---

### 1. Adapter Model Static Mock Factory
- **Location:** [`src-tauri/src/models/adapter.rs`](file:///home/maya/nexius/src-tauri/src/models/adapter.rs#L31-L81) (Lines 31–81)
- **Method:** `AdapterInfo::mock_adapters() -> Vec<AdapterInfo>`
- **Which Mock Data:**
  - Vector containing 3 structured `AdapterInfo` items:
    1. `eth0` ("Ethernet"): 1 Gbps, metric 25, IP `192.168.1.150`, gateway `192.168.1.1`.
    2. `wlan0` ("Wi-Fi"): 512 Mbps, metric 10, IP `192.168.1.151`, gateway `192.168.1.1`.
    3. `usb0` ("USB tethering"): 312 Mbps, metric 35, IP `192.168.42.129`, gateway `192.168.42.1`.
- **Production Usage:** Used as default payload for tests and fallback in `hal/linux.rs`, `hal/windows.rs`, and `commands/adapters.rs`.

---

### 2. Telemetry Model Static Mock Factory
- **Location:** [`src-tauri/src/models/telemetry.rs`](file:///home/maya/nexius/src-tauri/src/models/telemetry.rs#L31-L72) (Lines 31–72)
- **Method:** `TelemetryMetric::mock_metrics() -> HashMap<String, TelemetryMetric>`
- **Which Mock Data:**
  - Hash map containing 3 `TelemetryMetric` entries:
    - `"Wi-Fi"`: latency `9.2`, jitter `1.1`, loss `0.0`, rx `67,108,864`, tx `19,398,656`, throughput `512.0`, timestamp `1793235600`.
    - `"Ethernet"`: latency `21.0`, jitter `2.4`, loss `0.0`, rx/tx `131,072,000`, throughput `1000.0`, timestamp `1793235600`.
    - `"USB tethering"`: latency `28.0`, jitter `4.8`, loss `0.0`, rx `40,894,464`, tx `12,582,912`, throughput `312.0`, timestamp `1793235600`.

---

### 3. Backend Hardware Abstraction Layer Mock
- **Location:** [`src-tauri/src/hal/mock.rs`](file:///home/maya/nexius/src-tauri/src/hal/mock.rs#L1-L248) (Lines 1–248)
- **Structs:**
  - `MockNetworkManager` (Lines 11–135):
    - In-memory `Mutex<Vec<AdapterInfo>>` initialized with 3 default adapters.
    - In-memory metric assignment tracker and baseline dictionary.
    - Atomic fault injection switch (`should_fail`).
  - `MockFirewallManager` (Lines 137–248):
    - State flags: `is_active`, `rules_count`, `blocked_interfaces`, `allowed_executables`.
    - Rule handle registry (`Mutex<HashMap<String, u32>>`).
    - Call invocation counters (`enable_calls`, `disable_calls`, `emergency_flush_calls`).
    - Simulated rule counter logic (base 4 rules + adapter block rules + allowed executables).

---

### 4. Shared Integration Test Subsystems & Test Doubles
- **Location:** [`tests/test_helpers.rs`](file:///home/maya/nexius/tests/test_helpers.rs#L644-L855) (Lines 644–855)
- **Structs:**
  - `MockNetworkManager` (Lines 662–745): Test double implementing `NetworkManager` trait with baseline metric restoration.
  - `MockFirewallManager` (Lines 747–816): Test double tracking rule lifecycles, active state, and emergency flush counts.
  - `TestHarness` (Lines 822–855): Test environment harness binding mock network manager, mock firewall manager, rolling probe buffers (30 slots each for Ethernet, Wi-Fi, USB Tethering), and watchdog state machine.

---

## 4. Priority 3 (Medium): UI Preset Catalogs & Standalone Prototype Mockups

These datasets support UI presentation, application catalogs, and interactive previewing without requiring an external database.

---

### 1. Standalone Single-File Prototype Mockup
- **Location:** [`NexusNet_RouteOptimizer.html`](file:///home/maya/nexius/NexusNet_RouteOptimizer.html#L130-L263) (Lines 130–263)
- **Scope:** Standalone zero-dependency HTML/CSS/JS prototype.
- **Which Mock Data:**
  - `state` (Line 133): In-memory session state, default game selections, and preset app routes.
  - `networkData` (Line 134): Simulated metrics: Wi-Fi (`9ms, 1.2ms, 0%`), Ethernet (`21ms, 2.4ms, 0%`), USB (`28ms, 4.8ms, 0%`).
  - `defaultGames` (Lines 162–168): Catalog of 5 preset titles (VALORANT, Counter-Strike 2, Apex Legends, Fortnite, Overwatch 2).
  - `profileDetails` (Lines 169–174): Metadata for Competitive, Balanced, Download, and Custom profiles.
  - `adapterOptions` & `adapterMeta` (Lines 182–183): Synthetic hardware driver controls (transmit power, band, roaming aggressiveness).
  - `routeThroughput` (Line 184): Static capacities (Wi-Fi: 512, Ethernet: 1000, USB: 312 Mbps).
  - `communityProfiles` (Line 219): Mock user-submitted profiles with simulated publisher, version, and verified status.
  - `diagnosticsHtml` (Line 217, Line 244): Simulated diagnostic probe readings (`Ethernet: 940 Mbps`, `Wi-Fi: 512 Mbps`).

---

### 2. Frontend Screen Controllers & Catalogs
- **Game Library:** [`src-ui/js/screens/games.js`](file:///home/maya/nexius/src-ui/js/screens/games.js#L7-L13) (Lines 7–13)
  - `defaultGames`: Array of 5 predefined games (`VALORANT`, `Counter-Strike 2`, `Apex Legends`, `Fortnite`, `Overwatch 2`).
- **Community Profiles:** [`src-ui/js/screens/community.js`](file:///home/maya/nexius/src-ui/js/screens/community.js#L7-L29) (Lines 7–29)
  - `communityProfiles`: Mock submissions (`VALORANT Low-Latency`, `Counter-Strike Stable Route`, `Apex Connection Basics`).
- **Profile Presets:** [`src-ui/js/screens/profiles.js`](file:///home/maya/nexius/src-ui/js/screens/profiles.js#L7-L27) (Lines 7–27)
  - `profileDetails`: Preset rules for `Competitive`, `Balanced`, `Download`, and `Custom`.
- **Adapter Center Controls:** [`src-ui/js/screens/adapterCenter.js`](file:///home/maya/nexius/src-ui/js/screens/adapterCenter.js#L7-L23) (Lines 7–23)
  - `adapterOptions` & `adapterMeta`: Mock driver property dropdowns (`transmit`, `powerSaving`, `band`, `roaming`, `channelWidth`, `wirelessMode`).
- **Settings Registry:** [`src-ui/js/screens/settings.js`](file:///home/maya/nexius/src-ui/js/screens/settings.js#L5-L12) (Lines 5–12)
  - `settingItems`: Default configuration options (`autoDetect`, `localAI`, `startup`, `adaptiveProbes`, `anonymize`, `notifications`).

---

## 5. Priority 4 (Low): Test Harnesses, Fuzzing Vectors & Adversarial Fixtures

These mock structures exist solely within automated test suites and validation scripts.

---

### 1. Adversarial DOM & Browser Environment Mocks
- **Location:** [`tests/test_ui_adversarial.mjs`](file:///home/maya/nexius/tests/test_ui_adversarial.mjs#L91-L362) (Lines 91–125, 340–362)
- **Which Mock Data:**
  - `MockDOMElement`: Minimal simulated DOM node implementation (supports `classList`, `setAttribute`, `addEventListener`, `querySelector`, and inner HTML).
  - `documentMock`: Mock global `document` and `window` objects allowing Node.js to evaluate `src-ui/index.html` without a browser.

---

### 2. Frontend Chart & IPC Adversarial Test Fixtures
- **Location:** [`tests/test_frontend_adversarial.mjs`](file:///home/maya/nexius/tests/test_frontend_adversarial.mjs#L24-L300) (Lines 24–45, 95–105, 238–251)
- **Which Mock Data:**
  - `mockSvg`: Simulated SVG DOM element capturing polyline string paths and coordinate viewports.
  - Non-finite and erratic test feeds: synthetic arrays containing `NaN`, `Infinity`, `-Infinity`, negative numbers, and `Number.MAX_SAFE_INTEGER`.
  - 1,000 concurrent mock IPC invocation stress loops.

---

### 3. Backend Loopback Mock DNS Prober Server
- **Location:** [`src-tauri/src/engine/prober.rs`](file:///home/maya/nexius/src-tauri/src/engine/prober.rs#L278-L300) (Lines 278–300)
- **Which Mock Data:**
  - `test_mock_prober_execution_loopback()`: Spawns a local UDP socket on `127.0.0.1:0` that mirrors 48-byte DNS query packets with the QR bit flipped to simulate live DNS root server responses.

---

### 4. IPC Serialization & Deserialization Tests
- **Location:** [`src-tauri/tests/m5_ipc_serde_tests.rs`](file:///home/maya/nexius/src-tauri/tests/m5_ipc_serde_tests.rs#L29-L90) (Lines 29–90)
- **Which Mock Data:**
  - Invokes `AdapterInfo::mock_adapters()` and `TelemetryMetric::mock_metrics()` to test JSON roundtrips against schemas defined in `PROTOCOL.md`.

---

### 5. Backend Stress & Adversarial Test Suites
- **Locations:**
  - [`src-tauri/tests/adversarial_m2_empirical_tests.rs`](file:///home/maya/nexius/src-tauri/tests/adversarial_m2_empirical_tests.rs#L1-L200)
  - [`src-tauri/tests/adversarial_m3_challenger_tests.rs`](file:///home/maya/nexius/src-tauri/tests/adversarial_m3_challenger_tests.rs#L82-L105, L397-L416)
  - [`src-tauri/tests/adversarial_m3_daemon_tests.rs`](file:///home/maya/nexius/src-tauri/tests/adversarial_m3_daemon_tests.rs#L1-L150)
  - [`src-tauri/tests/adversarial_m4_firewall_tests.rs`](file:///home/maya/nexius/src-tauri/tests/adversarial_m4_firewall_tests.rs#L345-L380)
  - [`src-tauri/tests/m2_telemetry_hal_tests.rs`](file:///home/maya/nexius/src-tauri/tests/m2_telemetry_hal_tests.rs#L1-L100)
  - [`src-tauri/tests/m4_challenger_firewall_stress_tests.rs`](file:///home/maya/nexius/src-tauri/tests/m4_challenger_firewall_stress_tests.rs#L430-L465)
  - [`src-tauri/tests/m4_it2_challenger_firewall_tests.rs`](file:///home/maya/nexius/src-tauri/tests/m4_it2_challenger_firewall_tests.rs#L35-L187)
  - [`src-tauri/tests/m4_challenger_watchdog_stress_tests.rs`](file:///home/maya/nexius/src-tauri/tests/m4_challenger_watchdog_stress_tests.rs#L1-L120)
  - [`src-tauri/tests/m4_it2_challenger_watchdog_rapid_transitions_tests.rs`](file:///home/maya/nexius/src-tauri/tests/m4_it2_challenger_watchdog_rapid_transitions_tests.rs#L1-L100)
- **Which Mock Data:**
  - Instantiates `MockNetworkManager` and `MockFirewallManager` to verify fault injection, concurrency locking, and atomic rule counting without touching system configuration.

---

### 6. Tiered Integration & Boundary Tests
- **Locations:**
  - [`tests/tier1_feature_tests.rs`](file:///home/maya/nexius/tests/tier1_feature_tests.rs#L164-L195, L1655-L1705)
  - [`tests/tier2_boundary_tests.rs`](file:///home/maya/nexius/tests/tier2_boundary_tests.rs#L112-L115, L1498-L1550)
  - [`tests/tier3_combination_tests.rs`](file:///home/maya/nexius/tests/tier3_combination_tests.rs#L406-L425)
  - [`tests/tier4_workload_tests.rs`](file:///home/maya/nexius/tests/tier4_workload_tests.rs#L1-L150)
  - [`tests/e2e_harness.rs`](file:///home/maya/nexius/tests/e2e_harness.rs#L108-L120)
- **Which Mock Data:**
  - Mock browser response strings (`mock_resp`), `mock_tick` events, `mock_invoke` functions, and synthetic workload generators.

---

### 7. Verification Shell & PowerShell Scripts
- **Locations:**
  - [`scripts/verify_subsystems.sh`](file:///home/maya/nexius/scripts/verify_subsystems.sh#L182-L190, L354-L370) (Lines 182–190, 354–370)
  - [`scripts/verify_subsystems.ps1`](file:///home/maya/nexius/scripts/verify_subsystems.ps1#L8, L220-L245) (Lines 8, 220–245)
- **Which Mock Data:**
  - Hardcoded array of 30 probe latency samples (`12.0` to `25.0 ms`).
  - Simulated heartbeat watchdog loop withholding 3 pulses (15s) to test emergency firewall rule teardown.

---

## 6. Master Mock Data Cross-Reference Table

| # | Priority | File Path | Line Range | Mock Identifier | Mock Entities / Description |
|---|---|---|---|---|---|
| 1 | **Priority 1 (Critical)** | `src-ui/js/ipc.js` | 84–252 | `mockInvoke` | 3 mock adapters, 3 telemetry metrics, route rankings, lockdown, unlock |
| 2 | **Priority 1 (Critical)** | `src-ui/js/ipc.js` | 257–287 | `mockListen` | `telemetry://tick` streaming interval (1500ms jittered generator) |
| 3 | **Priority 1 (Critical)** | `src-tauri/src/commands/adapters.rs` | 18 | `get_network_adapters` | Fallback return `AdapterInfo::mock_adapters()` on empty discovery |
| 4 | **Priority 1 (Critical)** | `src-tauri/src/commands/telemetry.rs` | 13 | `get_live_metrics` | Fallback return `TelemetryMetric::mock_metrics()` on empty metrics |
| 5 | **Priority 1 (Critical)** | `src-tauri/src/commands/routes.rs` | 37–128 | `evaluate_optimal_route` | Fallback candidate array (`Wi-Fi`, `Ethernet`, `USB`) with fixed scores |
| 6 | **Priority 1 (Critical)** | `src-tauri/src/engine/telemetry.rs` | 55 | `TelemetryEngine::get_or_init` | Initial singleton state seeded with `TelemetryMetric::mock_metrics()` |
| 7 | **Priority 1 (Critical)** | `src-tauri/src/hal/linux.rs` | 173–206, 351 | `LinuxNetworkManager` | Netlink failure/unprivileged container fallback to `mock_adapters()` |
| 8 | **Priority 1 (Critical)** | `src-tauri/src/hal/windows.rs` | 40–51 | `WindowsNetworkManager` | Adapter enumeration returns `AdapterInfo::mock_adapters()` |
| 9 | **Priority 1 (Critical)** | `src-tauri/src/hal/mod.rs` | 24–26, 104, 182 | `hal::mod` | Re-exports `MockFirewallManager` as Linux/Windows firewall managers |
| 10 | **Priority 1 (Critical)** | `src-ui/js/state.js` | 21–69 | `state` | Initial `networkData`, `throughputMap`, `allowedApps`, `appRoutes`, `logs` |
| 11 | **Priority 2 (High)** | `src-tauri/src/models/adapter.rs` | 32–80 | `AdapterInfo::mock_adapters` | 3 static adapters (Intel I225-V, Wi-Fi 6E AX211, RNDIS USB) |
| 12 | **Priority 2 (High)** | `src-tauri/src/models/telemetry.rs` | 32–71 | `TelemetryMetric::mock_metrics` | 3 static telemetry maps with latency, jitter, loss, and byte counters |
| 13 | **Priority 2 (High)** | `src-tauri/src/hal/mock.rs` | 11–135 | `MockNetworkManager` | Test double with in-memory mutex adapters, metrics, fault injection |
| 14 | **Priority 2 (High)** | `src-tauri/src/hal/mock.rs` | 137–248 | `MockFirewallManager` | Test double with rule handle allocation, counter tracking, failure injection |
| 15 | **Priority 2 (High)** | `tests/test_helpers.rs` | 662–855 | `TestHarness` | Integration mock network/firewall managers and 30-sample rolling buffers |
| 16 | **Priority 3 (Medium)** | `NexusNet_RouteOptimizer.html` | 130–263 | Inline `<script>` | Full standalone prototype mock state, games, profiles, driver settings |
| 17 | **Priority 3 (Medium)** | `src-ui/js/screens/games.js` | 7–13 | `defaultGames` | 5 preset games (VALORANT, CS2, Apex, Fortnite, Overwatch 2) |
| 18 | **Priority 3 (Medium)** | `src-ui/js/screens/community.js` | 7–29 | `communityProfiles` | 3 mock community profiles with metadata and verification flags |
| 19 | **Priority 3 (Medium)** | `src-ui/js/screens/profiles.js` | 7–27 | `profileDetails` | 4 preset network optimization profiles |
| 20 | **Priority 3 (Medium)** | `src-ui/js/screens/adapterCenter.js` | 7–23 | `adapterOptions`, `adapterMeta` | Hardware driver tuning property options |
| 21 | **Priority 3 (Medium)** | `src-ui/js/screens/settings.js` | 5–12 | `settingItems` | 6 application settings definitions |
| 22 | **Priority 4 (Low)** | `tests/test_ui_adversarial.mjs` | 91–125, 340–362 | `MockDOMElement`, `documentMock` | Virtual DOM tree nodes for headless testing |
| 23 | **Priority 4 (Low)** | `tests/test_frontend_adversarial.mjs` | 24–45, 95–105 | `mockSvg`, erratic feeds | Mock SVG renderer and synthetic non-finite number stress vectors |
| 24 | **Priority 4 (Low)** | `src-tauri/src/engine/prober.rs` | 278–300 | `test_mock_prober_execution_loopback` | Local UDP DNS loopback echo responder socket |
| 25 | **Priority 4 (Low)** | `src-tauri/tests/m5_ipc_serde_tests.rs` | 29–90 | Serde tests | Schema round-trip testing using `mock_adapters()` and `mock_metrics()` |
| 26 | **Priority 4 (Low)** | `src-tauri/tests/adversarial_*.rs` | Various | Stress tests | Fault injection and rapid state transitions on mock managers |
| 27 | **Priority 4 (Low)** | `tests/tier1_feature_tests.rs` | 164–195 | `mock_resp`, `mock_tick` | JSON payload serialization doubles |
| 28 | **Priority 4 (Low)** | `scripts/verify_subsystems.sh` | 182–190, 354–370 | Verification script | 30 synthetic probe measurements and 3-pulse watchdog timeout simulator |
| 29 | **Priority 4 (Low)** | `scripts/verify_subsystems.ps1` | 8, 220–245 | PowerShell verification | WFP dynamic session and missed pulse simulator |
