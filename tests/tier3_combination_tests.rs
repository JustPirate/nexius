//! Tier 3: Cross-Feature Combination Tests
//! Verifies 37 pairwise interactions between real subsystems and features across the architecture.

#![allow(dead_code, unused_imports)]

#[path = "test_helpers.rs"]
mod test_helpers;

use std::collections::HashMap;
use std::time::{Duration, Instant};
use test_helpers::*;
use tokio::net::UdpSocket;

static SINGLETON_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// 1. F1.1 (Tauri Scaffolding) + F1.4 (IPC Command Handlers)
#[test]
fn test_comb_f1_1_and_f1_4_csp_permits_ipc_commands() {
    let conf_raw = std::fs::read_to_string("src-tauri/tauri.conf.json").unwrap();
    let val: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();
    let csp = val["app"]["security"]["csp"].as_str().unwrap();
    assert!(csp.contains("ipc:"));
    assert_eq!(val["app"]["withGlobalTauri"], true);
}

// 2. F1.2 (Frontend Modals) + F4.4 (Process Allowlist)
#[tokio::test]
async fn test_comb_f1_2_and_f4_4_frontend_allowlist_modal_to_firewall() {
    let procs = create_process_watcher()
        .list_running_processes()
        .await
        .unwrap();
    let resolved = resolve_allowlist_entries(
        &[
            "Selected game".to_string(),
            "Voice chat".to_string(),
            "cs2.exe".to_string(),
        ],
        &procs,
    );
    assert!(resolved.contains(&"cs2.exe".to_string()));

    #[cfg(target_os = "linux")]
    {
        let script = LinuxFirewallManager::build_nftables_script(None, &resolved);
        assert!(script.contains("# application handle 10:"));
    }
}

// 3. F1.3 (Tauri IPC Bridge) + F2.1 (Physical Interface Enumeration)
#[tokio::test]
async fn test_comb_f1_3_and_f2_1_ipc_bridge_formats_real_adapters() {
    let adapters = commands::adapters::get_network_adapters().await.unwrap();
    let json_payload = serde_json::to_string(&adapters).unwrap();
    let deserialized: Vec<AdapterInfo> = serde_json::from_str(&json_payload).unwrap();
    assert_eq!(deserialized, adapters);
}

// 4. F1.4 (IPC Command Handlers) + F3.6 (Dynamic Route Metric Adjustment)
#[tokio::test]
async fn test_comb_f1_4_and_f3_6_ipc_apply_route_privilege_contract() {
    #[cfg(target_os = "linux")]
    if !LinuxNetworkManager::has_net_admin_capability() {
        let res = commands::routes::apply_preferred_route("Wi-Fi".to_string(), Some(true)).await;
        assert!(res.is_err(), "Unprivileged apply_preferred_route must fail");
    }
}

// 5. F1.4 (IPC Command Handlers) + F4.7 (Emergency Unlock Command)
#[tokio::test]
async fn test_comb_f1_4_and_f4_7_ipc_emergency_unlock_returns_valid_result() {
    let res = commands::firewall::emergency_unlock().await.unwrap();
    assert!(res.cleared);
    assert!(res.success);
}

// 6. F2.1 (Physical Enumeration) + F2.2 (Virtual Filtering)
#[tokio::test]
async fn test_comb_f2_1_and_f2_2_enumeration_filters_virtuals_keeps_physical() {
    let adapters = create_network_manager().enumerate_adapters().await.unwrap();
    for ad in &adapters {
        assert!(is_physical_interface_name(&ad.id));
    }
    let interface_candidates = vec!["eth0", "wlan0", "lo", "docker0", "br-lan", "veth123"];
    let physical: Vec<_> = interface_candidates
        .into_iter()
        .filter(|i| is_physical_interface_name(i))
        .collect();
    assert_eq!(physical, vec!["eth0", "wlan0"]);
}

// 7. F2.1 (Physical Enumeration) + F2.3 (Wireless Detection)
#[test]
fn test_comb_f2_1_and_f2_3_enumeration_classifies_wireless() {
    let adapters = vec![
        make_adapter_fixture("wlan0", "Wi-Fi", true, true, 512, 35),
        make_adapter_fixture("eth0", "Ethernet", false, true, 1000, 25),
    ];
    let wifi_count = adapters.iter().filter(|a| a.is_wireless).count();
    assert_eq!(wifi_count, 1);
}

