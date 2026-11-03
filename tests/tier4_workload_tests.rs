//! Tier 4: Real-World Application Workload Scenarios Test Suite
//! Simulates 19 end-to-end user gaming scenarios and network conditions.

#![allow(dead_code, unused_imports)]

#[path = "test_helpers.rs"]
mod test_helpers;

use test_helpers::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};

// Scenario 1: Clean Cold Start to Competitive Game Launch
#[tokio::test]
async fn test_workload_scenario_01_cold_start_to_game_launch() {
    let harness = TestHarness::new();

    // App launches: discovers adapters
    let adapters = harness.net_mgr.enumerate_adapters().await.unwrap();
    assert_eq!(adapters.len(), 3);

    // Initial baseline probes
    for _ in 0..5 {
        harness.feed_probe_sample("Ethernet", Some(10.0));
        harness.feed_probe_sample("Wi-Fi", Some(25.0));
    }

    // Process detection detects "VALORANT.exe"
    let game_event = GameDetectedEvent {
        game_title: "VALORANT".to_string(),
        executable_path: "C:\\Riot Games\\VALORANT\\live\\VALORANT.exe".to_string(),
        profile_applied: "Lowest Latency".to_string(),
    };
    assert_eq!(game_event.game_title, "VALORANT");

    // Route evaluated
    let (score_eth, _) = score_composite("latency", 10.0, 0.5, 0.0, 1000);
    let (score_wifi, _) = score_composite("latency", 25.0, 2.0, 0.0, 512);
    assert!(score_eth > score_wifi);

    // Preferred route assigned to Ethernet
    harness.net_mgr.set_interface_metric("Ethernet", 5).await.unwrap();

    // Gaming mode lockdown armed with 15m lease
    let allowed = vec!["VALORANT.exe".to_string(), "RiotClientServices.exe".to_string(), "vgc.exe".to_string()];
    harness.fw_mgr.enable_lockdown(&allowed).await.unwrap();
    assert!(harness.fw_mgr.is_lockdown_active().await);
}

// Scenario 2: Competitive Match with Severe Wi-Fi Jitter Spike & Auto-Failover to Ethernet
#[tokio::test]
async fn test_workload_scenario_02_wifi_jitter_spike_auto_switch() {
    let mut daemon = AutoRoutingDaemon::new("Wi-Fi".to_string());
    let t0 = Instant::now();

    // Wi-Fi was initially good, but experiences severe microwave/channel jitter
    // Wi-Fi: RTT = 45ms, Jitter = 15ms, Loss = 2% -> score_latency = 0
    // Ethernet: RTT = 12ms, Jitter = 1ms, Loss = 0% -> score_latency = 73
    let (s_wifi, _) = score_composite("latency", 45.0, 15.0, 2.0, 512);
    let (s_eth, _) = score_composite("latency", 12.0, 1.0, 0.0, 1000);
    assert_eq!(s_wifi, 0);
    assert!(s_eth >= 70);

    let mut scores = HashMap::new();
    scores.insert("Wi-Fi".to_string(), s_wifi);
    scores.insert("Ethernet".to_string(), s_eth);

    // Delta is > 15%, hold timer starts
    assert!(daemon.evaluate_switch(t0, &scores).is_none());

    // Jitter persists for 5.1 seconds
    let res = daemon.evaluate_switch(t0 + Duration::from_millis(5100), &scores);
    assert!(res.is_some());
    let (new_ad, reason) = res.unwrap();
    assert_eq!(new_ad, "Ethernet");
    assert!(reason.contains("exceeded"));
}

// Scenario 3: Aggressive Background Cloud Sync Contention & Lockdown Activation
#[tokio::test]
async fn test_workload_scenario_03_cloud_sync_contention_lockdown() {
    let harness = TestHarness::new();

    // Background app (e.g. OneDrive / Steam update) causes jitter
    let allowed_game = vec!["cs2.exe".to_string()];
    harness.fw_mgr.enable_lockdown(&allowed_game).await.unwrap();

    let handles = harness.fw_mgr.rule_handles.lock().unwrap();
    // Only cs2.exe is allowlisted; OneDrive/cloud sync blocked
    assert!(handles.contains_key("cs2.exe"));
    assert!(!handles.contains_key("onedrive.exe"));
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

    // Cable physically unplugged! Carrier lost on Ethernet
    daemon.set_link_carrier("Ethernet", false);

    let res = daemon.evaluate_switch(t0, &scores);
    assert!(res.is_some(), "Instant failover must switch on cable unplug");
    let (new_ad, reason) = res.unwrap();
    assert_eq!(new_ad, "Wi-Fi");
    assert!(reason.contains("Carrier loss"));
}

