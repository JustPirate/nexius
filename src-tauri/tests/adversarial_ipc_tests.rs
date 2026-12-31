//! Adversarial Stress and Fuzzing Test Suite for Nexus Net M1 IPC & Serde Layer
//! Empirical Challenger: challenger_m1_1

use nexus_net_lib::commands;
use nexus_net_lib::models::*;

// ============================================================================
// 1. AdapterInfo Serde Robustness & Schema Invariants
// ============================================================================

#[test]
fn test_adversarial_adapter_info_protocol_spec() {
    let raw = r#"{
        "id": "eth0",
        "name": "Ethernet",
        "display_name": "Intel(R) Ethernet Controller I225-V",
        "ip_addresses": ["192.168.1.150"],
        "gateway": "192.168.1.1",
        "is_up": true,
        "is_wireless": false,
        "link_speed_mbps": 1000,
        "current_metric": 25
    }"#;
    let adapter: Result<AdapterInfo, _> = serde_json::from_str(raw);
    assert!(adapter.is_ok(), "Protocol-compliant AdapterInfo must parse");
}

#[test]
fn test_adversarial_adapter_info_project_spec_missing_fields() {
    // In PROJECT.md line 78:
    // AdapterInfo: { id: String, name: String, adapter_type: "Ethernet" | "Wi-Fi" | "Cellular", ip_address: String, is_active: bool, is_default: bool, current_metric: u32, link_speed_mbps: u64 }
    // Notice: lacks ip_addresses, is_up, is_wireless.
    let raw = r#"{
        "id": "eth0",
        "name": "Ethernet",
        "adapter_type": "Ethernet",
        "ip_address": "192.168.1.150",
        "is_active": true,
        "is_default": false,
        "current_metric": 25,
        "link_speed_mbps": 1000
    }"#;
    let res: Result<AdapterInfo, _> = serde_json::from_str(raw);
    assert!(
        res.is_ok(),
        "AdapterInfo must deserialize PROJECT.md schema with omitted fields: {:?}",
        res.err()
    );
    let adapter = res.unwrap();
    assert_eq!(adapter.id, "eth0");
    assert!(adapter.ip_addresses.is_empty());
    assert!(!adapter.is_up);
    assert!(!adapter.is_wireless);
}

#[test]
fn test_adversarial_adapter_info_fuzz_malformed() {
    let test_cases = [
        ("", "Empty string"),
        ("{", "Truncated JSON"),
        ("{\"id\": null, \"name\": null}", "Null mandatory fields"),
        ("{\"id\": 12345, \"name\": true}", "Wrong types"),
        (
            "{\"id\": \"e0\", \"name\": \"eth0\", \"link_speed_mbps\": -100}",
            "Negative link speed",
        ),
        (
            "{\"id\": \"e0\", \"name\": \"eth0\", \"current_metric\": \"high\"}",
            "String metric",
        ),
        ("[]", "Array instead of object"),
        ("true", "Boolean instead of object"),
    ];

    for (case, desc) in test_cases {
        let res: Result<AdapterInfo, _> = serde_json::from_str(case);
        assert!(
            res.is_err(),
            "Malformed input should fail deserialization: {}",
            desc
        );
    }
}

#[test]
fn test_adversarial_adapter_info_oversized_payload() {
    let huge_name = "A".repeat(1_000_000);
    let json_str = format!(
        r#"{{
            "id": "eth_huge",
            "name": "{}",
            "ip_addresses": ["10.0.0.1"],
            "is_up": true,
            "is_wireless": false,
            "link_speed_mbps": 1000,
            "current_metric": 10
        }}"#,
        huge_name
    );
    let res: Result<AdapterInfo, _> = serde_json::from_str(&json_str);
    assert!(
        res.is_ok(),
        "1MB string field should deserialize safely without stack overflow"
    );
    let adapter = res.unwrap();
    assert_eq!(adapter.name.len(), 1_000_000);
}

// ============================================================================
// 2. TelemetryMetric & TelemetryTickEvent Serde Robustness
// ============================================================================

#[test]
fn test_adversarial_telemetry_extreme_floats() {
    let raw = r#"{
        "latency_ms": 0.0,
        "jitter_ms": 0.000001,
        "packet_loss_pct": 100.0,
        "bytes_rx_sec": 0,
        "bytes_tx_sec": 18446744073709551615,
        "throughput_mbps": 10000.5,
        "last_updated": 9999999999
    }"#;
    let res: Result<TelemetryMetric, _> = serde_json::from_str(raw);
    assert!(res.is_ok(), "Extreme bounds must deserialize cleanly");
    let metric = res.unwrap();
    assert_eq!(metric.latency_ms, 0.0);
    assert_eq!(metric.bytes_tx_sec, u64::MAX);
}