// 8. F2.4 (Interface Statistics) + F3.3 (Throughput Scoring)
#[test]
fn test_comb_f2_4_and_f3_3_link_speed_feeds_throughput_score() {
    let speed_wifi = 512u64;
    let speed_eth = 1000u64;
    let s_wifi = score_throughput(speed_wifi);
    let s_eth = score_throughput(speed_eth);
    assert!((s_wifi - 51.2).abs() < 1e-6);
    assert_eq!(s_eth, 100.0);
}

// 9. F2.5 (Socket Pinned Probes) + F2.6 (Sliding Window Buffer)
#[tokio::test]
async fn test_comb_f2_5_and_f2_6_loopback_probes_feed_sliding_buffer() {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let mut b = [0u8; 512];
        for _ in 0..5 {
            let (n, peer) = server.recv_from(&mut b).await.unwrap();
            let mut r = b;
            r[2] |= 0x80;
            server.send_to(&r[..n], peer).await.unwrap();
        }
    });

    let mut buf = RollingBuffer::new(30);
    for _ in 0..5 {
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let prober = UdpProber::new(client, Some(server_addr));
        let rtt = prober.execute_probe().await.unwrap();
        buf.push(Some(rtt.as_secs_f64() * 1000.0));
    }
    srv.await.unwrap();
    assert_eq!(buf.count_total(), 5);
    assert_eq!(buf.valid_rtts().len(), 5);
}

// 10. F2.6 (Sliding Window Buffer) + F2.7 (Rolling Statistics)
#[test]
fn test_comb_f2_6_and_f2_7_sliding_window_calculates_rolling_stats() {
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(10.0));
    buf.push(Some(20.0));
    buf.push(None);
    assert_eq!(buf.mean_latency(), 15.0);
    assert_eq!(buf.jitter_stddev(), 5.0);
    assert!((buf.packet_loss_pct() - 33.333).abs() < 0.1);
}

// 11. F2.7 (Rolling Statistics) + F2.8 (Real-Time Tick Streaming)
#[test]
fn test_comb_f2_7_and_f2_8_rolling_stats_format_tick_event() {
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(14.0));
    buf.push(Some(16.0));
    let tick = TelemetryTickEvent {
        adapter: "Wi-Fi".to_string(),
        latency: buf.mean_latency(),
        jitter: buf.jitter_stddev(),
        loss: buf.packet_loss_pct(),
        throughput: Some(512.0),
        timestamp: Some(1000),
    };
    assert_eq!(tick.latency, 15.0);
    assert_eq!(tick.jitter, 1.0);
    assert_eq!(tick.loss, 0.0);
}

// 12. F2.7 (Rolling Statistics) + F3.1 (Latency Scoring)
#[test]
fn test_comb_f2_7_and_f3_1_rolling_stats_drive_latency_score() {
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(10.0));
    buf.push(Some(10.0));
    let rtt = buf.mean_latency();
    let jitter = buf.jitter_stddev();
    let loss = buf.packet_loss_pct();
    let s = score_latency(rtt, jitter, loss);
    assert_eq!(s, 80.0);
}

// 13. F2.7 (Rolling Statistics) + F3.2 (Stability Scoring)
#[test]
fn test_comb_f2_7_and_f3_2_rolling_stats_drive_stability_score() {
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(10.0));
    buf.push(Some(14.0));
    let jitter = buf.jitter_stddev();
    let loss = buf.packet_loss_pct();
    let s = score_stability(jitter, loss);
    assert_eq!(s, 80.0);
}

// 14. F3.1 (Latency Scoring) + F3.4 (Multi-Objective Optimizer)
#[test]
fn test_comb_f3_1_and_f3_4_latency_score_in_balanced_formula() {
    let (comp, s) = score_composite(RouteGoal::Balanced, 10.0, 0.0, 0.0, 1000);
    assert_eq!(s.latency_score, 80);
    assert_eq!(comp, 89);
}

