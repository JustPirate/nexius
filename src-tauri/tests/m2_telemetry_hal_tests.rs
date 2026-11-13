//! Milestone 2 Integration & Adversarial Test Suite
//! Validates Platform HAL, Unprivileged UDP Probing, RollingBuffer Math, and Telemetry Engine

use nexus_net_lib::commands;
use nexus_net_lib::engine::{
    calculate_bandwidth_rates, synthesize_dns_query_48_bytes, BandwidthSample, RollingBuffer,
    TelemetryEngine, UdpProber,
};
use nexus_net_lib::hal::{
    create_network_manager, is_physical_interface_name, MockNetworkManager, NetworkManager,
};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;

// ============================================================================
// 1. Platform HAL & Virtual Interface Filtering Tests
// ============================================================================

#[test]
fn test_hal_virtual_interface_filtering_matrix() {
    let virtual_names = [
        "lo",
        "docker0",
        "docker_gwbridge",
        "br-0fe737d7d7f0",
        "br-c1a2",
        "veth4ab458b",
        "veth74183",
        "tun0",
        "tap0",
        "wg0_wireguard",
        "tailscale0",
        "vmnet1",
        "vboxnet0",
        "p2p-wlan0-0",
        "Hyper-V Virtual Adapter",
    ];

    for name in virtual_names {
        assert!(
            !is_physical_interface_name(name),
            "Interface '{}' should be classified as virtual and filtered",
            name
        );
    }

    let physical_names = ["eth0", "enp63s0", "wlan0", "usb0", "wlp2s0"];
    for name in physical_names {
        assert!(
            is_physical_interface_name(name),
            "Interface '{}' should be classified as physical",
            name
        );
    }
}

#[tokio::test]
async fn test_hal_mock_network_manager_lifecycle() {
    let mgr = MockNetworkManager::new();
    let adapters = mgr.enumerate_adapters().await.unwrap();
    assert_eq!(adapters.len(), 3);
    assert_eq!(adapters[0].name, "Ethernet");
    assert_eq!(adapters[0].current_metric, 25);
    assert_eq!(adapters[1].name, "Wi-Fi");
    assert_eq!(adapters[1].current_metric, 10);

    // Update metric
    mgr.set_interface_metric("Ethernet", 5).await.unwrap();
    {
        let assignments = mgr.metric_assignments.lock().unwrap();
        assert_eq!(*assignments.get("Ethernet").unwrap(), 5);
    }

    // Restore baseline
    mgr.restore_default_metrics().await.unwrap();
    let assignments_restored = mgr.metric_assignments.lock().unwrap();
    assert_eq!(*assignments_restored.get("Ethernet").unwrap(), 25);
}

#[tokio::test]
async fn test_hal_mock_network_manager_error_handling() {
    let mgr = MockNetworkManager::new();
    mgr.should_fail.store(true, Ordering::SeqCst);

    let err = mgr.enumerate_adapters().await.unwrap_err();
    assert!(err.contains("Netlink enumeration failed"));

    let err_metric = mgr.set_interface_metric("Ethernet", 5).await.unwrap_err();
    assert!(err_metric.contains("Permission denied"));
}

#[tokio::test]
async fn test_hal_create_network_manager_factory() {
    let mgr = create_network_manager();
    let adapters = mgr.enumerate_adapters().await.unwrap();
    // In any environment, enumerate_adapters must return a valid list (real or mock fallback)
    assert!(!adapters.is_empty());
}

// ============================================================================
// 2. Unprivileged UDP Probing & Payload Codec Tests
// ============================================================================