#[test]
fn test_adversarial_telemetry_negative_values() {
    let raw = r#"{
        "latency_ms": -15.5,
        "jitter_ms": -2.0,
        "packet_loss_pct": -5.0
    }"#;
    let res: Result<TelemetryMetric, _> = serde_json::from_str(raw);
    assert!(
        res.is_ok(),
        "Negative floats deserialize at serde level (validated downstream)"
    );
    let metric = res.unwrap();
    assert_eq!(metric.latency_ms, -15.5);
}

#[test]
fn test_adversarial_telemetry_tick_event_roundtrip() {
    let event = TelemetryTickEvent {
        adapter: "Wi-Fi".to_string(),
        latency: 12.4,
        jitter: 1.8,
        loss: 0.0,
        throughput: Some(512.0),
        timestamp: Some(1_735_689_600),
    };

    let serialized = serde_json::to_string(&event).expect("Serialize event");
    let deserialized: TelemetryTickEvent =
        serde_json::from_str(&serialized).expect("Deserialize event");
    assert_eq!(event, deserialized);
}

// ============================================================================
// 3. Route Optimizer Command & Serde Stress
// ============================================================================

#[test]
fn test_adversarial_route_goal_fuzzing() {
    let fuzz_inputs = [
        "",
        "   ",
        "LATENCY",
        "lowest_latency",
        "lowest-latency",
        "BALANCED",
        "balanced-gaming",
        "THROUGHPUT",
        "maximum-throughput",
        "STABILITY",
        "most-stable",
        "invalid_goal_xyz",
        "!@#$%^&*()_+",
        "\0\0\0",
        "123456789",
    ];

    for input in fuzz_inputs {
        let goal = RouteGoal::parse(input);
        // Ensure RouteGoal::parse is infallible and returns a valid variant
        match goal {
            RouteGoal::Latency
            | RouteGoal::LowestLatency
            | RouteGoal::Balanced
            | RouteGoal::Throughput
            | RouteGoal::Stability => {}
        }
    }
}

#[tokio::test]
async fn test_adversarial_evaluate_optimal_route_combinations() {
    let adapters = commands::adapters::get_network_adapters().await.unwrap();
    if adapters.is_empty() {
        assert!(commands::routes::evaluate_optimal_route(None, None, None)
            .await
            .is_err());
        return;
    }

    // 1. None for all parameters
    let r1 = commands::routes::evaluate_optimal_route(None, None, None)
        .await
        .expect("Must succeed with defaults");
    assert!(adapters.iter().any(|a| a.name == r1.recommended_adapter));

    // 2. Conflicting goals: goal vs optimization_goal
    let r2 = commands::routes::evaluate_optimal_route(
        Some("throughput".to_string()),
        Some("stability".to_string()),
        Some("CS2".to_string()),
    )
    .await
    .expect("Must succeed with priority to goal");
    assert!(adapters.iter().any(|a| a.name == r2.recommended_adapter));

    // 3. Obscure / unrecognized goal string
    let r3 =
        commands::routes::evaluate_optimal_route(Some("quantum-tunneling".to_string()), None, None)
            .await
            .expect("Unrecognized goal must fall back safely");
    assert!(adapters.iter().any(|a| a.name == r3.recommended_adapter));

    // 4. Massive goal string (100KB)
    let huge_goal = "A".repeat(100_000);
    let r4 = commands::routes::evaluate_optimal_route(Some(huge_goal), None, None)
        .await
        .expect("Oversized goal should not crash");
    assert!(adapters.iter().any(|a| a.name == r4.recommended_adapter));
}

#[tokio::test]
async fn test_adversarial_apply_preferred_route_boundaries() {
    // 1. Empty adapter name, injection chars, massive adapter name must all fail cleanly (no panic)
    assert!(
        commands::routes::apply_preferred_route("".to_string(), None)
            .await
            .is_err()
    );
    let special = "Adapter\0Name\r\n' OR '1'='1; -- <script>".to_string();
    assert!(
        commands::routes::apply_preferred_route(special, Some(false))
            .await
            .is_err()
    );
    let massive = "B".repeat(200_000);
    assert!(commands::routes::apply_preferred_route(massive, None)
        .await
        .is_err());

    #[cfg(target_os = "linux")]
    if !nexus_net_lib::hal::linux::LinuxNetworkManager::has_net_admin_capability() {
        assert!(
            commands::routes::apply_preferred_route("Wi-Fi".to_string(), Some(true))
                .await
                .is_err(),
            "Unprivileged apply_preferred_route must fail"
        );
    }
}

