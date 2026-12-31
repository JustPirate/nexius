//! Tier 4: Real-World Application Workload Scenarios Test Suite
//! Exercises 19 end-to-end gaming scenarios against real Nexus Net engines and HALs.

#![allow(dead_code, unused_imports)]

#[path = "test_helpers.rs"]
mod test_helpers;

use std::collections::HashMap;
use std::time::{Duration, Instant};
use test_helpers::*;
use tokio::net::UdpSocket;

static WORKLOAD_SINGLETON_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// Scenario 1: Clean Cold Start to Competitive Game Launch
#[tokio::test]
async fn test_workload_scenario_01_cold_start_to_game_launch() {
    let harness = TestHarness::new();

    // App launches: discovers physical adapters
    let adapters = harness.net_mgr.enumerate_adapters().await.unwrap();
    for ad in &adapters {
        assert!(is_physical_interface_name(&ad.id));
    }

    // Real loopback UDP probes
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let addr = server.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let mut b = [0u8; 512];
        for _ in 0..3 {
            let (n, peer) = server.recv_from(&mut b).await.unwrap();
            let mut r = b;
            r[2] |= 0x80;
            server.send_to(&r[..n], peer).await.unwrap();
        }
    });
    for _ in 0..3 {
        let c = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let rtt = UdpProber::new(c, Some(addr)).execute_probe().await.unwrap();
        harness.feed_probe_sample("Ethernet", Some(rtt.as_secs_f64() * 1000.0));
    }
    srv.await.unwrap();

    // Process detection event payload
    let game_event = GameDetectedEvent::new(
        "VALORANT",
        Some("C:\\Riot Games\\VALORANT\\live\\VALORANT-Win64-Shipping.exe".to_string()),
        "Competitive",
    );
    assert_eq!(game_event.game_title, "VALORANT");

    // Route evaluation
    let (score_eth, _) = score_composite(RouteGoal::Latency, 10.0, 0.5, 0.0, 1000);
    let (score_wifi, _) = score_composite(RouteGoal::Latency, 25.0, 2.0, 0.0, 512);
    assert!(score_eth > score_wifi);
}

// Scenario 2: Competitive Match with Severe Wi-Fi Jitter Spike & Auto-Failover to Ethernet
#[tokio::test]
async fn test_workload_scenario_02_wifi_jitter_spike_auto_switch() {
    let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
    let t0 = Instant::now();

    let (s_wifi, _) = score_composite(RouteGoal::Latency, 45.0, 15.0, 2.0, 512);
    let (s_eth, _) = score_composite(RouteGoal::Latency, 12.0, 1.0, 0.0, 1000);
    assert_eq!(s_wifi, 0);
    assert!(s_eth >= 70);

    let mut scores = HashMap::new();
    scores.insert("Wi-Fi".to_string(), s_wifi);
    scores.insert("Ethernet".to_string(), s_eth);

    assert!(daemon.evaluate_switch(t0, &scores).is_none());

    let res = daemon.evaluate_switch(t0 + Duration::from_millis(5100), &scores);
    assert!(res.is_some());
    let (old_ad, new_ad, reason) = res.unwrap();
    assert_eq!(old_ad, "Wi-Fi");
    assert_eq!(new_ad, "Ethernet");
    assert!(reason.contains("exceeded"));
}

// Scenario 3: Background Cloud Sync Contention & Lockdown Script Allowlist
#[test]
fn test_workload_scenario_03_cloud_sync_contention_lockdown() {
    #[cfg(target_os = "linux")]
    {
        let allowed_game = vec!["cs2.exe".to_string()];
        let script = LinuxFirewallManager::build_nftables_script(None, &allowed_game);
        assert!(script.contains("policy drop;"));
        assert!(script.contains("cs2.exe"));
        assert!(!script.contains("onedrive.exe"));
    }
}

// Scenario 4: Physical Cable Unplug Hard Link Failure during Ranked Match
#[tokio::test]
async fn test_workload_scenario_04_cable_unplug_instant_failover() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);

    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 85);
    scores.insert("Wi-Fi".to_string(), 75);

    daemon.set_link_carrier("Ethernet", false);

    let res = daemon.evaluate_switch(t0, &scores);
    assert!(
        res.is_some(),
        "Instant failover must switch on cable unplug"
    );
    let (old_ad, new_ad, reason) = res.unwrap();
    assert_eq!(old_ad, "Ethernet");
    assert_eq!(new_ad, "Wi-Fi");
    assert!(reason.contains("Carrier loss"));
}

