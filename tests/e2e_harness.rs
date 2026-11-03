//! End-to-End System Harness and Integration Sanity Suite
//! Tests cross-cutting system workflows and verifies the full lifecycle of Nexus Net.

#[path = "test_helpers.rs"]
mod test_helpers;

use test_helpers::*;
use std::time::Instant;

#[tokio::test]
async fn test_harness_initialization() {
    let harness = TestHarness::new();
    assert!(!harness.fw_mgr.is_lockdown_active().await);
    let adapters = harness.net_mgr.enumerate_adapters().await.expect("Failed to enumerate");
    assert_eq!(adapters.len(), 3);
    assert_eq!(adapters[0].name, "Ethernet");
    assert_eq!(adapters[1].name, "Wi-Fi");
    assert_eq!(adapters[2].name, "USB Tethering");
}

#[tokio::test]
async fn test_full_e2e_lifecycle_pipeline() {
    let harness = TestHarness::new();

    // 1. Adapter Discovery
    let adapters = harness.net_mgr.enumerate_adapters().await.unwrap();
    assert!(adapters.iter().any(|a| a.name == "Ethernet" && a.is_active));
    assert!(adapters.iter().any(|a| a.name == "Wi-Fi" && a.is_active));

    // 2. Feed probe samples: Ethernet gets low ping, Wi-Fi gets higher ping
    for _ in 0..10 {
        harness.feed_probe_sample("Ethernet", Some(12.0));
        harness.feed_probe_sample("Wi-Fi", Some(35.0));
    }

    // 3. Compute Metrics
    let eth_m = harness.get_metrics("Ethernet").unwrap();
    let wifi_m = harness.get_metrics("Wi-Fi").unwrap();
    assert!((eth_m.latency_ms - 12.0).abs() < 1e-6);
    assert!((wifi_m.latency_ms - 35.0).abs() < 1e-6);

    // 4. Evaluate Optimal Route (Lowest Latency)
    let (eth_score, _) = score_composite("latency", eth_m.latency_ms, eth_m.jitter_ms, eth_m.packet_loss_pct, 1000);
    let (wifi_score, _) = score_composite("latency", wifi_m.latency_ms, wifi_m.jitter_ms, wifi_m.packet_loss_pct, 512);
    assert!(eth_score > wifi_score, "Ethernet should outscore Wi-Fi for lowest latency");

    // 5. Apply Preferred Route
    harness.net_mgr.set_interface_metric("Ethernet", 5).await.unwrap();
    let assigned = harness.net_mgr.metric_assignments.lock().unwrap();
    assert_eq!(assigned.get("Ethernet"), Some(&5));
    drop(assigned);

    // 6. Enable Gaming Lockdown with Watchdog
    let allowed_apps = vec!["cs2.exe".to_string(), "discord.exe".to_string()];
    harness.fw_mgr.enable_lockdown(&allowed_apps).await.unwrap();
    assert!(harness.fw_mgr.is_lockdown_active().await);

    let handles = harness.fw_mgr.rule_handles.lock().unwrap();
    assert_eq!(handles.len(), 2);
    assert!(handles.contains_key("cs2.exe"));
    drop(handles);

    // 7. Watchdog Heartbeat pulse
    let now = Instant::now();
    let mut wd = harness.watchdog.lock().unwrap();
    wd.arm(now, 900); // 15 mins
    wd.heartbeat_pulse(now);
    assert!(!wd.tick_check(now));
    drop(wd);

    // 8. Emergency Unlock cleans up firewall and metrics
    harness.fw_mgr.emergency_flush().await.unwrap();
    harness.net_mgr.restore_default_metrics().await.unwrap();
    assert!(!harness.fw_mgr.is_lockdown_active().await);

    let restored = harness.net_mgr.metric_assignments.lock().unwrap();
    assert_eq!(restored.get("Ethernet"), Some(&25));
}

#[tokio::test]
async fn test_e2e_json_payload_interoperability() {
    let req = SetGamingLockdownRequest {
        enabled: true,
        allowed_executables: vec!["valorant.exe".to_string(), "riotclient.exe".to_string()],
        timeout_minutes: 15,
    };
    let serialized = serde_json::to_string(&req).expect("Failed serialization");
    let deserialized: SetGamingLockdownRequest = serde_json::from_str(&serialized).expect("Failed deserialization");
    assert_eq!(req, deserialized);
}

#[tokio::test]
async fn test_e2e_event_serialization() {
    let tick = TelemetryTickEvent {
        adapter: "Wi-Fi".to_string(),
        latency: 14.5,
        jitter: 1.2,
        loss: 0.0,
        bytes_rx_sec: 1048576,
        bytes_tx_sec: 262144,
        timestamp: 1793200000,
    };
    let json_str = serde_json::to_string(&tick).unwrap();
    assert!(json_str.contains("\"adapter\":\"Wi-Fi\""));
    assert!(json_str.contains("\"latency\":14.5"));
}

#[tokio::test]
async fn test_e2e_mock_error_resilience() {
    let harness = TestHarness::new();
    harness.net_mgr.should_fail.store(true, std::sync::atomic::Ordering::SeqCst);
    let err = harness.net_mgr.enumerate_adapters().await;
    assert!(err.is_err());
    assert!(err.unwrap_err().contains("EPERM"));

    harness.fw_mgr.should_fail.store(true, std::sync::atomic::Ordering::SeqCst);
    let fw_err = harness.fw_mgr.enable_lockdown(&["game.exe".to_string()]).await;
    assert!(fw_err.is_err());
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
async fn test_e2e_emergency_unlock_idempotence() {
    let harness = TestHarness::new();
    // Flush when not active
    harness.fw_mgr.emergency_flush().await.unwrap();
    assert_eq!(harness.fw_mgr.emergency_flush_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Flush again
    harness.fw_mgr.emergency_flush().await.unwrap();
    assert_eq!(harness.fw_mgr.emergency_flush_calls.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[tokio::test]
async fn test_e2e_scoring_rationale_dispatch() {
    let exp_lat = generate_explanation("Wi-Fi", "latency", 15.2, 1.1, 0.0, 512);
    assert!(exp_lat.contains("latency-first"));
    assert!(exp_lat.contains("15.2 ms RTT"));

    let exp_tp = generate_explanation("Ethernet", "throughput", 10.0, 0.5, 0.0, 1000);
    assert!(exp_tp.contains("1 Gbps"));
    assert!(exp_tp.contains("highest sample throughput"));
}
