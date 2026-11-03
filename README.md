# Nexus Net ⚡

> **Cross-Platform Gaming Network Optimizer & Traffic Isolation Engine**  
> *Lower ping. Eliminate jitter. Keep background traffic out.*

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.80%2B-orange.svg)](https://www.rust-lang.org)
[![Tauri](https://img.shields.io/badge/GUI-Tauri%20v2-24C8D8.svg)](https://v2.tauri.app)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20%7C%20Linux%20%26%20SteamOS-informational.svg)]()
[![Tests: 714 Passing](https://img.shields.io/badge/Tests-714%2F714%20Passing%20(100%25)-brightgreen.svg)]()
[![Anti-Cheat](https://img.shields.io/badge/Anti--Cheat-100%25%20Compliant%20(Vanguard%20%7C%20EAC%20Safe)-success.svg)](SECURITY.md)

---

## 📌 Overview

**Nexus Net** is a high-performance, cross-platform desktop application built with **Rust** and **Tauri v2** that optimizes network routing and isolates gaming traffic for competitive, latency-sensitive games (*VALORANT*, *Counter-Strike 2*, *Apex Legends*, *Fortnite*, *Overwatch 2*).

Unlike cloud-routed commercial tunneling VPNs that introduce latency overhead, add server hops, and require monthly subscriptions, Nexus Net acts **locally directly on the host operating system's networking stack**:

1. **⚡ Real-Time Multi-Interface Probing:** Asynchronously queries latency, jitter, and packet loss across all active physical adapters (Ethernet, Wi-Fi 6, 5G USB tethering) without needing root or administrator privileges.
2. **🧠 Dynamic Route Optimization:** Evaluates candidate adapters using 4 objective scoring models and prioritizes the optimal network interface via OS metric steering without tearing down active TCP connections.
3. **🔒 Gaming Lockdown (Traffic Isolation):** Suppresses background network contention using native kernel firewalls (Linux `nftables` / Windows WFP), eliminating ping spikes caused by cloud backups, game launcher updates, or browser downloads.
4. **⏱️ Fail-Safe Heartbeat Watchdog:** A dedicated safety thread automatically purges all transient firewall rules and restores routing if the application exits, crashes, or times out.

---

## 🏗️ Architecture & Engine Overview

```text
┌────────────────────────────────────────────────────────────────────────┐
│                   Nexus Net UI (Tauri v2 / WebKit)                    │
│    Dashboard  ·  Networks  ·  Route Optimizer  ·  Lockdown  ·  Lab     │
└───────────────────────────────────┬────────────────────────────────────┘
                                    │ Tauri IPC (Commands & Push Events)
                                    ▼
┌────────────────────────────────────────────────────────────────────────┐
│                   Nexus Net Core Engine (Rust / Tokio)                 │
│                                                                        │
│   ┌────────────────────┐   ┌────────────────────┐   ┌──────────────┐   │
│   │ Telemetry Engine   │   │ Route Optimizer    │   │ Watchdog     │   │
│   │ Unprivileged UDP   │   │ 4 Scoring Formulas │   │ Failsafe     │   │
│   │ Sliding Window N=30│   │ Anti-Flapping Loop │   │ 15m Lease    │   │
│   └─────────┬──────────┘   └─────────┬──────────┘   └──────┬───────┘   │
└─────────────┼────────────────────────┼─────────────────────┼───────────┘
              │                        │                     │
              ▼                        ▼                     ▼
┌────────────────────────────────────────────────────────────────────────┐
│               Hardware & OS Abstraction Layer (HAL)                    │
├──────────────────────────────────────┬─────────────────────────────────┤
│        Windows 10 / 11 HAL           │    Linux & SteamOS (Steam Deck) │
│  • Win32 IP Helper (GetAdapters)     │  • Netlink / sysfs (/sys/class) │
│  • IP_UNICAST_IF Socket Probes       │  • SO_BINDTOIFINDEX UDP Probes  │
│  • SetIpForwardEntry2 (Metrics)      │  • rtnetlink Priority Steering  │
│  • Windows Filtering Platform (WFP)  │  • nftables Transient Tables    │
│  • FwpmFilterAdd0 Dynamic Sessions   │  • Unprivileged user namespace  │
└──────────────────────────────────────┴─────────────────────────────────┘
```

---

## 🚀 Key Capabilities

* **Non-Root UDP Socket Probing:** Measures sub-millisecond RTT using lightweight 48-byte DNS queries pinned directly to network interfaces (`SO_BINDTOIFINDEX` on Linux, adapter IP binding on Windows).
* **Rolling Statistical Buffer:** $N=30$ circular buffer calculating rolling mean RTT, population standard deviation for jitter (Welford's algorithm), and packet loss percentage.
* **Multi-Objective Route Scoring (0–100 Scale):**
  * `Lowest Latency`: Exponential penalty on RTT (optimal for twitch FPS).
  * `Balanced Gaming`: Balanced weighting (40% latency, 35% stability, 25% throughput).
  * `Maximum Throughput`: Bandwidth capacity optimization.
  * `Most Stable`: Strict penalty on jitter and packet drop (favors stable wired Ethernet).
* **Zero-Disruption Priority Steering:** Dynamically updates default route metrics (`5` for preferred, `25` for standby) so new sockets use the fastest path without breaking established streams.
* **Anti-Flapping Daemon:** Enforces 15% improvement threshold, 5.0s hold verification, 15.0s cooldown, and instant link-down failover.
* **Transient OS Firewall Isolation:**
  * **Linux:** `inet nexus_lockdown` table (egress hook priority -150) with DNS/DHCP bypass and game process allowlists.
  * **Windows:** Authentic 6-tier Windows Filtering Platform (WFP) dynamic session filters (`FWPM_SESSION_FLAG_DYNAMIC`) with automatic cleanup on exit.
* **100% Anti-Cheat Safe:** Never modifies game memory, never injects DLLs, and operates exclusively via standard operating system network APIs.

---

## 💻 Cross-Platform Support Matrix

| Subsystem | Windows (10 / 11) | Linux & SteamOS (Steam Deck) |
| :--- | :--- | :--- |
| **Presentation Tier** | Tauri v2 (Edge WebView2) | Tauri v2 (WebKitGTK) |
| **Adapter Discovery** | Win32 IP Helper (`GetAdaptersAddresses`) | Netlink / `/sys/class/net/` |
| **Socket Probing** | `IP_UNICAST_IF` / local adapter IP binding | `SO_BINDTOIFINDEX` pinned UDP sockets |
| **Route Priority Steering** | `SetIpForwardEntry2` / `SetIpInterfaceEntry` | Netlink `RTA_PRIORITY` metric lowering |
| **Traffic Isolation** | Windows Filtering Platform (WFP, 6 tiers) | `nftables` transient table (`inet nexus_lockdown`) |
| **Failsafe Watchdog** | Dedicated thread, 15m lease, 15s trip | Dedicated thread, 15m lease, 15s trip |

---

## 🛠️ How to Run the Project

### 1. Prerequisites

#### Linux (Debian / Ubuntu / SteamOS / Arch / Fedora)
```bash
# Ubuntu / Debian
sudo apt update && sudo apt install -y \
  build-essential curl wget libssl-dev libgtk-3-dev \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev

# Arch Linux / Manjaro
sudo pacman -S --needed base-devel webkit2gtk-4.1 gtk3 cairo pango

# Fedora
sudo dnf install webkit2gtk4.1-devel gtk3-devel openssl-devel
```

#### Windows (10 / 11)
* [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) (or Visual Studio with "Desktop development with C++")
* [Rust](https://rustup.rs/) (`rustup default stable`)
* Microsoft Edge WebView2 (pre-installed on Windows 10/11)

---

### 2. Running the Desktop Application

The application requires **zero npm/Node.js dependencies**—the desktop shell is pure Rust and Tauri v2.

#### Option A: Run in Development Mode (Recommended)
From the project root directory:

```bash
cargo run --manifest-path src-tauri/Cargo.toml
```

*Or, if you have the Tauri CLI installed:*
```bash
cargo tauri dev
```

#### Option B: Build a Production Executable
```bash
# Build optimized release binary
cargo build --manifest-path src-tauri/Cargo.toml --release

# The compiled executable is created at:
# Linux:   src-tauri/target/release/nexus-net
# Windows: src-tauri/target/release/nexus-net.exe
```

#### Option C: Run Pre-Compiled Debug Binary
```bash
# Linux
./src-tauri/target/debug/nexus-net
```

#### Option D: Standalone Browser Mock Preview
To inspect or test the UI in any browser without compiling Rust:
```bash
# Open modular UI in your default browser (includes built-in telemetry simulation)
xdg-open src-ui/index.html   # On Linux
start src-ui/index.html      # On Windows
```

---

## 🧪 Testing & Verification

### Run Single-Command Subsystem Verification

#### On Linux:
```bash
# Run complete verification (Adapter discovery, UDP math, Route metrics, Namespace firewall, Watchdog)
./scripts/verify_subsystems.sh

# Run simulation mode without modifying system network state
./scripts/verify_subsystems.sh --dry-run
```

#### On Windows:
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\verify_subsystems.ps1
```

### Run Full Automated Test Suite (714 Tests)

```bash
# Run all workspace unit and integration tests
cargo test --workspace

# Run specific subsystem tests
cargo test --manifest-path src-tauri/Cargo.toml --test m5_mathematical_unit_tests
cargo test --manifest-path src-tauri/Cargo.toml --test m5_ipc_serde_tests
cargo test --manifest-path src-tauri/Cargo.toml --test m5_namespace_firewall_integration_tests
```

### Code Formatting & Linting
```bash
# Verify Clippy passes with 0 warnings
cargo clippy --workspace -- -D warnings

# Verify formatting
cargo fmt --check
```

---

## 📂 Project Directory Structure

```text
nexius/
├── README.md                          # Project documentation and guide
├── ARCHITECTURE.md                    # Core architecture, HAL traits, and data flows
├── PROTOCOL.md                        # Tauri IPC schemas, event models, and algorithms
├── SECURITY.md                        # Anti-cheat compliance, permissions, and watchdog safety
├── TODO.md                            # Development backlog and delivery history
├── scripts/
│   ├── verify_subsystems.sh           # Linux automated subsystem verification runner
│   └── verify_subsystems.ps1          # Windows automated subsystem verification runner
├── src-ui/                            # Frontend application (HTML5 / CSS / Vanilla ES Modules)
│   ├── index.html                     # Desktop shell entrypoint
│   ├── css/style.css                  # Cyber-mesh dark theme and tokens
│   └── js/
│       ├── main.js                    # UI router and navigation controller
│       ├── ipc.js                     # Dual-mode Tauri IPC bridge with browser mock fallback
│       ├── state.js                   # Reactive UI state store
│       ├── chart.js                   # High-performance SVG real-time telemetry chart
│       └── screens/                   # 11 Modular screen views (Dashboard, Route Optimizer, etc.)
├── src-tauri/                         # Rust backend application
│   ├── Cargo.toml                     # Crate dependencies (Tauri v2, Tokio, Serde)
│   ├── tauri.conf.json                # Tauri v2 configuration
│   ├── capabilities/default.json      # Window and IPC security capabilities
│   ├── src/
│   │   ├── main.rs                    # Desktop application entrypoint
│   │   ├── lib.rs                     # Tauri builder and IPC command registration
│   │   ├── commands/                  # Strongly-typed IPC command handlers
│   │   ├── engine/                    # Core async services
│   │   │   ├── telemetry.rs           # Multi-interface telemetry coordinator
│   │   │   ├── prober.rs              # Socket-pinned unprivileged UDP prober
│   │   │   ├── stats.rs               # Sliding window ($N=30$) and jitter standard deviation
│   │   │   ├── route_optimizer.rs     # 4 scoring formulas and auto-routing daemon
│   │   │   ├── firewall.rs            # Lockdown firewall controller
│   │   │   └── watchdog.rs            # Dedicated fail-safe heartbeat thread
│   │   ├── hal/                       # Hardware Abstraction Layer
│   │   │   ├── linux.rs               # Linux Netlink & nftables implementations
│   │   │   ├── windows.rs             # Windows IP Helper & WFP implementations
│   │   │   └── mock.rs                # Mock HAL for unit & CI test execution
│   │   └── models/                    # Data transfer objects and event contracts
│   └── tests/                         # Subsystem and integration test suites
└── tests/                             # Root workspace multi-tier regression tests
```

---

## 🛡️ Anti-Cheat & Security Invariants

Nexus Net is engineered to be **100% compliant with kernel-level anti-cheat platforms** (*Riot Vanguard*, *Easy Anti-Cheat*, *BattlEye*, *Valve Anti-Cheat*):

1. **Zero DLL Injection / Hooking:** Never injects code into game processes or opens memory modification handles (`PROCESS_VM_WRITE`).
2. **Official OS APIs:** Operates exclusively through standard operating system routing tables and native firewall frameworks (`nftables` / WFP).
3. **Fail-Safe Watchdog Protection:** A 900-second maximum lease timer and 15-second heartbeat trip ensure all rules are flushed immediately upon process exit, crash, or emergency unlock.
4. **Local-First & Private:** All metrics and routing decisions are computed locally on your device. Zero telemetry data is transmitted externally.

---

## 📄 License

Nexus Net is open-source software licensed under the **[MIT License](LICENSE)**.