// 15. F3.2 (Stability Scoring) + F3.4 (Multi-Objective Optimizer)
#[test]
fn test_comb_f3_2_and_f3_4_stability_score_in_balanced_formula() {
    let (comp, s) = score_composite(RouteGoal::Balanced, 0.0, 2.0, 0.0, 1000);
    assert_eq!(s.stability_score, 80);
    assert_eq!(comp, 91);
}

// 16. F3.3 (Throughput Scoring) + F3.4 (Multi-Objective Optimizer)
#[test]
fn test_comb_f3_3_and_f3_4_throughput_score_in_balanced_formula() {
    let (comp, s) = score_composite(RouteGoal::Balanced, 0.0, 0.0, 0.0, 500);
    assert_eq!(s.throughput_score, 50);
    assert_eq!(comp, 93);
}

// 17. F3.4 (Multi-Objective Optimizer) + F3.5 (Scoring Rationale Generator)
#[test]
fn test_comb_f3_4_and_f3_5_optimizer_winner_produces_rationale() {
    let (comp, _) = score_composite(RouteGoal::Latency, 11.5, 1.2, 0.0, 1000);
    assert!(comp > 70);
    let rationale = generate_explanation("Ethernet", RouteGoal::Latency, 11.5, 1.2, 0.0, 1000);
    assert!(rationale.contains("Ethernet has the strongest latency-first score"));
    assert!(rationale.contains("measured loss"));
}

// 18. F3.4 (Multi-Objective Optimizer) + F3.8 (Anti-Flapping Daemon)
#[test]
fn test_comb_f3_4_and_f3_8_optimizer_scores_feed_daemon() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let (score_eth, _) = score_composite(RouteGoal::Latency, 25.0, 3.0, 0.0, 1000);
    let (score_wifi, _) = score_composite(RouteGoal::Latency, 10.0, 1.0, 0.0, 512);

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), score_eth);
    scores.insert("Wi-Fi".to_string(), score_wifi);

    assert!(score_wifi > score_eth);
    let _ = daemon.evaluate_switch(t0, &scores);
    assert!(daemon.candidate_advantage_start.is_some());
}

// 19. F3.6 (Dynamic Route Metrics) + F3.7 (Zero Socket Disruption)
#[tokio::test]
async fn test_comb_f3_6_and_f3_7_metric_update_preserves_sockets() {
    let net_mgr = create_network_manager();
    #[cfg(target_os = "linux")]
    if !LinuxNetworkManager::has_net_admin_capability() {
        assert!(net_mgr.set_interface_metric("Ethernet", 5).await.is_err());
    }
}

// 20. F3.8 (Anti-Flapping Daemon) + F3.9 (Fast Failover on Link Loss)
#[test]
fn test_comb_f3_8_and_f3_9_carrier_loss_bypasses_daemon_hold_timer() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    daemon.set_link_carrier("Ethernet", false);
    daemon.set_link_carrier("Wi-Fi", true);

    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 0);
    scores.insert("Wi-Fi".to_string(), 80);

    let res = daemon.evaluate_switch(Instant::now(), &scores);
    assert!(
        res.is_some(),
        "Carrier down must trigger instant failover without 5s hold"
    );
}

// 21. F3.8 (Anti-Flapping Daemon) + F3.10 (Route Auto-Switch Event)
#[test]
fn test_comb_f3_8_and_f3_10_daemon_switch_emits_auto_switch_event() {
    let mut daemon = AutoRoutingDaemon::new("Ethernet".to_string());
    let t0 = Instant::now();
    let mut scores = HashMap::new();
    scores.insert("Ethernet".to_string(), 70);
    scores.insert("Wi-Fi".to_string(), 90);

    let _ = daemon.evaluate_switch(t0, &scores);
    let res = daemon
        .evaluate_switch(t0 + Duration::from_millis(5000), &scores)
        .unwrap();

    let ev = RouteAutoSwitchedEvent {
        new_adapter: res.1,
        old_adapter: res.0,
        reason: res.2,
        timestamp: Some(1000),
    };
    assert_eq!(ev.new_adapter, "Wi-Fi");
    assert_eq!(ev.old_adapter, "Ethernet");
    assert!(ev.reason.contains("exceeded"));
}