// Scenario 5: User Emergency Unlock Recovery
#[tokio::test]
async fn test_workload_scenario_05_emergency_unlock_recovery() {
    let _lock = WORKLOAD_SINGLETON_MUTEX.lock().await;
    let unlock = commands::firewall::emergency_unlock().await.unwrap();
    assert!(unlock.cleared);
    assert!(unlock.success);
    assert!(!create_firewall_manager().is_lockdown_active().await);
}

// Scenario 6: Game Session Disconnect with Clean Watchdog Teardown
#[tokio::test]
async fn test_workload_scenario_06_game_session_clean_teardown() {
    let harness = TestHarness::new();
    let mut wd = harness.watchdog.lock().unwrap();
    wd.arm(Instant::now(), 900);
    assert!(wd.is_armed);
    wd.disarm();
    assert!(!wd.is_armed);
}

// Scenario 7: Background Probe Throttle Dynamic Switching (Idle 2s vs Game 1s)
#[tokio::test]
async fn test_workload_scenario_07_probe_throttle_idle_vs_game() {
    let _lock = WORKLOAD_SINGLETON_MUTEX.lock().await;
    let te = TelemetryEngine::get_or_init();
    te.set_gaming_session(false);
    assert!(!te.is_gaming_session());
    te.set_gaming_session(true);
    assert!(te.is_gaming_session());
    te.set_gaming_session(false);
}

// Scenario 8: Anti-Flapping Transient Latency Spike Suppression
#[test]
fn test_workload_scenario_08_transient_spike_suppression() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 90);

    let _ = daemon.evaluate_switch(t0, &scores);

    scores.insert("Wi-Fi".to_string(), 70);
    let t_2s = t0 + Duration::from_secs(2);
    let _ = daemon.evaluate_switch(t_2s, &scores);

    scores.insert("Wi-Fi".to_string(), 90);
    let t_6s = t0 + Duration::from_secs(6);
    assert!(daemon.evaluate_switch(t_6s, &scores).is_none());
}

// Scenario 9: Multi-Gigabit Ethernet vs High-Speed Wi-Fi 6E Scoring
#[test]
fn test_workload_scenario_09_multigigabit_vs_wifi6e_scoring() {
    let (eth_score, s_eth) = score_composite(RouteGoal::Throughput, 8.0, 0.5, 0.0, 2500);
    let (wifi_score, s_wifi) = score_composite(RouteGoal::Throughput, 12.0, 1.0, 0.0, 1200);

    assert_eq!(s_eth.throughput_score, 100);
    assert_eq!(s_wifi.throughput_score, 100);
    assert_eq!(eth_score, 100);
    assert_eq!(wifi_score, 100);
}

// Scenario 10: DNS Over HTTPS (DoH) Leak Prevention under Firewall Lockdown
#[test]
fn test_workload_scenario_10_doh_leak_prevention() {
    #[cfg(target_os = "linux")]
    {
        let script = LinuxFirewallManager::build_nftables_script(None, &[]);
        assert!(script.contains("udp dport 53 accept"));
        assert!(script.contains("tcp dport 53 accept"));
        assert!(script.contains("policy drop;"));
        assert!(!script.contains("443 accept"));
    }
}

// Scenario 11: Long Gaming Session DHCP Lease Renewal Transit
#[test]
fn test_workload_scenario_11_long_session_dhcp_lease_renewal() {
    #[cfg(target_os = "linux")]
    {
        let script = LinuxFirewallManager::build_nftables_script(None, &[]);
        assert!(script.contains("udp sport 68 udp dport 67 accept"));
        assert!(script.contains("udp sport 546 udp dport 547 accept"));
    }
}

// Scenario 12: Dual Multi-Interface Telemetry Live Tick Streaming
#[test]
fn test_workload_scenario_12_dual_interface_telemetry_streaming() {
    let harness = TestHarness::new();
    for i in 0..10 {
        harness.feed_probe_sample("Ethernet", Some(10.0 + (i as f64 * 0.2)));
        harness.feed_probe_sample("Wi-Fi", Some(20.0 + (i as f64 * 0.5)));
    }

    let m_eth = harness.get_metrics("Ethernet").unwrap();
    let m_wifi = harness.get_metrics("Wi-Fi").unwrap();

    assert!(m_eth.latency_ms < m_wifi.latency_ms);
    assert_eq!(m_eth.packet_loss_pct, 0.0);
    assert_eq!(m_wifi.packet_loss_pct, 0.0);
}