#[test]
fn test_prober_rfc1035_dns_query_synthesis() {
    let query_id = 0xA1B2;
    let packet = synthesize_dns_query_48_bytes(query_id);

    // 1. Packet length must be exactly 48 bytes
    assert_eq!(packet.len(), 48);

    // 2. Transaction ID big-endian match
    assert_eq!(packet[0], 0xA1);
    assert_eq!(packet[1], 0xB2);

    // 3. Flags: standard query with recursion desired (0x0100)
    assert_eq!(packet[2], 0x01);
    assert_eq!(packet[3], 0x00);

    // 4. QDCOUNT = 1
    assert_eq!(packet[4], 0x00);
    assert_eq!(packet[5], 0x01);

    // 5. ANCOUNT = 0, NSCOUNT = 0
    assert_eq!(&packet[6..10], &[0, 0, 0, 0]);

    // 6. ARCOUNT = 1 (EDNS0)
    assert_eq!(packet[10], 0x00);
    assert_eq!(packet[11], 0x01);

    // 7. QNAME: \x0A cloudflare \x03 com \x00
    assert_eq!(&packet[12..28], b"\x0Acloudflare\x03com\x00");

    // 8. QTYPE: 0x0001 (A), QCLASS: 0x0001 (IN)
    assert_eq!(&packet[28..32], &[0x00, 0x01, 0x00, 0x01]);

    // 9. EDNS0 OPT RR Header
    assert_eq!(packet[32], 0x00); // Root name
    assert_eq!(&packet[33..35], &[0x00, 0x29]); // Type 41
    assert_eq!(&packet[35..37], &[0x10, 0x00]); // 4096 payload size
}

#[tokio::test]
async fn test_prober_execution_success_and_error_handling() {
    // 1. Successful probe with mock DNS server
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server.local_addr().unwrap();

    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let prober = UdpProber::new(client, Some(server_addr));

    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        let (len, peer) = server.recv_from(&mut buf).await.unwrap();
        let mut resp = buf;
        resp[2] |= 0x80; // QR=1
        server.send_to(&resp[..len], peer).await.unwrap();
    });

    let elapsed = prober.execute_probe().await.unwrap();
    assert!(elapsed.as_millis() < 500);
    responder.await.unwrap();

    // 2. Query ID mismatch detection
    let server_mismatch = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_mismatch_addr = server_mismatch.local_addr().unwrap();
    let client2 = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let prober2 = UdpProber::new(client2, Some(server_mismatch_addr));

    let responder_mismatch = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        let (len, peer) = server_mismatch.recv_from(&mut buf).await.unwrap();
        let mut resp = buf;
        resp[0] ^= 0xFF; // Corrupt query ID
        resp[2] |= 0x80; // QR=1
        server_mismatch.send_to(&resp[..len], peer).await.unwrap();
    });

    // Probe should reject mismatched ID (and time out waiting for matching ID)
    let res = tokio::time::timeout(Duration::from_millis(100), prober2.execute_probe()).await;
    assert!(
        res.is_err(),
        "Prober must ignore mismatched response and wait for timeout"
    );
    drop(responder_mismatch);
}

// ============================================================================
// 3. RollingBuffer & Telemetry Statistics Tests
// ============================================================================

#[test]
fn test_rolling_buffer_sliding_window_n30() {
    let mut buf = RollingBuffer::new(30);
    assert_eq!(buf.capacity, 30);
    assert_eq!(buf.count_total(), 0);
    assert_eq!(buf.mean_latency(), 0.0);
    assert_eq!(buf.jitter_stddev(), 0.0);
    assert_eq!(buf.packet_loss_pct(), 0.0);

    // Single sample
    buf.push(Some(15.5));
    assert_eq!(buf.count_total(), 1);
    assert_eq!(buf.mean_latency(), 15.5);
    assert_eq!(buf.jitter_stddev(), 0.0); // M < 2 -> 0.0

    // Fill to 30
    for i in 2..=30 {
        buf.push(Some(i as f64));
    }
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.samples[0], Some(15.5));
    assert_eq!(buf.samples[29], Some(30.0));

    // Push 31st item (evicts oldest)
    buf.push(Some(100.0));
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.samples[0], Some(2.0)); // 15.5 was evicted
    assert_eq!(buf.samples[29], Some(100.0));
}

