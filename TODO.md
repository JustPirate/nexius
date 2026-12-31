# Nexus Net — Development Roadmap & Actionable TODOs

---

## 🎯 Progress Overview

- [x] UI Prototype Review & Architectural Feasibility Analysis
- [x] System Architecture & Cross-Platform HAL Specifications
- [x] IPC & Telemetry Protocol Definitions
- [x] Phase 1: Desktop Shell & Frontend Integration
- [x] Phase 2: Live Cross-Platform Probing Engine
- [x] Phase 3: Route Optimizer & Metric Controller
- [x] Phase 4: Gaming Lockdown & Watchdog Firewall
- [x] Phase 5: Game Process Watcher & Profiles
- [x] Phase 6: Adapter Center & Diagnostics Lab
- [ ] Phase 7: Cross-Platform Packaging & Release

---

## Phase 1: Desktop Shell & Frontend Integration
*Goal: Package the modular HTML/CSS/JS UI inside a lightweight, cross-platform Tauri v2 application.*

- [x] **1.1. Tauri v2 Scaffolding:** Initialize Tauri v2 workspace with Rust 2021 edition. `[HIGH]`
- [x] **1.2. Frontend Asset Migration:** Build modular desktop UI in `src-ui/index.html`, `src-ui/css/style.css`, and `src-ui/js/` (standalone prototype removed). `[HIGH]`
- [x] **1.3. IPC Bridge Setup:** Drive all UI views and controls directly over `window.__TAURI__.core.invoke` and `window.__TAURI__.event.listen`. `[HIGH]`
- [x] **1.4. Frameless Window & System Tray:** Configure a modern frameless dark-mode window with titlebar drag support and minimize-to-tray capability. `[MED]`

---

## Phase 2: Live Cross-Platform Probing Engine
*Goal: Drive all telemetry views from real network interface discovery and UDP probes.*

- [x] **2.1. Adapter Discovery:**
  - [x] Linux: Enumerate network interfaces using `rtnetlink` / `/sys/class/net/`. `[HIGH]`
  - [x] Windows: Enumerate interfaces via Win32 `GetAdaptersAddresses`. `[HIGH]`
- [x] **2.2. Asynchronous Probe Engine:**
  - [x] Implement non-privileged UDP echo/DNS probes to `1.1.1.1` and `8.8.8.8` using `tokio::net::UdpSocket`. `[HIGH]`
  - [ ] Optional: Raw ICMP socket fallback when elevated permissions are available. `[LOW]`
- [x] **2.3. Telemetry Mathematics:** Compute rolling buffer (size 30) for RTT, standard deviation jitter, and packet loss percentage. `[HIGH]`
- [x] **2.4. Telemetry Stream Event:** Wire live telemetry updates to Tauri event `telemetry://tick` to render the SVG live performance graph. `[HIGH]`

---

## Phase 3: Route Optimizer & Metric Controller
*Goal: Dynamically route gaming traffic through the best physical interface.*

- [x] **3.1. Scoring Engine Implementation:** Implement normalization algorithms for *Lowest Latency*, *Balanced Gaming*, *Maximum Throughput*, and *Most Stable*. `[HIGH]`
- [x] **3.2. Explainable Recommendation Generator:** Implement natural-language rationale generator in Rust backend. `[MED]`
- [x] **3.3. Dynamic Metric Adjustment:**
  - [x] Linux: Manipulate default route metrics using Netlink (`RTM_NEWROUTE`). `[HIGH]`
  - [x] Windows: Adjust interface metrics using Win32 `SetIpInterfaceEntry` / IP Helper APIs. `[HIGH]`
- [x] **3.4. Auto-Routing Daemon:** Background task that automatically switches default route when a candidate's score exceeds the active interface by a threshold (>15%) for over 5 seconds. `[MED]`

---

## Phase 4: Gaming Lockdown & Watchdog Firewall
*Goal: Provide strict traffic isolation while gaming to eliminate background network congestion.*

- [x] **4.1. Fail-Safe Watchdog Timer:**
  - [x] Implement lease-based watchdog thread that automatically flushes firewall rules if heartbeat expires. `[CRITICAL]`
  - [x] Implement Emergency Unlock IPC command. `[CRITICAL]`
