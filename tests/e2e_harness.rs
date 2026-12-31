//! End-to-End System Harness and Integration Sanity Suite
//! Tests cross-cutting system workflows against real Nexus Net engines and HALs.

#[path = "test_helpers.rs"]
mod test_helpers;

use std::collections::HashMap;
use std::time::{Duration, Instant};
use test_helpers::*;
use tokio::net::UdpSocket;

#[tokio::test]
async fn test_harness_initialization() {
    let harness = TestHarness::new();
    assert!(!harness.fw_mgr.is_lockdown_active().await);
    let adapters = harness
        .net_mgr
        .enumerate_adapters()
        .await
        .expect("Failed to enumerate host adapters");
    for ad in &adapters {
        assert!(!ad.id.is_empty());
        assert!(!ad.name.is_empty());
    }
    let procs = harness
        .proc_watcher
        .list_running_processes()
        .await
        .expect("Process enumeration must succeed");
    assert!(!procs.is_empty());
}

#[tokio::test]
async fn test_full_e2e_lifecycle_pipeline() {
    let harness = TestHarness::new();

    // 1. Adapter Discovery (real OS)
    let adapters = harness.net_mgr.enumerate_adapters().await.unwrap();
    for ad in &adapters {
        assert!(is_physical_interface_name(&ad.id));
    }

    // 2. Real loopback UDP probing feeding RollingBuffer
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server.local_addr().unwrap();
    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        for _ in 0..3 {
            if let Ok((len, peer)) = server.recv_from(&mut buf).await {
                let mut resp = buf;
                resp[2] |= 0x80;
                let _ = server.send_to(&resp[..len], peer).await;
            }
        }
    });

    for _ in 0..3 {
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let prober = UdpProber::new(client, Some(server_addr));
        let rtt = prober.execute_probe().await.unwrap();
        harness.feed_probe_sample("Ethernet", Some(rtt.as_secs_f64() * 1000.0));
    }
    responder.await.unwrap();
    for _ in 0..3 {
        harness.feed_probe_sample("Wi-Fi", Some(35.0));
    }

    // 3. Evaluate Optimal Route (Lowest Latency) on real scoring engine
    let eth_m = harness.get_metrics("Ethernet").unwrap();
    let wifi_m = harness.get_metrics("Wi-Fi").unwrap();
    assert!(eth_m.latency_ms < wifi_m.latency_ms);

    let (eth_score, _) = score_composite(
        RouteGoal::Latency,
        eth_m.latency_ms,
        eth_m.jitter_ms,
        eth_m.packet_loss_pct,
        1000,
    );
    let (wifi_score, _) = score_composite(
        RouteGoal::Latency,
        wifi_m.latency_ms,
        wifi_m.jitter_ms,
        wifi_m.packet_loss_pct,
        512,
    );
    assert!(
        eth_score > wifi_score,
        "Ethernet should outscore Wi-Fi for lowest latency"
    );

    // 4. Unprivileged privilege enforcement check on Linux
    #[cfg(target_os = "linux")]
    if !LinuxNetworkManager::has_net_admin_capability() {
        if let Some(ad) = adapters.first() {
            assert!(harness
                .net_mgr
                .set_interface_metric(&ad.name, 5)
                .await
                .is_err());
        }
        assert!(harness
            .fw_mgr
            .apply_lockdown(None, &["cs2".to_string()])
            .await
            .is_err());
    }

    // 5. Watchdog heartbeat state machine
    let now = Instant::now();
    let mut wd = harness.watchdog.lock().unwrap();
    wd.arm(now, 900);
    wd.heartbeat_pulse(now);
    assert!(!wd.tick_check(now));
    wd.emergency_unlock();
    assert!(wd.emergency_flushed);
}

#[tokio::test]
async fn test_e2e_json_payload_interoperability() {
    let raw = r#"{
        "enabled": true,
        "allowed_executables": ["valorant.exe", "RiotClientServices.exe"],
        "timeout_minutes": 15
    }"#;
    let req: LockdownRequest = serde_json::from_str(raw).expect("Failed deserialization");
    assert_eq!(req.enabled, Some(true));
    assert_eq!(req.timeout_minutes, Some(15));
    assert_eq!(req.allowed_executables.len(), 2);
}

#[tokio::test]
async fn test_e2e_event_serialization() {
    let tick = TelemetryTickEvent {
        adapter: "Wi-Fi".to_string(),
        latency: 14.5,
        jitter: 1.2,
        loss: 0.0,
        throughput: Some(512.0),
        timestamp: Some(1_735_689_600),
    };
    let json_str = serde_json::to_string(&tick).unwrap();
    assert!(json_str.contains("\"adapter\":\"Wi-Fi\""));
    assert!(json_str.contains("\"latency\":14.5"));
}