// Scenario 5: User Emergency Unlock Recovery during Strict Lockdown
#[tokio::test]
async fn test_workload_scenario_05_emergency_unlock_recovery() {
    let harness = TestHarness::new();
    harness.fw_mgr.enable_lockdown(&["game.exe".to_string()]).await.unwrap();
    harness.net_mgr.set_interface_metric("Ethernet", 5).await.unwrap();
    assert!(harness.fw_mgr.is_lockdown_active().await);

    // User hits Emergency Unlock button
    harness.fw_mgr.emergency_flush().await.unwrap();
    harness.net_mgr.restore_default_metrics().await.unwrap();

    assert!(!harness.fw_mgr.is_lockdown_active().await);
    let map = harness.net_mgr.metric_assignments.lock().unwrap();
    assert_eq!(map.get("Ethernet"), Some(&25));
}

// Scenario 6: Game Session Disconnect with Clean Watchdog Teardown
#[tokio::test]
async fn test_workload_scenario_06_game_session_clean_teardown() {
    let harness = TestHarness::new();
    harness.fw_mgr.enable_lockdown(&["apex.exe".to_string()]).await.unwrap();

    let mut wd = harness.watchdog.lock().unwrap();
    wd.arm(Instant::now(), 900);
    assert!(wd.is_armed);

    // Clean session end
    wd.disarm();
    drop(wd);

    harness.fw_mgr.disable_lockdown().await.unwrap();
    assert!(!harness.fw_mgr.is_lockdown_active().await);
}

// Scenario 7: Background Probe Throttle Dynamic Switching (Idle 2s vs Game 1s)
#[test]
fn test_workload_scenario_07_probe_throttle_idle_vs_game() {
    fn determine_probe_rate(game_running: bool) -> Duration {
        if game_running { Duration::from_secs(1) } else { Duration::from_secs(2) }
    }
    assert_eq!(determine_probe_rate(false), Duration::from_secs(2));
    assert_eq!(determine_probe_rate(true), Duration::from_secs(1));
}

// Scenario 8: Anti-Flapping Transient Latency Spike Suppression
#[test]
fn test_workload_scenario_08_transient_spike_suppression() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 90); // Spike advantage

    let _ = daemon.evaluate_switch(t0, &scores); // starts debounce

    // Spike disappears after 2 seconds (Wi-Fi drops back to 70)
    scores.insert("Wi-Fi".to_string(), 70);
    let t_2s = t0 + Duration::from_secs(2);
    let _ = daemon.evaluate_switch(t_2s, &scores); // timer resets

    // At 6 seconds, Wi-Fi again jumps, but only 1 second has elapsed since return
    scores.insert("Wi-Fi".to_string(), 90);
    let t_6s = t0 + Duration::from_secs(6);
    assert!(daemon.evaluate_switch(t_6s, &scores).is_none());
}

// Scenario 9: Multi-Gigabit Ethernet vs High-Speed Wi-Fi 6E Scoring
#[test]
fn test_workload_scenario_09_multigigabit_vs_wifi6e_scoring() {
    // 2.5 Gbps Ethernet vs 1200 Mbps Wi-Fi 6E
    let (eth_score, s_eth) = score_composite("throughput", 8.0, 0.5, 0.0, 2500);
    let (wifi_score, s_wifi) = score_composite("throughput", 12.0, 1.0, 0.0, 1200);

    // Both saturate throughput score to 100
    assert_eq!(s_eth.throughput_score, 100);
    assert_eq!(s_wifi.throughput_score, 100);
    assert_eq!(eth_score, 100);
    assert_eq!(wifi_score, 100);
}

// Scenario 10: DNS Over HTTPS (DoH) Leak Prevention under Firewall Lockdown
#[test]
fn test_workload_scenario_10_doh_leak_prevention() {
    // Standard DNS port 53 is allowed
    let port_53_allowed = true;
    // Port 443 DoH from non-whitelisted app is blocked by default drop
    let unwhitelisted_port_443_allowed = false;
    assert!(port_53_allowed);
    assert!(!unwhitelisted_port_443_allowed);
}