// ============================================================================
// 4. Firewall & Watchdog Lockdown Stress & Overflow Challenge
// ============================================================================

#[tokio::test]
async fn test_adversarial_lockdown_privilege_and_unshare_lifecycle() {
    #[cfg(target_os = "linux")]
    if !nexus_net_lib::hal::linux::LinuxNetworkManager::has_net_admin_capability() {
        // Without CAP_NET_ADMIN, both arming and disarming via nftables MUST return Err(...)
        assert!(commands::firewall::set_gaming_lockdown(
            Some(true),
            None,
            Some(vec!["cs2.exe".to_string()]),
            Some(15),
            None,
        )
        .await
        .is_err());

        assert!(commands::firewall::set_gaming_lockdown(
            Some(false),
            None,
            Some(vec![]),
            Some(10),
            None,
        )
        .await
        .is_err());

        // Spawn self in unshare -r -n to exercise real privileged lockdown lifecycle
        let unshare_ok = std::process::Command::new("unshare")
            .args(["-r", "-n", "true"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        let nft_ok = std::process::Command::new("nft")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if unshare_ok && nft_ok {
            let exe = std::env::current_exe().unwrap();
            let out = std::process::Command::new("unshare")
                .args([
                    "-r",
                    "-n",
                    "bash",
                    "-c",
                    "ip link set lo up && exec \"$@\"",
                    "--",
                ])
                .arg(&exe)
                .arg("test_adversarial_lockdown_privilege_and_unshare_lifecycle")
                .arg("--exact")
                .arg("--nocapture")
                .env("NEXUS_IN_UNSHARE", "1")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "unshare lockdown subtest failed:\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        return;
    }

    // Privileged path (e.g. inside unshare -r -n): real nftables + SystemTime lease
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let res = commands::firewall::set_gaming_lockdown(
        Some(true),
        None,
        Some(vec!["cs2.exe".to_string()]),
        Some(15),
        None,
    )
    .await
    .expect("Privileged lockdown arm must succeed");
    assert_eq!(res.status, "active");
    assert_eq!(res.watchdog_lease_seconds, 900);
    assert!(res.expires_at_unix >= before + 900);

    // Timeout 0 => expires_at_unix == 0
    let zero_res = commands::firewall::set_gaming_lockdown(Some(true), None, None, Some(0), None)
        .await
        .expect("Zero timeout must succeed");
    assert_eq!(zero_res.watchdog_lease_seconds, 0);
    assert_eq!(zero_res.expires_at_unix, 0);

    // Timeout saturation boundaries
    let above = 71_582_789u32;
    let sat_res =
        commands::firewall::set_gaming_lockdown(Some(true), None, None, Some(above), None)
            .await
            .expect("Saturation boundary must succeed");
    assert_eq!(sat_res.watchdog_lease_seconds, u32::MAX);

    let disarm = commands::firewall::set_gaming_lockdown(Some(false), None, None, None, None)
        .await
        .expect("Privileged disarm must succeed");
    assert_eq!(disarm.status, "inactive");
    assert_eq!(disarm.expires_at_unix, 0);
    assert_eq!(disarm.watchdog_lease_seconds, 0);
}

#[test]
fn test_adversarial_lockdown_request_serde_missing_allowed_executables() {
    let raw = r#"{"enabled": true, "timeout_minutes": 15}"#;
    let res: Result<LockdownRequest, _> = serde_json::from_str(raw);
    assert!(
        res.is_ok(),
        "LockdownRequest must deserialize when allowed_executables is omitted: {:?}",
        res.err()
    );
    let req = res.unwrap();
    assert_eq!(req.enabled, Some(true));
    assert!(req.allowed_executables.is_empty());
    assert_eq!(req.timeout_minutes, Some(15));
}

#[tokio::test]
async fn test_adversarial_lockdown_massive_executables_rejected_or_bounded() {
    let executables: Vec<String> = (0..1_000)
        .map(|i| format!("game_process_{:05}.exe", i))
        .collect();
    let res = commands::firewall::set_gaming_lockdown(
        Some(true),
        None,
        Some(executables),
        Some(15),
        None,
    )
    .await;
    #[cfg(target_os = "linux")]
    if !nexus_net_lib::hal::linux::LinuxNetworkManager::has_net_admin_capability() {
        assert!(res.is_err());
        return;
    }
    assert!(res.is_ok());
    let _ = commands::firewall::set_gaming_lockdown(Some(false), None, None, None, None).await;
}

// ============================================================================
// 5. High-Concurrency Stress Harness across IPC Commands
// ============================================================================

#[tokio::test]
async fn test_adversarial_concurrent_command_flooding() {
    use tokio::task::JoinSet;

    let adapters = commands::adapters::get_network_adapters().await.unwrap();
    let has_adapters = !adapters.is_empty();
    let mut set = JoinSet::new();

    // Spawn 100 concurrent adapter queries
    for _ in 0..100 {
        set.spawn(async {
            let res = commands::adapters::get_network_adapters().await;
            assert!(res.is_ok());
            res.unwrap().len()
        });
    }

    // Spawn 100 concurrent telemetry queries
    for _ in 0..100 {
        set.spawn(async {
            let res = commands::telemetry::get_live_metrics().await;
            assert!(res.is_ok());
            res.unwrap().len()
        });
    }

    // Spawn 100 concurrent route evaluations with oscillating goals
    for i in 0..100 {
        let goal = if i % 2 == 0 { "latency" } else { "throughput" };
        set.spawn(async move {
            let res =
                commands::routes::evaluate_optimal_route(Some(goal.to_string()), None, None).await;
            if has_adapters {
                assert!(res.is_ok());
                res.unwrap().rankings.len()
            } else {
                assert!(res.is_err());
                0
            }
        });
    }

    // Spawn 50 concurrent route applies (must not panic)
    for i in 0..50 {
        let name = if i % 2 == 0 { "Wi-Fi" } else { "Ethernet" };
        set.spawn(async move {
            let _ = commands::routes::apply_preferred_route(name.to_string(), Some(true)).await;
            0usize
        });
    }

    // Spawn 50 emergency unlocks
    for _ in 0..50 {
        set.spawn(async {
            let res = commands::firewall::emergency_unlock().await;
            assert!(res.is_ok());
            res.unwrap().rules_flushed as usize
        });
    }

    let mut completed = 0;
    while let Some(res) = set.join_next().await {
        assert!(res.is_ok());
        completed += 1;
    }

    assert_eq!(
        completed, 400,
        "All 400 concurrent async invocations must resolve without panic"
    );
}

// ============================================================================
// 6. Expanded Adversarial Stress Suite
// ============================================================================

#[tokio::test]
async fn test_adversarial_timeout_precedence_and_aliases_unprivileged_fails_closed() {
    #[cfg(target_os = "linux")]
    if !nexus_net_lib::hal::linux::LinuxNetworkManager::has_net_admin_capability() {
        assert!(
            commands::firewall::set_gaming_lockdown(None, None, None, None, Some(45))
                .await
                .is_err()
        );
        assert!(
            commands::firewall::set_gaming_lockdown(None, Some(false), None, None, None)
                .await
                .is_err()
        );
        assert!(
            commands::firewall::set_gaming_lockdown(Some(false), Some(true), None, None, None)
                .await
                .is_err()
        );
    }
}

#[test]
fn test_adversarial_lockdown_request_serde_boundary_matrix() {
    // Empty JSON object defaults
    let empty_req: Result<LockdownRequest, _> = serde_json::from_str("{}");
    assert!(empty_req.is_ok());
    let req = empty_req.unwrap();
    assert_eq!(req.enabled, None);
    assert!(req.allowed_executables.is_empty());
    assert_eq!(req.timeout_minutes, None);

    // Aliased fields
    let alias_json = r#"{"enable": true, "lease_minutes": 25}"#;
    let alias_req: LockdownRequest = serde_json::from_str(alias_json).expect("alias serde");
    assert_eq!(alias_req.enabled, Some(true));
    assert_eq!(alias_req.timeout_minutes, Some(25));

    // Reject negative numbers
    let neg_json = r#"{"timeout_minutes": -1}"#;
    let neg_res: Result<LockdownRequest, _> = serde_json::from_str(neg_json);
    assert!(neg_res.is_err());

    // Reject float numbers
    let float_json = r#"{"timeout_minutes": 15.5}"#;
    let float_res: Result<LockdownRequest, _> = serde_json::from_str(float_json);
    assert!(float_res.is_err());

    // Reject string numbers
    let str_json = r#"{"timeout_minutes": "15"}"#;
    let str_res: Result<LockdownRequest, _> = serde_json::from_str(str_json);
    assert!(str_res.is_err());
}

#[test]
fn test_adversarial_adapter_info_minimal_and_forward_compatible() {
    // Absolute minimal required fields
    let minimal = r#"{
        "id": "eth_min",
        "name": "Ethernet Min",
        "link_speed_mbps": 100,
        "current_metric": 10
    }"#;
    let res: Result<AdapterInfo, _> = serde_json::from_str(minimal);
    assert!(res.is_ok(), "Minimal AdapterInfo must parse successfully");
    let info = res.unwrap();
    assert_eq!(info.id, "eth_min");
    assert_eq!(info.display_name, "");
    assert!(info.ip_addresses.is_empty());
    assert_eq!(info.gateway, None);
    assert!(!info.is_up);
    assert!(!info.is_wireless);
    assert_eq!(info.link_speed_mbps, 100);
    assert_eq!(info.current_metric, 10);
    assert_eq!(info.adapter_type, None);

    // Forward compatibility: unknown fields must be ignored without error
    let unknown_fields = r#"{
        "id": "eth_fwd",
        "name": "Ethernet Forward",
        "link_speed_mbps": 1000,
        "current_metric": 20,
        "future_field_v3": 42,
        "nested_metadata": {
            "driver_version": "2.1.0",
            "capabilities": ["offload", "checksum", "vlan"]
        }
    }"#;
    let fwd_res: Result<AdapterInfo, _> = serde_json::from_str(unknown_fields);
    assert!(fwd_res.is_ok(), "Unknown fields must be safely ignored");

    // 10,000 IP addresses in array
    let ips: Vec<String> = (0..10_000)
        .map(|i| format!("10.{}.{}.{}", (i >> 16) & 0xff, (i >> 8) & 0xff, i & 0xff))
        .collect();
    let ips_json = serde_json::to_string(&ips).unwrap();
    let big_ip_payload = format!(
        r#"{{
            "id": "eth_big",
            "name": "Ethernet Big",
            "ip_addresses": {},
            "link_speed_mbps": 10000,
            "current_metric": 5
        }}"#,
        ips_json
    );
    let big_res: Result<AdapterInfo, _> = serde_json::from_str(&big_ip_payload);
    assert!(big_res.is_ok(), "10k IPs should deserialize cleanly");
    assert_eq!(big_res.unwrap().ip_addresses.len(), 10_000);
}