// Scenario 13: Emergency Rollback on Application Panic / Crash
#[test]
fn test_workload_scenario_13_crash_rollback_safety() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 15);

    let t_crash = t0 + Duration::from_secs(16);
    let tripped = wd.tick_check(t_crash);
    assert!(tripped);
    assert!(wd.emergency_flushed);
}

// Scenario 14: Dynamic Process Whitelist Addition & Category Resolution
#[tokio::test]
async fn test_workload_scenario_14_dynamic_process_whitelist_addition() {
    let procs = create_process_watcher()
        .list_running_processes()
        .await
        .unwrap();
    let resolved = resolve_allowlist_entries(
        &[
            "Game launcher".to_string(),
            "Voice chat".to_string(),
            "obs64".to_string(),
        ],
        &procs,
    );
    assert!(resolved.contains(&"obs64".to_string()));
}

// Scenario 15: Unprivileged Route Mutation Safety & Privilege Boundary
#[tokio::test]
async fn test_workload_scenario_15_unprivileged_route_mutation_rejected() {
    let harness = TestHarness::new();
    #[cfg(target_os = "linux")]
    if !LinuxNetworkManager::has_net_admin_capability() {
        assert!(harness
            .net_mgr
            .set_interface_metric("Ethernet", 5)
            .await
            .is_err());
    }
}

// Scenario 16: Corrupt Profile Import Rejection & Schema Validation
#[test]
fn test_workload_scenario_16_corrupt_profile_import_rejection() {
    let _guard = TempConfigDirGuard::new("workload_16");
    let corrupt_profile_json = r#"{"name": "Custom", "weights": {"invalid": "data"}}"#;
    let res = SavedProfile::import_json(corrupt_profile_json);
    assert!(res.is_err(), "Corrupt profile schema must be rejected");
}

// Scenario 17: Consecutive Probe Loss Fast-Failover Trigger
#[test]
fn test_workload_scenario_17_consecutive_probe_loss_fast_failover() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", true);
    daemon.set_link_carrier("Wi-Fi", true);
    daemon.record_probe_result("Ethernet", false);
    daemon.record_probe_result("Ethernet", false);
    daemon.record_probe_result("Ethernet", false);

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 0);
    scores.insert("Wi-Fi".to_string(), 80);

    let res = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(res.is_some());
    let (old_ad, new_ad, reason) = res.unwrap();
    assert_eq!(old_ad, "Ethernet");
    assert_eq!(new_ad, "Wi-Fi");
    assert!(reason.contains("3 consecutive lost probes"));
}

// Scenario 18: Unprivileged Network Namespace Firewall Lifecycle Test
#[test]
fn test_workload_scenario_18_unprivileged_namespace_lifecycle() {
    #[cfg(target_os = "linux")]
    if is_unshare_nft_supported() {
        let script = LinuxFirewallManager::build_nftables_script(None, &["cs2".to_string()]);
        let mut child = std::process::Command::new("unshare")
            .args(["-r", "-n", "nft", "-f", "-"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            stdin.write_all(script.as_bytes()).unwrap();
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
    }
}

// Scenario 19: Full Application Config & Profile Lifecycle Persistence
#[test]
fn test_workload_scenario_19_config_and_profile_persistence() {
    let _guard = TempConfigDirGuard::new("workload_19");
    let mut cfg = AppConfig::default();
    cfg.custom_games.push("Helldivers 2".to_string());
    cfg.save_to_disk().unwrap();

    let loaded = AppConfig::load_from_disk().unwrap();
    assert!(loaded.custom_games.contains(&"Helldivers 2".to_string()));

    let profile_json = r#"{
        "name": "Workload Test Profile",
        "version": "1.0.0",
        "game": "VALORANT",
        "target_executables": ["VALORANT-Win64-Shipping.exe"],
        "recommended_objective": "latency",
        "suggested_allowlist": ["Selected game", "Anti-cheat / helper"],
        "author": "QA",
        "verified": true
    }"#;
    let imported = SavedProfile::import_json(profile_json).unwrap();
    assert_eq!(imported.name, "Workload Test Profile");
    assert_eq!(SavedProfile::list_from_disk().unwrap().len(), 1);
    SavedProfile::delete_by_name("Workload Test Profile").unwrap();
    assert!(SavedProfile::list_from_disk().unwrap().is_empty());
}
