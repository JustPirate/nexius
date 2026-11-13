# Nexus Net: Comprehensive Route Optimization Architecture Audit

> **Date:** November 9, 2026  
> **Status:** Completed  
> **Scope:** Architecture & Implementation Audit of Route Optimization, Network Discovery, Telemetry Probing, Kernel Routing, and Traffic Forwarding in Nexus Net.

---

## Executive Summary & Final Verdict

> **Direct Answer to Core Question:**  
> **Does Nexus Net currently optimize the actual route taken by game packets, or does it merely measure networks and recommend a route?**
>
> **Answer:**  
> **Nexus Net measures generic DNS Anycast endpoints and manipulates the operating system's whole-host default gateway metric (`0.0.0.0/0`). It does NOT optimize the route taken by game packets to game servers, nor does it perform per-application or overlay routing.**
>
> 1. **It has zero visibility into game traffic:** Nexus Net does not inspect game sockets, does not capture packets, and does not determine the destination IP address of game servers (such as Valorant).
> 2. **It measures the wrong destination:** Latency, jitter, and loss are measured exclusively against public Anycast DNS resolvers (`1.1.1.1` and `8.8.8.8` on UDP port 53). Cloudflare/Google DNS Anycast latency does not correlate with routing paths to Riot, Valve, or Blizzard dedicated game servers.
> 3. **It changes the whole computer's default route, not game routes:** If privileged (`CAP_NET_ADMIN` on Linux or Administrator on Windows), Nexus Net modifies the global default route priority (`metric 5`). This reroutes *all* computer traffic (browser downloads, background cloud sync, OS updates), not just the game.
> 4. **It operates in Simulation Mode without privileges:** If launched as a normal unprivileged desktop app without root/administrator rights, it modifies *nothing* in the OS kernel; it merely logs a warning and stores the route selection in memory while updating the UI.
> 5. **Per-Application Routing is a visual UI mockup:** The "Application routing rules" table in the UI (`state.appRoutes`) is not connected to any backend implementation.

---

## 1. End-to-End Route Optimization Flow