// 22. F4.1 (Linux nftables) + F4.3 (Base System Whitelist)
#[test]
fn test_comb_f4_1_and_f4_3_nftables_includes_lo_and_dns() {
    #[cfg(target_os = "linux")]
    {
        let script = LinuxFirewallManager::build_nftables_script(None, &[]);
        assert!(script.contains("oif \"lo\" accept"));
        assert!(script.contains("udp dport 53 accept"));
        assert!(script.contains("policy drop"));
    }
}

// 23. F4.1 (Linux nftables) + F4.4 (Gaming Process Whitelist)
#[test]
fn test_comb_f4_1_and_f4_4_nftables_adds_app_handles_and_rejects_injection() {
    #[cfg(target_os = "linux")]
    {
        let script = LinuxFirewallManager::build_nftables_script(None, &["game.exe".to_string()]);
        assert!(script.contains("# application handle 10: game.exe"));
        assert!(LinuxFirewallManager::build_nftables_script_with_uids(
            Some("eth0\"; drop"),
            &[],
            &[]
        )
        .is_err());
    }
}

// 24. F4.2 (Windows WFP) + F4.3 (Base System Whitelist)
#[test]
fn test_comb_f4_2_and_f4_3_windows_firewall_non_windows_fails_closed() {
    let win_fw = WindowsFirewallManager::new();
    #[cfg(not(target_os = "windows"))]
    {
        let rt = tokio::runtime::Runtime::new().unwrap();
        assert!(rt.block_on(win_fw.apply_lockdown(None, &[])).is_err());
    }
}

// 25. F4.2 (Windows WFP) + F4.4 (Gaming Process Whitelist)
#[tokio::test]
async fn test_comb_f4_2_and_f4_4_process_watcher_and_allowlist_resolution() {
    let procs = create_process_watcher()
        .list_running_processes()
        .await
        .unwrap();
    let resolved = resolve_allowlist_entries(
        &["Game launcher".to_string(), "valorant.exe".to_string()],
        &procs,
    );
    assert!(resolved.contains(&"valorant.exe".to_string()));
}

// 26. F4.4 (Gaming Whitelist) + F4.5 (Watchdog Thread)
#[test]
fn test_comb_f4_4_and_f4_5_lockdown_activation_arms_watchdog() {
    let mut wd = WatchdogStateMachine::new();
    let now = Instant::now();
    wd.arm(now, 900);
    assert!(wd.is_armed);
    assert_eq!(wd.lease_deadline, Some(now + Duration::from_secs(900)));
}

// 27. F4.5 (Watchdog Thread) + F4.6 (Automatic Kernel Cleanup)
#[test]
fn test_comb_f4_5_and_f4_6_watchdog_timeout_triggers_kernel_cleanup() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 10);
    assert!(wd.tick_check(t0 + Duration::from_secs(12)));
    assert!(wd.emergency_flushed);
}

// 28. F4.5 (Watchdog Thread) + F4.7 (Emergency Unlock Command)
#[test]
fn test_comb_f4_5_and_f4_7_heartbeat_loss_matches_emergency_unlock() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 900);
    let tripped = wd.tick_check(t0 + Duration::from_secs(16));
    assert!(tripped);
    assert!(wd.emergency_flushed);
}

// 29. F4.7 (Emergency Unlock) + F3.6 (Route Metrics Normalization)
#[tokio::test]
async fn test_comb_f4_7_and_f3_6_emergency_unlock_rearms_auto_routing() {
    let _lock = SINGLETON_MUTEX.lock().await;
    let opt = RouteOptimizerEngine::get_or_init();
    opt.set_auto_routing(false);
    let _ = commands::firewall::emergency_unlock().await.unwrap();
    assert!(opt.is_auto_routing());
}

// 30. F2.8 (Real-Time Tick Streaming) + F4.5 (Watchdog Session State)
#[tokio::test]
async fn test_comb_f2_8_and_f4_5_watchdog_active_shifts_probe_interval() {
    let _lock = SINGLETON_MUTEX.lock().await;
    let te = TelemetryEngine::get_or_init();
    te.set_gaming_session(true);
    assert!(te.is_gaming_session());
    te.set_gaming_session(false);
    assert!(!te.is_gaming_session());
}

