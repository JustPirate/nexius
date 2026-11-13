//! Milestone 2 Empirical Challenger Stress Harness
//!
//! Stress-tests:
//! 1. Virtual vs Physical filtering matrix (50+ virtual names + physical names).
//! 2. Live host hardware discovery: enp63s0 & wlan0 identified; lo, docker, bridges, veths excluded.
//! 3. 500 concurrent async IPC invocations across multithreaded Tokio tasks.
//! 4. Concurrency contention stress on TelemetryEngine (simultaneous reads, writes, and cadence flips).
//! 5. Adaptive cadence shift verification (idle 2.0s vs gaming 1.0s) wired to firewall commands.
//! 6. TelemetryTickPayload & TelemetryTickEvent JSON schema conformance and roundtrip integrity.

use nexus_net_lib::commands;
use nexus_net_lib::engine::telemetry::TelemetryTickPayload;
use nexus_net_lib::engine::{RollingBuffer, TelemetryEngine};
use nexus_net_lib::hal::is_physical_interface_name;
#[cfg(target_os = "linux")]
use nexus_net_lib::hal::LinuxNetworkManager;
use nexus_net_lib::hal::NetworkManager;
use nexus_net_lib::models::TelemetryTickEvent;
use tokio::task::JoinSet;

// ============================================================================
// 1. Virtual vs Physical Interface Filtering Matrix (50+ virtual names)
// ============================================================================

#[test]
fn test_matrix_50_plus_virtual_interface_names() {
    let virtual_interfaces = [
        // Loopback
        "lo", "LO", "Lo",
        // Docker bridges & interfaces
        "docker0", "docker1", "docker_gwbridge", "docker-net", "docker-test",
        // Linux bridges
        "br-0fe737d7d7f0", "br-c1a2b3c4d5e6", "br-lan", "br-wan", "br-custom",
        "br-dev", "br-storage", "br-kube", "br-testing", "br-test1",
        // Virtual Ethernet pairs
        "veth4ab458b", "veth7e70df9", "veth0", "veth1", "veth2",
        "veth_peer_a", "veth_peer_b", "veth1234567", "veth_host", "veth_guest",
        // VPN / Tunnels
        "tun0", "tun1", "tun-vpn", "tun_game", "tun99", "tun_office",
        "tap0", "tap1", "tap_bridge", "tap-test", "tap_tap",
        // Virtualization: VMware
        "vmnet0", "vmnet1", "vmnet8", "vmware-nic0", "vmware-adapter", "vmnet10",
        // Virtualization: VirtualBox
        "vboxnet0", "vboxnet1", "vboxnet2", "virtualbox-net",
        // Virtualization: Hyper-V
        "hyper-v-switch", "hyper-v-internal", "hyper-v-external",
        // Generic Virtual
        "virtual-bridge", "virtual-nic", "virtual_adapter_1",
        // WireGuard & Tailscale
        "wireguard0", "wg0_wireguard", "wireguard-us", "my-wireguard", "wireguard_corp",
        "tailscale0", "tailscale1", "tailscale_exit", "vpn-tailscale", "tailscale-node",
        // Wi-Fi Direct P2P
        "p2p-wlan0-0", "p2p-dev-wlan0", "p2p-wlan1-1",
    ];

    // Assert that our matrix contains at least 50 virtual names
    assert!(
        virtual_interfaces.len() >= 50,
        "Matrix must contain at least 50 virtual interface names, found {}",
        virtual_interfaces.len()
    );

    for iface in virtual_interfaces {
        assert!(
            !is_physical_interface_name(iface),
            "Interface '{}' MUST be classified as virtual and rejected",
            iface
        );
    }

    // Physical interfaces that must be permitted by name filter
    let physical_interfaces = [
        "eth0", "eth1", "eth2",
        "enp63s0", "enp0s31f6", "eno1", "ens33", "enp3s0",
        "wlan0", "wlan1", "wlp2s0", "wlp3s0", "wlx00e04c",
        "usb0", "usb1", "wwan0", "enx74d4dd2d5bbb",
    ];

    for iface in physical_interfaces {
        assert!(
            is_physical_interface_name(iface),
            "Interface '{}' MUST be classified as physical and permitted",
            iface
        );
    }
}

// ============================================================================
// 2. Live Host System Hardware Enumeration Validation
// ============================================================================