#[test]
fn test_adversarial_all_models_serde_roundtrip() {
    // 1. LockdownResult
    let lr = LockdownResult {
        status: "active".to_string(),
        blocked_app_count_estimate: 15,
        expires_at_unix: 1800000000,
        active: true,
        blocked_interfaces: vec!["eth0".to_string(), "wlan0".to_string()],
        firewall_rules_count: 8,
        watchdog_lease_seconds: 900,
        message: "Lockdown test".to_string(),
    };
    let lr_json = serde_json::to_string(&lr).unwrap();
    let lr_de: LockdownResult = serde_json::from_str(&lr_json).unwrap();
    assert_eq!(lr, lr_de);

    // 2. EmergencyUnlockResult
    let er = EmergencyUnlockResult {
        cleared: true,
        message: "Emergency test".to_string(),
        success: true,
        rules_flushed: 12,
        metrics_restored: true,
    };
    let er_json = serde_json::to_string(&er).unwrap();
    let er_de: EmergencyUnlockResult = serde_json::from_str(&er_json).unwrap();
    assert_eq!(er, er_de);

    // 3. OptimizationResult
    let mut scores = std::collections::HashMap::new();
    scores.insert(
        "Wi-Fi".to_string(),
        RouteScore {
            composite: 95,
            latency_score: 96,
            stability_score: 98,
            throughput_score: 51,
        },
    );
    let mut rationales = std::collections::HashMap::new();
    rationales.insert("Wi-Fi".to_string(), "Optimal ping".to_string());
    let opt = OptimizationResult {
        recommended_adapter: "Wi-Fi".to_string(),
        explanation: "Rationale string".to_string(),
        rankings: vec![RouteRanking {
            name: "Wi-Fi".to_string(),
            score: 95,
            latency_score: 96,
            stability_score: 98,
            throughput_score: 51,
        }],
        current_adapter: "Ethernet".to_string(),
        confidence_score: 95,
        scores,
        rationales,
        should_switch: true,
    };
    let opt_json = serde_json::to_string(&opt).unwrap();
    let opt_de: OptimizationResult = serde_json::from_str(&opt_json).unwrap();
    assert_eq!(opt, opt_de);

    // 4. RouteApplyResult
    let rar = RouteApplyResult {
        success: true,
        active_preferred: "Wi-Fi".to_string(),
        metric_assigned: 5,
        adapter_name: "Wi-Fi".to_string(),
        assigned_metric: 5,
        message: "Applied".to_string(),
    };
    let rar_json = serde_json::to_string(&rar).unwrap();
    let rar_de: RouteApplyResult = serde_json::from_str(&rar_json).unwrap();
    assert_eq!(rar, rar_de);
}