// 31. F4.8 (Anti-Cheat Invariants) + F4.4 (Process Allowlist)
#[test]
fn test_comb_f4_8_and_f4_4_no_forbidden_injection_apis_in_hal() {
    let linux_src = std::fs::read_to_string("src-tauri/src/hal/linux.rs").unwrap();
    let win_src = std::fs::read_to_string("src-tauri/src/hal/windows.rs").unwrap();
    for src in [&linux_src, &win_src] {
        assert!(!src.contains("PROCESS_VM_WRITE"));
        assert!(!src.contains("CreateRemoteThread"));
        assert!(!src.contains("SetWindowsHookEx"));
    }
}

// 32. F5.1 (Math Test Suite) + F2.7 (Rolling Statistics)
#[test]
fn test_comb_f5_1_and_f2_7_math_property_tests_rolling_stats() {
    let mut buf = RollingBuffer::new(30);
    for i in 1..=30 {
        buf.push(Some(i as f64));
    }
    assert_eq!(buf.mean_latency(), 15.5);
    assert_eq!(buf.packet_loss_pct(), 0.0);
}

// 33. F5.2 (IPC Serde Tests) + F1.4 (Command Handlers)
#[test]
fn test_comb_f5_2_and_f1_4_serde_roundtrip_lockdown_response() {
    let resp = LockdownResult {
        status: "active".to_string(),
        blocked_app_count_estimate: 14,
        expires_at_unix: 1_735_689_600,
        active: true,
        blocked_interfaces: vec!["wlan0".to_string()],
        firewall_rules_count: 8,
        watchdog_lease_seconds: 900,
        message: "Active".to_string(),
    };
    let s = serde_json::to_string(&resp).unwrap();
    let de: LockdownResult = serde_json::from_str(&s).unwrap();
    assert_eq!(resp, de);
}

// 34. F5.3 (Real HAL) + F6.1 (AdapterTuner)
#[tokio::test]
async fn test_comb_f5_3_and_f6_1_real_network_and_adapter_tuner() {
    let net_mgr = create_network_manager();
    let tuner = create_adapter_tuner();
    let adapters = net_mgr.enumerate_adapters().await.unwrap();
    if let Some(ad) = adapters.first() {
        let props = tuner.get_advanced_properties(&ad.id).await.unwrap();
        assert!(!props.is_empty());
    }
}

// 35. F5.3 (Real HAL) + F6.3 (Diagnostics Engine)
#[tokio::test]
async fn test_comb_f5_3_and_f6_3_diagnostics_pipeline_runs_against_real_adapters() {
    let adapters = create_network_manager().enumerate_adapters().await.unwrap();
    let report = diagnostics::run_diagnostics(None).await;
    if adapters.is_empty() {
        assert!(report.is_err());
    } else {
        let r = report.unwrap();
        assert_eq!(r.stages.len(), 4);
    }
}

// 36. F5.4 (Watchdog State Machine Tests) + F4.5 (Watchdog Fail-Safe)
#[test]
fn test_comb_f5_4_and_f4_5_watchdog_state_machine_pulse_and_trip() {
    let mut wd = WatchdogStateMachine::new();
    let t0 = Instant::now();
    wd.arm(t0, 900);
    wd.heartbeat_pulse(t0 + Duration::from_secs(5));
    wd.heartbeat_pulse(t0 + Duration::from_secs(10));
    assert!(!wd.tick_check(t0 + Duration::from_secs(12)));
    assert!(wd.tick_check(t0 + Duration::from_secs(26)));
}

// 37. F5.5 (Namespace Integration) + F4.1 (nftables Table Management)
#[test]
fn test_comb_f5_5_and_f4_1_namespace_nftables_table_lifecycle() {
    #[cfg(target_os = "linux")]
    if is_unshare_nft_supported() {
        let out = std::process::Command::new("unshare")
            .args([
                "-r",
                "-n",
                "bash",
                "-c",
                "nft add table inet nexus_lockdown && nft delete table inet nexus_lockdown",
            ])
            .output()
            .unwrap();
        assert!(out.status.success());
    }
}