#[tokio::test]
async fn test_live_host_adapter_discovery_and_filtering() {
    #[cfg(target_os = "linux")]
    {
        let mgr = LinuxNetworkManager::new();
        let adapters = mgr
            .enumerate_adapters()
            .await
            .expect("Host network adapter enumeration must succeed");

        assert!(
            !adapters.is_empty(),
            "Live host adapter enumeration should discover physical hardware"
        );

        let adapter_ids: Vec<String> = adapters.iter().map(|a| a.id.clone()).collect();

        // 1. Verify virtual devices are strictly excluded
        let forbidden = ["lo", "docker0", "br-0fe737d7d7f0", "veth4ab458b", "veth7e70df9"];
        for f in forbidden {
            assert!(
                !adapter_ids.contains(&f.to_string()),
                "Live discovery MUST NOT include virtual interface '{}'",
                f
            );
        }

        // 2. Verify physical interfaces present on this host
        // wlan0 (active Wi-Fi) and enp63s0 (physical Ethernet controller)
        if std::path::Path::new("/sys/class/net/wlan0").exists() {
            assert!(
                adapter_ids.contains(&"wlan0".to_string()),
                "wlan0 must be discovered as physical adapter"
            );
            let wlan = adapters.iter().find(|a| a.id == "wlan0").unwrap();
            assert!(wlan.is_wireless, "wlan0 must have is_wireless=true");
            assert!(
                wlan.name.starts_with("Wi-Fi"),
                "wlan0 friendly name must start with Wi-Fi, got '{}'",
                wlan.name
            );
            assert!(
                wlan.is_up,
                "wlan0 is active with carrier, is_up must be true"
            );
            assert!(
                wlan.gateway.is_some(),
                "wlan0 has default route, gateway must be populated"
            );
            assert_eq!(
                wlan.gateway.as_deref(),
                Some("192.168.1.1"),
                "wlan0 gateway must match /proc/net/route"
            );
            assert!(
                wlan.ip_addresses.contains(&"192.168.1.8".to_string()),
                "wlan0 must contain assigned IP 192.168.1.8"
            );
            assert_eq!(
                wlan.current_metric, 600,
                "wlan0 metric must match 600 from /proc/net/route"
            );
            assert_eq!(
                wlan.is_default,
                Some(true),
                "wlan0 with lowest default metric must be is_default=true"
            );
        }

        if std::path::Path::new("/sys/class/net/enp63s0").exists() {
            assert!(
                adapter_ids.contains(&"enp63s0".to_string()),
                "enp63s0 must be discovered as physical adapter"
            );
            let eth = adapters.iter().find(|a| a.id == "enp63s0").unwrap();
            assert!(!eth.is_wireless, "enp63s0 is Ethernet, is_wireless=false");
            assert!(
                eth.name.starts_with("Ethernet"),
                "enp63s0 friendly name must start with Ethernet, got '{}'",
                eth.name
            );
            assert_eq!(
                eth.link_speed_mbps, 1000,
                "enp63s0 link speed fallback must be 1000 Mbps"
            );
        }
    }
}

// ============================================================================
// 3. Concurrent IPC Invocations (500 Concurrent Async Tasks)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn test_500_concurrent_ipc_invocations() {
    let engine = TelemetryEngine::get_or_init();
    engine
        .record_probe_sample("Ethernet", Some(15.0), 100_000, 50_000, 1000)
        .await;
    engine
        .record_probe_sample("Wi-Fi", Some(25.0), 50_000, 25_000, 512)
        .await;

    let mut join_set = JoinSet::new();

    // Spawn 250 tasks for get_network_adapters() and 250 tasks for get_live_metrics()
    for task_id in 0..500 {
        if task_id % 2 == 0 {
            join_set.spawn(async move {
                let res = commands::adapters::get_network_adapters().await;
                assert!(
                    res.is_ok(),
                    "get_network_adapters failed on task {}: {:?}",
                    task_id,
                    res.err()
                );
                let list = res.unwrap();
                assert!(!list.is_empty(), "get_network_adapters returned empty list");
                for adapter in &list {
                    assert!(!adapter.id.is_empty(), "adapter id must not be empty");
                    assert!(!adapter.name.is_empty(), "adapter name must not be empty");
                    assert!(
                        adapter.ip_address.is_some(),
                        "adapter ip_address must be present"
                    );
                }
            });
        } else {
            join_set.spawn(async move {
                let res = commands::telemetry::get_live_metrics().await;
                assert!(
                    res.is_ok(),
                    "get_live_metrics failed on task {}: {:?}",
                    task_id,
                    res.err()
                );
                let map = res.unwrap();
                assert!(!map.is_empty(), "get_live_metrics returned empty map");
                for (key, metric) in &map {
                    assert!(!key.is_empty(), "metric key must not be empty");
                    assert!(
                        !metric.latency_ms.is_nan(),
                        "latency_ms must not be NaN for {}",
                        key
                    );
                    assert!(
                        !metric.jitter_ms.is_nan(),
                        "jitter_ms must not be NaN for {}",
                        key
                    );
                    assert!(
                        !metric.packet_loss_pct.is_nan(),
                        "packet_loss_pct must not be NaN for {}",
                        key
                    );
                }
            });
        }
    }

    let mut completed = 0;
    while let Some(res) = join_set.join_next().await {
        res.expect("Tokio task panicked during concurrent IPC flood");
        completed += 1;
    }

    assert_eq!(completed, 500, "All 500 concurrent IPC tasks must succeed");
}