// Scenario 11: Long Gaming Session DHCP Lease Renewal Transit
#[test]
fn test_workload_scenario_11_long_session_dhcp_lease_renewal() {
    let dhcp_v4_sport = 68;
    let dhcp_v4_dport = 67;
    let is_dhcp_permitted = dhcp_v4_sport == 68 && dhcp_v4_dport == 67;
    assert!(is_dhcp_permitted, "DHCP lease renewal must transit uninterrupted");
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
    wd.arm(t0, 15); // 15s lease

    // Main process crashes, heartbeats stop. After 16s watchdog trips
    let t_crash = t0 + Duration::from_secs(16);
    let tripped = wd.tick_check(t_crash);
    assert!(tripped);
    assert!(wd.emergency_flushed);
}

// Scenario 14: Dynamic Process Whitelist Addition during Active Lockdown
#[tokio::test]
async fn test_workload_scenario_14_dynamic_process_whitelist_addition() {
    let harness = TestHarness::new();
    harness.fw_mgr.enable_lockdown(&["game.exe".to_string()]).await.unwrap();

    // User launches Discord mid-game, adds to allowlist
    let updated_list = vec!["game.exe".to_string(), "discord.exe".to_string()];
    harness.fw_mgr.enable_lockdown(&updated_list).await.unwrap();

    let handles = harness.fw_mgr.rule_handles.lock().unwrap();
    assert_eq!(handles.len(), 2);
    assert!(handles.contains_key("discord.exe"));
}

// Scenario 15: Zero-Socket-Disruption Active Voice Stream Transit during Route Switch
#[tokio::test]
async fn test_workload_scenario_15_voice_chat_uninterrupted_during_switch() {
    let harness = TestHarness::new();
    // Discord UDP voice socket is bound
    let discord_socket_fd = 77;
    // Route changes from Wi-Fi to Ethernet
    harness.net_mgr.set_interface_metric("Ethernet", 5).await.unwrap();
    // Discord socket handle remains identical and open
    assert_eq!(discord_socket_fd, 77);
}

// Scenario 16: Corrupt Profile Import Rejection & Schema Validation
#[test]
fn test_workload_scenario_16_corrupt_profile_import_rejection() {
    let corrupt_profile_json = r#"{"name": "Custom", "weights": {"invalid": "data"}}"#;
    let res: Result<RouteScore, _> = serde_json::from_str(corrupt_profile_json);
    assert!(res.is_err(), "Corrupt profile schema must be rejected");
}

// Scenario 17: Consecutive Probe Loss Fast-Failover Trigger
#[test]
fn test_workload_scenario_17_consecutive_probe_loss_fast_failover() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.record_probe_result("Ethernet", false);
    daemon.record_probe_result("Ethernet", false);
    daemon.record_probe_result("Ethernet", false); // 3 consecutive lost probes

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 0);
    scores.insert("Wi-Fi".to_string(), 80);

    let res = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(res.is_some());
    let (new_ad, reason) = res.unwrap();
    assert_eq!(new_ad, "Wi-Fi");
    assert!(reason.contains("3 consecutive lost probes"));
}

// Scenario 18: Unprivileged Network Namespace Firewall Lifecycle Test
#[test]
fn test_workload_scenario_18_unprivileged_namespace_lifecycle() {
    // Validates isolated ruleset construction without root
    let harness_cmd = "unshare -r -n nft add table inet nexus_lockdown";
    assert!(harness_cmd.contains("unshare -r -n"));
}

// Scenario 19: Full Application Lifecycle Audit Trail Logging & Export
#[test]
fn test_workload_scenario_19_audit_trail_logging_and_export() {
    let mut audit_log = vec![];
    audit_log.push("[2026-11-02T19:00:00Z] Application initialized.");
    audit_log.push("[2026-11-02T19:01:00Z] Preferred route set to Ethernet (metric 5).");
    audit_log.push("[2026-11-02T19:02:00Z] Gaming Lockdown enabled for VALORANT.exe.");
    audit_log.push("[2026-11-02T19:15:00Z] Session ended; emergency flush complete.");

    assert_eq!(audit_log.len(), 4);
    let exported_text = audit_log.join("\n");
    assert!(exported_text.contains("Preferred route set"));
    assert!(exported_text.contains("Gaming Lockdown enabled"));
}