- [x] **4.2. Linux Firewall (`nftables`):**
  - [x] Create transient `nexus_lockdown` table. `[HIGH]`
  - [x] Apply egress filter allowing loopback, DNS, DHCP, and allowlisted socket UIDs. `[HIGH]`
- [x] **4.3. Windows Firewall (WFP):**
  - [x] Open dynamic WFP session (`FWPM_SESSION_FLAG_DYNAMIC`). `[HIGH]`
  - [x] Add outbound ALE connection filter matching allowlisted executables. `[HIGH]`
- [x] **4.4. UI Allowlist Synchronization:** Wire frontend allowlist checkboxes and custom executables to backend firewall configuration. `[HIGH]`

---

## Phase 5: Game Process Watcher & Profiles
*Goal: Automatically detect running games and persist/import configured profiles.*

- [x] **5.1. Process Scanning Engine:**
  - [x] Linux: Parse `/proc/[pid]/comm`, `/proc/[pid]/cmdline`, and `/proc/[pid]/exe`. `[MED]`
  - [x] Windows: Poll `CreateToolhelp32Snapshot` process snapshots. `[MED]`
- [x] **5.2. Known Games Database:** Maintain database of popular game executables (*VALORANT*, *Counter-Strike 2*, *Apex Legends*, *Overwatch 2*, *Fortnite*). `[MED]`
- [x] **5.3. Profile Import & Export:** Implement JSON schema validation and local persistence (`AppConfig` & `SavedProfile`). `[LOW]`

---

## Phase 6: Adapter Center & Diagnostics Lab
*Goal: Provide hardware parameter tuning and a 4-stage network diagnostic pipeline.*

- [x] **6.1. Adapter Parameter Querying:**
  - [x] Windows: Read/write driver properties via validated `NetAdapter` PowerShell / WMI. `[MED]`
  - [x] Linux: Query and update MTU, TX queue length, operstate, and wireless power-saving using sysfs, `ip link`, and `iw`. `[MED]`
- [x] **6.2. Safe Defaults & Rollback:** Prevent applying unsupported driver parameters and support resetting defaults. `[HIGH]`
- [x] **6.3. Diagnostics Pipeline:**
  - [x] Stage 1: Link & Gateway check. `[MED]`
  - [x] Stage 2: Unprivileged UDP DNS reachability & loss check. `[MED]`
  - [x] Stage 3: Hop-by-hop path / bufferbloat inspection (`mtr` / `ping` / probe delta). `[MED]`
  - [x] Stage 4: Interface throughput & capacity verification. `[MED]`

---

## Phase 7: Cross-Platform Packaging & Release
*Goal: Build clean, digitally verifiable distributables.*

- [ ] **7.1. Linux Builds:** CI/CD for `.deb`, `.rpm`, and `.AppImage` with setcap permissions for non-root probing. `[MED]`
- [ ] **7.2. Windows Builds:** MSI installer and lightweight NSIS setup with UAC prompt for helper service. `[MED]`
- [ ] **7.3. Code Signing & Release Verification:** Ensure binaries are signed to avoid Windows SmartScreen and anti-cheat false positives. `[HIGH]`

---

## Consumer / User-Ready Product Checklist

- [x] **Sync Verification & Status Baseline**
  - [x] Audit `src-tauri/` and `src-ui/` against Phases 1–6 above and replace all mock/prototype/simulation paths with real implementations.
  - [x] Remove standalone prototype files and archives from the repo root.
- [ ] **Live Cross-Platform & Fail-Safe Watchdog Validation**
  - [ ] Verify Windows WFP dynamic firewall session (`FWPM_SESSION_FLAG_DYNAMIC`), `SetIpForwardEntry2` metric switching, and UAC helper elevation on real Windows 10/11 hardware.
  - [ ] Stress-test the lease-based watchdog timer (`SIGKILL`/power-loss recovery) on both Linux (`nftables`) and Windows (WFP) so user internet access is never left locked down.
- [ ] **Signed Consumer Installers & Distribution**
  - [ ] Build and verify `cargo tauri build` packages (`.deb`, `.rpm`, `.AppImage` with `setcap` post-install setup on Linux; signed `.msi`/NSIS on Windows) and publish tagged GitHub Releases.