// ============================================================================
// 4. Concurrency Contention on TelemetryEngine (Reads, Writes, Flips)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn test_telemetry_engine_heavy_contention() {
    let engine = TelemetryEngine::get_or_init();
    engine
        .record_probe_sample("Wi-Fi", Some(10.0), 10_000, 5_000, 512)
        .await;
    let mut set = JoinSet::new();

    // 100 tasks recording probe samples concurrently
    for i in 0..100 {
        let eng = engine.clone();
        set.spawn(async move {
            let rtt = if i % 10 == 0 { None } else { Some((i as f64) % 40.0 + 5.0) };
            eng.record_probe_sample(
                if i % 2 == 0 { "Wi-Fi" } else { "Ethernet" },
                rtt,
                (i as u64) * 1000,
                (i as u64) * 500,
                if i % 2 == 0 { 512 } else { 1000 },
            )
            .await;
        });
    }

    // 100 tasks reading live metrics
    for _ in 0..100 {
        let eng = engine.clone();
        set.spawn(async move {
            let metrics = eng.get_live_metrics().await;
            assert!(!metrics.is_empty());
        });
    }

    // 50 tasks toggling gaming session cadence
    for i in 0..50 {
        let eng = engine.clone();
        set.spawn(async move {
            eng.set_gaming_session(i % 2 == 0);
            let _ = eng.is_gaming_session();
        });
    }

    // 50 tasks reading adapters
    for _ in 0..50 {
        let eng = engine.clone();
        set.spawn(async move {
            let adapters = eng.get_adapters().await;
            let _ = adapters.len();
        });
    }

    let mut total = 0;
    while let Some(res) = set.join_next().await {
        res.expect("Contention task panicked");
        total += 1;
    }
    assert_eq!(total, 300, "All 300 contention tasks must complete cleanly");
}

// ============================================================================
// 5. Adaptive Cadence Shift & State Transition
// ============================================================================

#[tokio::test]
async fn test_adaptive_cadence_shift_and_command_linkage() {
    let engine = TelemetryEngine::get_or_init();

    // Baseline: idle session
    engine.set_gaming_session(false);
    assert!(!engine.is_gaming_session(), "Initial state must be idle (false)");

    // Activating gaming lockdown must shift cadence to true
    let lockdown_res = commands::firewall::set_gaming_lockdown(
        Some(true),
        None,
        Some(vec!["game.exe".to_string()]),
        Some(15),
        None,
    )
    .await
    .expect("set_gaming_lockdown must succeed");

    assert!(lockdown_res.active, "Lockdown should be active");
    assert!(
        engine.is_gaming_session(),
        "TelemetryEngine session_active must be true after lockdown enabled"
    );

    // Emergency unlock must reset cadence to false
    let unlock_res = commands::firewall::emergency_unlock()
        .await
        .expect("emergency_unlock must succeed");

    assert!(unlock_res.success, "Emergency unlock should succeed");
    assert!(
        !engine.is_gaming_session(),
        "TelemetryEngine session_active must be false after emergency unlock"
    );

    // Explicit disable via set_gaming_lockdown
    commands::firewall::set_gaming_lockdown(
        Some(false),
        None,
        None,
        None,
        None,
    )
    .await
    .expect("disarming lockdown must succeed");

    assert!(
        !engine.is_gaming_session(),
        "TelemetryEngine session_active must remain false after disarm"
    );
}