#[test]
fn test_rolling_buffer_blackout_saturation() {
    let mut buf = RollingBuffer::new(30);
    for _ in 0..10 {
        buf.push(None);
    }
    assert_eq!(buf.count_total(), 10);
    assert_eq!(buf.count_loss(), 10);
    assert_eq!(buf.packet_loss_pct(), 100.0);
    assert_eq!(buf.mean_latency(), 999.0); // Blackout constant
    assert_eq!(buf.jitter_stddev(), 0.0);
}

#[test]
fn test_rolling_buffer_jitter_population_formula() {
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(10.0));
    buf.push(Some(20.0));
    // Mean = 15.0
    // Variance = ((10-15)^2 + (20-15)^2) / 2 = 25.0
    // Jitter = 5.0
    assert_eq!(buf.jitter_stddev(), 5.0);
}

#[test]
fn test_bandwidth_differential_calculation() {
    let t0 = Instant::now();
    let prev = BandwidthSample {
        rx_bytes: 1_000_000,
        tx_bytes: 500_000,
        timestamp: t0,
    };
    let t1 = t0 + Duration::from_millis(2000);

    let (rx, tx) = calculate_bandwidth_rates(&prev, 1_100_000, 550_000, t1);
    assert_eq!(rx, 50_000); // 100_000 / 2.0s
    assert_eq!(tx, 25_000); // 50_000 / 2.0s

    // Test zero or backward time
    let (rx_zero, tx_zero) = calculate_bandwidth_rates(&prev, 1_200_000, 600_000, t0);
    assert_eq!(rx_zero, 0);
    assert_eq!(tx_zero, 0);
}

// ============================================================================
// 4. Background Telemetry Engine & IPC Commands Tests
// ============================================================================

static M2_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn test_telemetry_engine_state_and_cadence() {
    let _guard = M2_TEST_LOCK.lock().await;
    let engine = TelemetryEngine::get_or_init();
    assert!(!engine.is_gaming_session());

    // Toggle cadence
    engine.set_gaming_session(true);
    assert!(engine.is_gaming_session());

    engine.set_gaming_session(false);
    assert!(!engine.is_gaming_session());

    // Record probe samples
    engine
        .record_probe_sample("Wi-Fi", Some(10.0), 100_000, 50_000, 512)
        .await;
    engine
        .record_probe_sample("Wi-Fi", Some(12.0), 200_000, 100_000, 512)
        .await;

    let metrics = engine.get_live_metrics().await;
    let wifi_metric = metrics.get("Wi-Fi").expect("Wi-Fi metric must exist");
    assert_eq!(wifi_metric.latency_ms, 11.0);
    assert_eq!(wifi_metric.packet_loss_pct, 0.0);
    assert_eq!(wifi_metric.throughput_mbps, Some(512.0));
}

#[tokio::test]
async fn test_commands_live_wiring() {
    let _guard = M2_TEST_LOCK.lock().await;
    nexus_net_lib::hal::set_network_manager_override(Some(std::sync::Arc::new(
        nexus_net_lib::hal::mock::MockNetworkManager::new(),
    )));
    let adapters = commands::adapters::get_network_adapters().await.unwrap();
    assert!(!adapters.is_empty());
    assert_eq!(adapters[0].name, "Ethernet");

    let engine = nexus_net_lib::engine::TelemetryEngine::get_or_init();
    engine
        .record_probe_sample("Wi-Fi", Some(10.0), 100_000, 50_000, 512)
        .await;
    engine
        .record_probe_sample("Wi-Fi", Some(12.0), 200_000, 100_000, 512)
        .await;
    engine
        .record_probe_sample("Ethernet", Some(20.0), 200_000, 100_000, 1000)
        .await;
    let metrics = commands::telemetry::get_live_metrics().await.unwrap();
    assert!(metrics.contains_key("Wi-Fi"));
    assert!(metrics.contains_key("Ethernet"));
}
