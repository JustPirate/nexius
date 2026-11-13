# Nexus Net — Development Roadmap & Actionable TODOs

---

## 🎯 Progress Overview

- [x] UI Prototype Review & Architectural Feasibility Analysis
- [x] System Architecture & Cross-Platform HAL Specifications
- [x] IPC & Telemetry Protocol Definitions
- [x] Phase 1: Desktop Shell & Frontend Integration (Milestones 1–2)
- [x] Phase 2: Live Cross-Platform Probing Engine (Milestones 3–4)
- [x] Phase 3: Route Optimizer & Metric Controller (Milestones 5–6)
- [x] Phase 4: Gaming Lockdown & Watchdog Firewall (Milestones 7–9)
- [x] Phase 5: Game Process Watcher & Profiles (Milestone 10–13)
- [x] Phase 6: Adapter Center & Diagnostics Lab `[COMPLETED]`
- [x] Phase 7: Cross-Platform Packaging & Release `[COMPLETED]`
- [x] Phase 8: True Kernel Game Routing & Real-World Firewall Enforcement (Milestone 15) `[COMPLETED]`

---

## Phase 1: Desktop Shell & Frontend Integration
*Goal: Package the existing polished HTML/CSS UI inside a lightweight, cross-platform Tauri v2 application.*

- [x] **1.1. Tauri v2 Scaffolding:** Initialize Tauri v2 workspace with Rust 2021 edition. `[COMPLETED]`
- [x] **1.2. Frontend Asset Migration:** Move `NexusNet_RouteOptimizer.html` into `src-ui/index.html` and extract inline styles/scripts into modular files. `[COMPLETED]`
- [x] **1.3. IPC Bridge Setup:** Replace in-memory mock variables in JS with calls to `window.__TAURI__.core.invoke`. `[COMPLETED]`
- [x] **1.4. Frameless Window & System Tray:** Configure a modern frameless dark-mode window with titlebar drag support and minimize-to-tray capability. `[COMPLETED]`

---

## Phase 2: Live Cross-Platform Probing Engine
*Goal: Replace simulated mock numbers with real network interface telemetry.*

- [x] **2.1. Adapter Discovery:**
  - [x] Linux: Enumerate network interfaces using `rtnetlink` / `/sys/class/net/`. `[COMPLETED]`
  - [x] Windows: Enumerate interfaces via Win32 `GetAdaptersAddresses`. `[COMPLETED]`
- [x] **2.2. Asynchronous Probe Engine:**
  - [x] Implement non-privileged UDP echo/DNS probes to `1.1.1.1` and `8.8.8.8` using `tokio::net::UdpSocket`. `[COMPLETED]`
  - [x] Optional: Raw ICMP socket fallback when elevated permissions are available. `[COMPLETED]`
- [x] **2.3. Telemetry Mathematics:** Compute rolling sample buffer (size 30) for RTT, standard deviation jitter, and packet loss percentage. `[COMPLETED]`
- [x] **2.4. Telemetry Stream Event:** Wire live telemetry updates to Tauri event `telemetry://tick` to render the SVG live performance graph. `[COMPLETED]`

---

## Phase 3: Route Optimizer & Metric Controller
*Goal: Dynamically route gaming traffic through the best physical interface.*

- [x] **3.1. Scoring Engine Implementation:** Implement normalization algorithms for *Lowest Latency*, *Balanced Gaming*, *Maximum Throughput*, and *Most Stable*. `[COMPLETED]`
- [x] **3.2. Explainable Recommendation Generator:** Port natural-language rationale generator from prototype to Rust backend. `[COMPLETED]`
- [x] **3.3. Dynamic Metric Adjustment:**
  - [x] Linux: Manipulate default route metrics using Netlink (`RTM_NEWROUTE` / `RTM_DELROUTE`). `[COMPLETED]`
  - [x] Windows: Adjust interface metrics using Win32 `SetIpForwardEntry2` or `Set-NetIPInterface`. `[COMPLETED]`
- [x] **3.4. Auto-Routing Daemon:** Optional background task that automatically switches default route when a candidate's score exceeds the active interface by a threshold ($>15\%$) for over 5 seconds. `[COMPLETED]`

---

## Phase 4: Gaming Lockdown & Watchdog Firewall
*Goal: Provide strict traffic isolation while gaming to eliminate background network congestion.*

- [x] **4.1. Fail-Safe Watchdog Timer:**
  - [x] Implement lease-based watchdog thread that automatically flushes firewall rules if heartbeat expires. `[COMPLETED]`
  - [x] Implement Emergency Unlock IPC command. `[COMPLETED]`
- [x] **4.2. Linux Firewall (`nftables`):**
  - [x] Create transient `nexus_lockdown` table. `[COMPLETED]`
  - [x] Apply egress filter allowing loopback, DNS, and whitelisted socket UIDs/cgroups. `[COMPLETED]`
- [x] **4.3. Windows Firewall (WFP):**
  - [x] Open dynamic WFP session (`FWPM_SESSION_FLAG_DYNAMIC`). `[COMPLETED]`
  - [x] Add outbound ALE connection filter matching allowlisted executables. `[COMPLETED]`
- [x] **4.4. UI Allowlist Synchronization:** Wire frontend allowlist checkboxes to backend firewall configuration. `[COMPLETED]`

---

## Phase 5: Game Process Watcher & Profiles
*Goal: Automatically detect running games and apply configured profiles.*

- [x] **5.1. Process Scanning Engine:**
  - [x] Linux: Parse `/proc/[pid]/comm` and `/proc/[pid]/cmdline`. `[COMPLETED]`
  - [x] Windows: Poll `CreateToolhelp32Snapshot` / ETW process start notifications. `[COMPLETED]`