#[tokio::test]
async fn test_e2e_hal_error_resilience() {
    let harness = TestHarness::new();
    // Unknown adapter tuning/metric/lockdown must fail explicitly
    assert!(harness
        .adapter_tuner
        .get_advanced_properties("nonexistent_iface_999")
        .await
        .is_err());
    assert!(harness
        .net_mgr
        .set_interface_metric("nonexistent_iface_999", 5)
        .await
        .is_err());
    #[cfg(target_os = "linux")]
    if !LinuxNetworkManager::has_net_admin_capability() {
        assert!(harness
            .fw_mgr
            .enable_lockdown(&["game.exe".to_string()])
            .await
            .is_err());
    }
}

#[tokio::test]
async fn test_e2e_dns_probe_packet_integrity() {
    let packet = synthesize_dns_query_48_bytes(0x1337);
    assert_eq!(packet.len(), 48);
    assert_eq!(packet[0], 0x13);
    assert_eq!(packet[1], 0x37);
    assert_eq!(&packet[12..28], b"\x0Acloudflare\x03com\x00");
}

#[tokio::test]
async fn test_e2e_virtual_interface_filtering_matrix() {
    assert!(is_physical_interface_name("eth0"));
    assert!(is_physical_interface_name("enp63s0"));
    assert!(is_physical_interface_name("wlan0"));
    assert!(is_physical_interface_name("wlp4s0"));
    assert!(!is_physical_interface_name("lo"));
    assert!(!is_physical_interface_name("docker0"));
    assert!(!is_physical_interface_name("br-1234"));
    assert!(!is_physical_interface_name("vethabcd"));
    assert!(!is_physical_interface_name("tun0"));
    assert!(!is_physical_interface_name("tap1"));
    assert!(!is_physical_interface_name("wg0_wireguard"));
}

#[tokio::test]
async fn test_e2e_concurrent_telemetry_probes() {
    let harness = std::sync::Arc::new(TestHarness::new());
    let mut handles = vec![];

    for i in 0..10 {
        let h_clone = harness.clone();
        handles.push(tokio::spawn(async move {
            h_clone.feed_probe_sample("Ethernet", Some(10.0 + i as f64));
        }));
    }

    for h in handles {
        h.await.unwrap();
    }

    let eth_m = harness.get_metrics("Ethernet").unwrap();
    assert!(eth_m.latency_ms >= 10.0 && eth_m.latency_ms <= 20.0);
    assert_eq!(eth_m.packet_loss_pct, 0.0);
}

#[tokio::test]
async fn test_e2e_emergency_unlock_command_and_persistence() {
    {
        let _guard = TempConfigDirGuard::new("e2e");
        let mut cfg = AppConfig::default();
        cfg.optimizer_goal = "balanced".to_string();
        cfg.save_to_disk().unwrap();
        let loaded = AppConfig::load_from_disk().unwrap();
        assert_eq!(loaded.optimizer_goal, "balanced");
    }

    let unlock = commands::firewall::emergency_unlock().await.unwrap();
    assert!(unlock.cleared);
    assert!(unlock.success);

    // Evaluate route with explicit fixture map
    let adapters = vec![
        make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 25),
        make_adapter_fixture("wlan0", "Wi-Fi", true, true, 512, 10),
    ];
    let mut metrics = HashMap::new();
    metrics.insert(
        "Ethernet".to_string(),
        make_metric_fixture(20.0, 1.5, 0.0, Some(1000.0)),
    );
    metrics.insert(
        "Wi-Fi".to_string(),
        make_metric_fixture(9.2, 1.1, 0.0, Some(512.0)),
    );
    let res = evaluate_candidate_routes(RouteGoal::Latency, &adapters, &metrics, Some("Ethernet"));
    assert_eq!(res.recommended_adapter, "Wi-Fi");
    assert!(res.should_switch);
}

#[tokio::test]
async fn test_e2e_scoring_rationale_dispatch() {
    let exp_lat = generate_explanation("Wi-Fi", RouteGoal::Latency, 15.2, 1.1, 0.0, 512);
    assert!(exp_lat.contains("latency-first"));
    assert!(exp_lat.contains("15.2 ms RTT"));

    let exp_tp = generate_explanation("Ethernet", RouteGoal::Throughput, 10.0, 0.5, 0.0, 1000);
    assert!(exp_tp.contains("1 Gbps"));
    assert!(exp_tp.contains("highest measured throughput"));
}

#[test]
fn test_e2e_daemon_switch_flow() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 60);
    scores.insert("Wi-Fi".to_string(), 90);
    assert!(daemon.evaluate_switch(t0, &scores).is_none());
    let switched = daemon
        .evaluate_switch(t0 + Duration::from_secs(5), &scores)
        .unwrap();
    assert_eq!(switched.0, "Ethernet");
    assert_eq!(switched.1, "Wi-Fi");
}