### 1.1 Interface Discovery
* **Linux Implementation:** [`src-tauri/src/hal/linux.rs`](file:///home/maya/nexius/src-tauri/src/hal/linux.rs#L301-L466)
  * Enumerates `/sys/class/net/*`.
  * Filters out virtual interfaces (`lo`, `docker*`, `veth*`, `tun*`, `tap*`, `wg*`, bridges) by checking for the existence of `/sys/class/net/<iface>/device` and ensuring the symlink does not resolve to `devices/virtual/`.
  * Classifies wireless vs. cellular vs. ethernet using `phy80211`/`wireless` directories and USB device symlink checks (`/usb`).
  * Resolves link speed from `/sys/class/net/<iface>/speed` (fallback 512 Mbps for Wi-Fi, 312 Mbps for cellular, 1000 Mbps for Ethernet).
  * Reads current gateways and metrics from `/proc/net/route`.
* **Windows Implementation:** [`src-tauri/src/hal/windows.rs`](file:///home/maya/nexius/src-tauri/src/hal/windows.rs#L150-L309)
  * Calls Win32 IP Helper `GetAdaptersAddresses(AF_UNSPEC, GAA_FLAG_INCLUDE_GATEWAYS)`.
  * Filters virtual adapters via NDIS keyword checks (`Hyper-V`, `VMware`, `VirtualBox`, `Tailscale`, `WireGuard`, `vEthernet`).
  * Classifies adapter type via NDIS `IfType` (`IF_TYPE_IEEE80211` = 71 for Wi-Fi, `IF_TYPE_WWANPP` = 243 for Cellular/Tethering, 6 for Ethernet).
  * Falls back to PowerShell `Get-NetAdapter` if IP Helper returns zero adapters.

### 1.2 Telemetry Probing (Latency, Jitter, Packet Loss, Throughput)
* **Probe Mechanism:** [`src-tauri/src/engine/prober.rs`](file:///home/maya/nexius/src-tauri/src/engine/prober.rs#L1-L200)
  * Probes are **NOT** ICMP pings and are **NOT** directed to game servers.
  * Nexus Net constructs a 48-byte RFC 1035 / RFC 6891 EDNS0 standard DNS query for `cloudflare.com` (Type A, Class IN).
  * Target address: Hardcoded `1.1.1.1:53` (Cloudflare DNS) or `8.8.8.8:53` (Google DNS).
* **Interface Pinning (Multi-Interface Probing):**
  * **Linux:** Uses `SO_BINDTOIFINDEX` (socket option 62) via libc `setsockopt` on an unprivileged non-blocking UDP socket. This forces the DNS query datagram out through a specific physical network interface regardless of the current system default gateway.
  * **Windows:** Binds to the adapter's local IPv4 address and attempts `IP_UNICAST_IF` (Winsock option 31). *(Note: in `telemetry.rs:302`, `ifindex` is hardcoded to `0` on non-Linux, meaning Windows relies solely on source IP binding).*
* **Statistical Processing ($N=30$ Sliding Window):** [`src-tauri/src/engine/stats.rs`](file:///home/maya/nexius/src-tauri/src/engine/stats.rs#L1-L98)
  * Each adapter maintains a FIFO `RollingBuffer` of capacity 30.
  * **Mean Latency ($\bar{x}$):** Arithmetic mean of valid received RTTs. (Returns 999.0 ms on 100% loss).
  * **Jitter ($\sigma$):** Population standard deviation $\sigma = \sqrt{\frac{1}{M}\sum (x_i - \bar{x})^2}$.
  * **Packet Loss ($L$):** $(N_{\text{dropped}} / N_{\text{total}}) \times 100\%$.
  * **Throughput:** Reads hardware byte counters (`/sys/class/net/<iface>/statistics/rx_bytes` on Linux; link capacity from NDIS on Windows) and computes differential transfer rates.

### 1.3 Decision Making & Multi-Objective Scoring Algorithm
* **Implementation:** [`src-tauri/src/engine/route_optimizer.rs`](file:///home/maya/nexius/src-tauri/src/engine/route_optimizer.rs#L56-L140)
* Scoring Formulas:
  1. **Lowest Latency Goal ($S_{\text{lat}}$):**
     $$\text{Raw} = 100 - (2 \times \text{RTT}_{\text{ms}}) - (3 \times \text{Jitter}_{\text{ms}}) - (30 \times \text{Loss}_{\%})$$
     $$S_{\text{lat}} = \text{clamp}(0, 100, \text{Raw})$$
  2. **Most Stable Connection Goal ($S_{\text{stab}}$):**
     $$\text{Raw} = 100 - (10 \times \text{Jitter}_{\text{ms}}) - (40 \times \text{Loss}_{\%})$$
     $$S_{\text{stab}} = \text{clamp}(0, 100, \text{Raw})$$
     *(RTT is excluded to reward consistency across high-ping satellite/cellular routes).*
  3. **Maximum Throughput Goal ($S_{\text{tp}}$):**
     $$S_{\text{tp}} = \text{clamp}\left(0, 100, \frac{\text{Capacity}_{\text{Mbps}}}{10}\right)$$
     *(1000 Mbps saturates the score at 100).*
  4. **Balanced Gaming Goal ($S_{\text{balanced}}$):**
     $$S_{\text{balanced}} = \text{round}(0.55 \times S_{\text{lat}} + 0.30 \times S_{\text{stab}} + 0.15 \times S_{\text{tp}})$$
* **Ranking & Tie-Breaking:**
  * Candidates are sorted descending by composite score.
  * Tie-breaker: If scores are tied, the currently active adapter is preferred to prevent unnecessary route switching.

### 1.4 How the Route is Applied to the OS
* **Trigger:** User clicks "USE ROUTE", "⌁ ANALYZE & SELECT ROUTE", or the `AutoRoutingDaemon` detects a switch condition.
* **IPC Invocation:** Calls Tauri command `apply_preferred_route(adapter_name, manual_override)`.
* **OS Modification Flow:**
  * **Linux ([`linux.rs:468-516`](file:///home/maya/nexius/src-tauri/src/hal/linux.rs#L468-L516)):**
    * Checks `has_net_admin_capability()` (`euid == 0` or `CapEff` bit 12).
    * If privileged: opens an `rtnetlink` socket, sends an `RTM_NEWROUTE` netlink message targeting `0.0.0.0/0` with gateway IP, interface ifindex, and priority (metric) `5`. Secondary adapters are set to metrics `25`, `35`, etc.
    * If unprivileged: skips netlink call, logs `"LinuxNetworkManager: Unprivileged mode (CAP_NET_ADMIN absent); recorded metric in simulation mode"`.
  * **Windows ([`windows.rs:429-476`](file:///home/maya/nexius/src-tauri/src/hal/windows.rs#L429-L476)):**
    * Calls Win32 IP Helper `SetIpInterfaceEntry` with `Family = AF_INET`, `UseAutomaticMetric = false`, and `Metric = 5`.
    * If unprivileged: logs error and falls back to simulation mode.

---

## 2. Breakdown of Routing Mechanisms

| Routing Mechanism | Implemented in Nexus? | Status / Verification |
| :--- | :---: | :--- |
| **Interface Metric Changes** | **YES** | Implemented via Netlink `RTM_NEWROUTE` (Linux) and `SetIpInterfaceEntry` (Windows). Updates whole-host default gateway priority metric. Requires root/admin. |
| **Default Gateway Selection** | **YES** | Indirectly executed by setting the preferred adapter's default route metric to 5, making it the primary default gateway for the OS. |
| **Simulation Mode (Fallback)** | **YES** | When unprivileged, logs simulation message and stores state in memory only. |
| **Per-Application Routing** | **NO** | **Purely simulated in UI.** `state.appRoutes` in `main.js` only updates DOM pills and toasts. No kernel cgroups, SO_BINDTODEVICE hooks, or WFP app rules exist for route steering. |
| **Linux Policy-Based Routing** | **NO** | No `ip rule`, no `fwmark`, no multiple routing tables (RT tables), and no VRF (Virtual Routing and Forwarding) instances are created or managed. |
| **VPN / Tunnel-based Routing** | **NO** | No TUN/TAP virtual adapters, WireGuard tunnels, OpenVPN, or IPsec encapsulation. |
| **Remote Relay Forwarding** | **NO** | No relay servers, no proxy nodes, no WAN point-of-presence (PoP) infrastructure. |

---

## 3. Concrete Scenario: Player Running Valorant

**Setup:** Machine running Valorant with Wi-Fi (`wlp2s0`), Ethernet (`eth0`), and USB 5G Tethering (`usb0`) connected.

### 1. How Nexus Identifies Valorant's Traffic
* **Codebase Reality:** [`src-tauri/src/engine/game_detector.rs`](file:///home/maya/nexius/src-tauri/src/engine/game_detector.rs#L47-L100)
  * Nexus Net scans `/proc` (Linux) or `CreateToolhelp32Snapshot` (Windows) every 3 seconds looking for process executable names (e.g., `valorant.exe`).
  * **It does NOT inspect Valorant's network sockets.** It does not know Valorant's local source port, protocol, or socket file descriptors.

### 2. How Nexus Determines Destination
* **Codebase Reality:** **It does not determine the destination.**
  * Nexus Net has no mechanism (no packet sniffer, no eBPF sockops, no WinDivert, no WFP inspect layer) to inspect packet headers or extract Riot's game server IP address.

### 3. How Nexus Measures Available Routes
* **Codebase Reality:**
  * Concurrently sends 48-byte DNS queries for `cloudflare.com` to `1.1.1.1:53` across `eth0`, `wlp2s0`, and `usb0` using interface-pinned UDP sockets.
  * It measures the round-trip time to **Cloudflare's edge DNS**, *not* to Valorant's match server (e.g. AWS / Riot Direct edge servers).

### 4. How It Selects a Route
* Computes multi-objective scores for `eth0`, `wlp2s0`, and `usb0`.
* Suppose Ethernet has 15 ms ping to Cloudflare, USB Tether has 25 ms, Wi-Fi has 40 ms:
  * Ethernet is selected with score 70.

### 5. How Packets Actually Travel After Selection
* Nexus Net sets Ethernet's default route (`0.0.0.0/0`) metric to `5`, Wi-Fi to `25`, and USB to `35`.
* **Outbound Packet Journey:**
  * When Valorant's game client issues a `sendto()` UDP socket call, the OS kernel route lookup consults the main routing table.
  * Since Ethernet has metric `5` (lowest metric), the kernel assigns Ethernet as the egress interface and sets the packet's source IP to Ethernet's local IP (e.g., `192.168.1.50`).
  * The packet leaves via Ethernet, travels through the user's home ISP, traverses public internet BGP transit hops, and reaches the game server.

### 6. Does Return Traffic Follow the Same Path? (Asymmetric Routing Hazard)
* When the game server replies, it sends packets to the public IP of Ethernet's connection. Return packets arrive via Ethernet.
* **The Critical Flaw during Route Switching:**
  * Suppose during the match, the auto-router detects Ethernet packet loss and switches the preferred route to **USB Tethering** (which has a completely different public IP from a mobile carrier like Verizon/T-Mobile).
  * **What happens to Valorant?**
    * Valorant's socket was established on Ethernet's local IP.
    * If Valorant continues sending from Ethernet's IP out through the USB tether interface, mobile carrier egress filters (BCP 38) will discard the packets as spoofed IPs.
    * If the socket adapts or is unbound, outgoing packets will arrive at Riot's server with the mobile carrier's IP. Riot's game server will reject these packets because the match session was registered to the home ISP IP.
    * On Linux, Reverse Path Filtering (`rp_filter = 1`) will drop asymmetric return packets.
    * **Result:** Switching default interfaces mid-match will cause a **game disconnect or session timeout**, requiring reconnecting to the match server.

### 7. Are Other Applications Affected?
* **YES. The entire computer is affected.**
  * Because Nexus Net changes the **global default gateway metric** of the operating system, every background application (Chrome, Discord, Steam downloads, Spotify, Torrent clients, Windows Update) is redirected onto the new preferred connection.
  * If the user intended to reserve USB Tethering *only* for Valorant while downloading on Ethernet, Nexus Net cannot do this—it pushes all system traffic onto the USB tether.

---

## 4. Comparison Against ExitLag

| Feature / Capability | ExitLag | Nexus Net (Current Implementation) |
| :--- | :--- | :--- |
| **Routing Mechanism** | **Global Private Overlay Network:** Hundreds of dedicated relay servers in Tier-1 datacenters worldwide. | **Local OS Default Route Metric:** Manipulates kernel interface metric (5 vs 25) on host machine. |
| **Packet Interception** | Proprietary WFP Callout Driver / NDIS network driver that captures and encapsulates game-specific packets. | No packet interception. Uses unprivileged UDP DNS probes to Anycast resolvers. |
| **Game Server Target Discovery** | Automatically tracks destination IP and UDP ports of active game sessions in real-time. | None. Targets are hardcoded to `1.1.1.1:53` and `8.8.8.8:53`. |
| **Bypassing ISP Peering Issues** | **YES.** Routes traffic off the user's ISP onto ExitLag's private dedicated fiber lines directly to game server racks. | **NO.** Packets travel over regular public ISP routing. Local metric changes cannot change how an ISP routes traffic across the internet. |
| **Multipath Packet Duplication** | **YES.** Sends duplicated game packets simultaneously across Wi-Fi and LTE; first packet to arrive at the relay server wins, eliminating packet loss. | **NO.** Traffic flows strictly over whichever single interface has the lowest default route metric. |
| **Application Isolation** | **YES.** Only redirects packets belonging to the configured game binary (`valorant.exe`). All other apps stay on default network. | **NO.** Global route metric change affects every application on the operating system. |
| **Required Infrastructure** | Multi-million dollar global server network, proprietary kernel drivers, BGP transit agreements. | None. Operates 100% locally on the client PC. |

### What Can Nexus Net Realistically Optimize Without Relay Servers?
Without operating relay servers, Nexus Net **cannot** alter internet routing hops or improve an ISP's routing to a game server. However, it can:
1. **Local Physical Multihoming:** If the user has both a congested Wi-Fi connection and an uncluttered 5G phone tether, Nexus Net can choose the better physical adapter.
2. **Local Contention Suppression (Gaming Lockdown):** It can use local firewalls (`nftables` / WFP) to block bandwidth-heavy background applications on the same PC from saturating the local router buffer.

---

## 5. Performance, Correctness & Architectural Limitations

1. **Probe Target Mismatch:**
   * Measuring latency to Cloudflare (`1.1.1.1`) or Google (`8.8.8.8`) measures the path to the nearest Anycast edge node (often 5–15 ms away at the local Internet Exchange Point).
   * Game servers (e.g. Riot in Frankfurt or Chicago) are located hundreds or thousands of miles away. An interface with lower ping to Cloudflare may have higher ping or worse routing to Riot Games.
2. **Measurement Realism:**
   * A single 48-byte UDP DNS packet every 1–2 seconds does not measure bufferbloat, TCP throughput, or UDP packet burst congestion experienced during a 128-tick game match.
3. **Mid-Session Route Switching Packet Drops:**
   * Switching physical default gateways during an active UDP/TCP game session changes the client's public IP address. Stateful game servers terminate the connection upon receiving packets from an unexpected source IP.
4. **IPv6 Incomplete Coverage:**
   * Linux route changes (`linux.rs:87`) explicitly apply only to IPv4 (`0.0.0.0/0`). If a game communicates over IPv6, Nexus Net does not adjust IPv6 route metrics (`::/0`).
5. **Simulation Mode Fallback:**
   * When run without root/administrator privileges, the app silently falls back to simulation mode—displaying optimal route recommendations in the UI while making zero changes to the OS routing table.

---

## 6. Concrete Recommendations for Future Development

If Nexus Net aims to become a true game network optimizer, it should implement:

1. **Targeted Game Server Ping Probes:**
   * Instead of probing `1.1.1.1`, maintain an open database of regional game server IP ranges (Riot, Valve, Blizzard, EA) and probe the actual server cluster IP of the detected game.
2. **Linux Policy Routing (`ip rule` + `fwmark` + `cgroups`):**
   * Use Linux Network Namespaces or `cgroup v2` (`net_cls` / socket eBPF) to mark packets belonging *exclusively* to the game process with an `fwmark`.
   * Create an alternate routing table (`ip route add table 100 default dev usb0`) and policy rule (`ip rule add fwmark 0x1 table 100`).
   * This would allow **true per-application routing**: Valorant packets route over USB tethering while web browsers remain on Wi-Fi.
3. **Windows Filtering Platform (WFP) App-Bound Redirection:**
   * Utilize WFP `ALE_BIND_REDIRECT_V4` or `ALE_CONNECT_REDIRECT_V4` to redirect game sockets to a specific network adapter without modifying the global system default gateway.
4. **Transparent Communication in UI:**
   * Clearly indicate when the application is running in unprivileged "Recommendation / Simulation Mode" versus "Active Kernel Routing Mode".
   * Remove or clearly mark the "Application routing rules" UI until kernel per-application policy routing is actually implemented.

---

## Conclusion & Code References

* **Route Scoring:** [`src-tauri/src/engine/route_optimizer.rs`](file:///home/maya/nexius/src-tauri/src/engine/route_optimizer.rs#L56-L140)
* **Anycast DNS Prober:** [`src-tauri/src/engine/prober.rs`](file:///home/maya/nexius/src-tauri/src/engine/prober.rs#L17-L45)
* **Linux Netlink Route Execution:** [`src-tauri/src/hal/linux.rs`](file:///home/maya/nexius/src-tauri/src/hal/linux.rs#L69-L98)
* **Windows IP Helper Metric Execution:** [`src-tauri/src/hal/windows.rs`](file:///home/maya/nexius/src-tauri/src/hal/windows.rs#L429-L476)
* **Simulated Per-App Routing in UI:** [`src-ui/js/screens/networks.js`](file:///home/maya/nexius/src-ui/js/screens/networks.js#L39-L62) & [`src-ui/js/main.js`](file:///home/maya/nexius/src-ui/js/main.js#L957-L968)