// ============================================================================
// 6. TelemetryTickPayload & TelemetryTickEvent Schema Conformance
// ============================================================================

#[test]
fn test_telemetry_tick_payload_schema_conformance() {
    let payload = TelemetryTickPayload {
        adapter: "Wi-Fi".to_string(),
        latency: 14.8,
        jitter: 1.5,
        loss: 0.0,
        bytes_rx_sec: 2048000,
        bytes_tx_sec: 512000,
        throughput: 512.0,
        timestamp: 1730592000000,
    };

    // Serialize to JSON
    let json_str = serde_json::to_string(&payload).expect("Serialization must succeed");

    // Validate JSON contains all 8 required fields per PROTOCOL.md
    assert!(json_str.contains("\"adapter\":\"Wi-Fi\""));
    assert!(json_str.contains("\"latency\":14.8"));
    assert!(json_str.contains("\"jitter\":1.5"));
    assert!(json_str.contains("\"loss\":0.0"));
    assert!(json_str.contains("\"bytes_rx_sec\":2048000"));
    assert!(json_str.contains("\"bytes_tx_sec\":512000"));
    assert!(json_str.contains("\"throughput\":512.0"));
    assert!(json_str.contains("\"timestamp\":1730592000000"));

    // Roundtrip deserialization into TelemetryTickPayload
    let deserialized: TelemetryTickPayload =
        serde_json::from_str(&json_str).expect("Deserialization into payload must succeed");

    assert_eq!(deserialized.adapter, "Wi-Fi");
    assert_eq!(deserialized.latency, 14.8);
    assert_eq!(deserialized.jitter, 1.5);
    assert_eq!(deserialized.loss, 0.0);
    assert_eq!(deserialized.bytes_rx_sec, 2048000);
    assert_eq!(deserialized.bytes_tx_sec, 512000);
    assert_eq!(deserialized.throughput, 512.0);
    assert_eq!(deserialized.timestamp, 1730592000000);

    // Also verify interoperability with TelemetryTickEvent model
    let event: TelemetryTickEvent =
        serde_json::from_str(&json_str).expect("Deserialization into event must succeed");
    assert_eq!(event.adapter, "Wi-Fi");
    assert_eq!(event.latency, 14.8);
    assert_eq!(event.jitter, 1.5);
    assert_eq!(event.loss, 0.0);
    assert_eq!(event.throughput, Some(512.0));
    assert_eq!(event.timestamp, Some(1730592000000));
}

// ============================================================================
// 7. Statistical Mathematics Boundary Challenges
// ============================================================================

#[test]
fn test_rolling_buffer_adversarial_boundaries() {
    let mut buf = RollingBuffer::new(30);

    // 1. Cold start
    assert_eq!(buf.count_total(), 0);
    assert_eq!(buf.mean_latency(), 0.0);
    assert_eq!(buf.jitter_stddev(), 0.0);
    assert_eq!(buf.packet_loss_pct(), 0.0);

    // 2. Exactly 1 sample: jitter must be 0.0 (not NaN or divide by zero)
    buf.push(Some(25.0));
    assert_eq!(buf.count_total(), 1);
    assert_eq!(buf.mean_latency(), 25.0);
    assert_eq!(buf.jitter_stddev(), 0.0);
    assert_eq!(buf.packet_loss_pct(), 0.0);

    // 3. Clear buffer
    buf.clear();
    assert_eq!(buf.count_total(), 0);

    // 4. Blackout (all None): mean must saturate to 999.0
    for _ in 0..30 {
        buf.push(None);
    }
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.packet_loss_pct(), 100.0);
    assert_eq!(buf.mean_latency(), 999.0);
    assert_eq!(buf.jitter_stddev(), 0.0);

    // 5. Recovery from blackout (push 1 valid sample into 30 lost samples)
    buf.push(Some(20.0));
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.count_loss(), 29);
    let loss_expected = (29.0 / 30.0) * 100.0;
    assert!((buf.packet_loss_pct() - loss_expected).abs() < 1e-6);
    assert_eq!(buf.mean_latency(), 20.0);
    assert_eq!(buf.jitter_stddev(), 0.0);
}