- [x] **5.2. Known Games Database:** Maintain JSON database of popular game executables (*VALORANT*, *Counter-Strike 2*, *Apex Legends*, *Overwatch 2*, *Fortnite*). `[COMPLETED]`
- [x] **5.3. Profile Import & Export:** Implement JSON schema validation for saving and loading community profiles. `[COMPLETED]`

---

## Phase 6: Adapter Center & Diagnostics Lab
*Goal: Provide hardware parameter tuning and a 4-stage network diagnostic pipeline.*

- [x] **6.1. Adapter Parameter Querying & Tuning:**
  - [x] Windows: Read/write driver properties via NDIS / PowerShell. `[COMPLETED]`
  - [x] Linux: Query/apply power-saving and offload modes using `iw` and `ethtool`. `[COMPLETED]`
- [x] **6.2. Safe Defaults & Rollback:** Prevent applying unsupported driver parameters with graceful error recovery. `[COMPLETED]`
- [x] **6.3. Diagnostics Pipeline:**
  - [x] Stage 1: Local gateway ping (link-layer check). `[COMPLETED]`
  - [x] Stage 2: Public DNS ping (ISP stability check). `[COMPLETED]`
  - [x] Stage 3: Hop-by-hop traceroute (MTR bottleneck locator). `[COMPLETED]`
  - [x] Stage 4: Throughput sample test chunk & bufferbloat delta. `[COMPLETED]`

---

## Phase 7: Cross-Platform Packaging & Release
*Goal: Build clean, digitally verifiable distributables.*

- [x] **7.1. Linux Builds:** CI/CD and build scripts for `.deb`, `.rpm`, `.AppImage`, and `.desktop` with Polkit policy and setcap permissions. `[COMPLETED]`
- [x] **7.2. Windows Builds:** NSIS setup installer script and automated PowerShell release packaging. `[COMPLETED]`
- [x] **7.3. System Tray, Autostart & Notifications:** Tray toggle menu, system startup integration, Action Center / desktop notifications, and native game binary picker. `[COMPLETED]`

---

## Phase 8: True Kernel Game Routing & Real-World Firewall Enforcement (Milestone 15)
*Goal: Remediate architectural audit findings by replacing simulated UI placeholders, DNS-only probing, and comment-based firewall rules with authentic kernel-level policy routing, real-time game socket tracking, and process-level packet isolation.*

- [x] **8.1. Real-World Policy Routing (Per-Application Routing):** `[COMPLETED]`
  - [x] Linux: Replace simulated `state.appRoutes` UI with cgroup v2 socket tagging (`net_cls` / eBPF `sock_ops`) and Netfilter packet marks (`fwmark`).
  - [x] Linux: Create custom routing tables (`ip route add table 100 default dev <iface>`) and routing policy rules (`ip rule add fwmark 0x1 table 100`) to route game traffic across preferred interfaces without altering the global default gateway.
  - [x] Windows: Implement Windows Filtering Platform (WFP) App-Bound Redirection (`ALE_BIND_REDIRECT_V4` / `ALE_CONNECT_REDIRECT_V4`) to steer specific game binaries onto designated network interfaces.
- [x] **8.2. Game Server IP Discovery & Targeted Probing:** `[COMPLETED]`
  - [x] Replace hardcoded `1.1.1.1:53` / `8.8.8.8:53` DNS probes with dynamic game server target discovery.
  - [x] Integrate local socket table inspection (`/proc/net/udp`, `/proc/net/tcp` on Linux; `GetExtendedUdpTable` on Windows) to extract remote destination IPs and ports of running game processes.
  - [x] Ship curated offline database of regional game server cluster IP ranges (Riot Direct, Valve Steam Datagram Relay, Blizzard Battle.net, EA, Epic Games).
  - [x] Probe actual match cluster endpoints to measure real in-game RTT, jitter, and packet loss.
- [x] **8.3. Authentic Process-Level Firewall Filtering (Linux `nftables`):** `[COMPLETED]`
  - [x] Replace cosmetic `# application handle 10: <app>` script comments in `linux.rs` with genuine socket UID (`meta skuid`) or cgroup path matching (`meta cgroup`).
  - [x] Ensure non-whitelisted processes are actively blocked from utilizing network interfaces during Gaming Lockdown.
- [x] **8.4. Windows WFP Executable Path Resolution:** `[COMPLETED]`
  - [x] Resolve bare game titles (e.g. "Aimlabs", "Valorant") to absolute executable disk paths via `game_detector.rs` prior to calling `FwpmGetAppIdFromFileName0`, eliminating `0x80320016` API errors.
- [x] **8.5. Mid-Match Session Preservation & Multipath Failover:** `[COMPLETED]`
  - [x] Prevent mid-game disconnects caused by abrupt default gateway switches changing client public IP addresses.
  - [x] Implement connection-aware switching hysteresis: defer physical route switch until the current match concludes, or establish a local proxy/TUN tunnel that maintains session persistence across interface transitions.
- [x] **8.6. Dual-Stack IPv6 Route Management:** `[COMPLETED]`
  - [x] Extend Netlink route manipulation to handle IPv6 default routes (`RTM_NEWROUTE` targeting `::/0`).
  - [x] Extend Windows IP Helper to adjust IPv6 interface metrics (`row.Family = AF_INET6`).
- [x] **8.7. Transparent Privilege Broker & UI Elevation Indicators:** `[COMPLETED]`
  - [x] Add explicit UI indicator badges communicating whether Nexus Net is running in "Active Kernel Routing Mode" (Elevated) or "Recommendation & Telemetry Mode" (Unprivileged).
  - [x] Implement Polkit (Linux) and UAC (Windows) elevation helper daemon so users can perform route optimization without launching the entire desktop UI as root/admin.

