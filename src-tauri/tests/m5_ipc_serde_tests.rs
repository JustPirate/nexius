//! Milestone 5 Feature F5.2: IPC Command Serde Tests
//!
//! Exhaustively verifies:
//! 1. Roundtrip serialization and deserialization for all 6 Tauri IPC commands:
//!    - get_adapters (AdapterInfo)
//!    - get_telemetry (HashMap<String, TelemetryMetric>)
//!    - get_route_recommendation (OptimizationResult, RouteRanking, RouteScore)
//!    - apply_route_metric (RouteApplyResult)
//!    - toggle_gaming_lockdown (LockdownRequest, LockdownResult)
//!    - emergency_unlock (EmergencyUnlockResult)
//! 2. Roundtrip serialization and deserialization for all 3 push event payloads:
//!    - telemetry://tick (TelemetryTickEvent)
//!    - route://auto-switched (RouteAutoSwitchedEvent)
//!    - game://detected (GameDetectedEvent)
//! 3. Protocol alias compatibility, missing field defaults, forward compatibility,
//!    and malformed payload rejection.

use nexus_net_lib::models::{
    AdapterInfo, EmergencyUnlockResult, GameDetectedEvent, LockdownRequest, LockdownResult,
    OptimizationResult, RouteApplyResult, RouteAutoSwitchedEvent, RouteRanking, RouteScore,
    TelemetryMetric, TelemetryTickEvent,
};
use std::collections::HashMap;

// ============================================================================
// 1. All 6 IPC Command Payloads Roundtrip Serde
// ============================================================================

/// Milestone 14 clean test fixture: returns sample AdapterInfo records for serde validation
fn sample_adapter_fixtures() -> Vec<AdapterInfo> {
    vec![
        AdapterInfo {
            id: "eth0".to_string(),
            name: "Ethernet".to_string(),
            display_name: "Intel(R) Ethernet Controller I225-V".to_string(),
            ip_addresses: vec!["192.168.1.150".to_string()],
            gateway: Some("192.168.1.1".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 1000,
            current_metric: 25,
            adapter_type: Some("Ethernet".to_string()),
            ip_address: Some("192.168.1.150".to_string()),
            is_active: Some(true),
            is_default: Some(false),
        },
        AdapterInfo {
            id: "wlan0".to_string(),
            name: "Wi-Fi".to_string(),
            display_name: "Intel(R) Wi-Fi 6E AX211 160MHz".to_string(),
            ip_addresses: vec!["192.168.1.151".to_string()],
            gateway: Some("192.168.1.1".to_string()),
            is_up: true,
            is_wireless: true,
            link_speed_mbps: 512,
            current_metric: 10,
            adapter_type: Some("Wi-Fi".to_string()),
            ip_address: Some("192.168.1.151".to_string()),
            is_active: Some(true),
            is_default: Some(true),
        },
        AdapterInfo {
            id: "usb0".to_string(),
            name: "USB tethering".to_string(),
            display_name: "Remote NDIS Compatible Device".to_string(),
            ip_addresses: vec!["192.168.42.129".to_string()],
            gateway: Some("192.168.42.1".to_string()),
            is_up: true,
            is_wireless: false,
            link_speed_mbps: 312,
            current_metric: 35,
            adapter_type: Some("Cellular".to_string()),
            ip_address: Some("192.168.42.129".to_string()),
            is_active: Some(true),
            is_default: Some(false),
        },
    ]
}

/// Milestone 14 clean test fixture: returns sample TelemetryMetric records for serde validation
fn sample_telemetry_fixtures() -> HashMap<String, TelemetryMetric> {
    let mut map = HashMap::new();
    map.insert(
        "Wi-Fi".to_string(),
        TelemetryMetric {
            latency_ms: 9.2,
            jitter_ms: 1.1,
            packet_loss_pct: 0.0,
            bytes_rx_sec: 67108864,
            bytes_tx_sec: 19398656,
            throughput_mbps: Some(512.0),
            last_updated: Some(1793235600),
        },
    );
    map.insert(
        "Ethernet".to_string(),
        TelemetryMetric {
            latency_ms: 21.0,
            jitter_ms: 2.4,
            packet_loss_pct: 0.0,
            bytes_rx_sec: 131072000,
            bytes_tx_sec: 131072000,
            throughput_mbps: Some(1000.0),
            last_updated: Some(1793235600),
        },
    );
    map.insert(
        "USB tethering".to_string(),
        TelemetryMetric {
            latency_ms: 28.0,
            jitter_ms: 4.8,
            packet_loss_pct: 0.0,
            bytes_rx_sec: 40894464,
            bytes_tx_sec: 12582912,
            throughput_mbps: Some(312.0),
            last_updated: Some(1793235600),
        },
    );
    map
}

#[test]
fn test_m5_serde_adapter_info_protocol_and_project_schemas() {
    let adapters = sample_adapter_fixtures();
    assert_eq!(adapters.len(), 3);

    for adapter in &adapters {
        let json_str = serde_json::to_string(adapter).expect("Serialize AdapterInfo");
        let parsed: AdapterInfo = serde_json::from_str(&json_str).expect("Deserialize AdapterInfo");
        assert_eq!(adapter, &parsed);
    }

    // Test PROTOCOL.md minimal schema
    let proto_json = r#"{
        "id": "eth0",
        "name": "Ethernet",
        "display_name": "Intel I225-V",
        "ip_addresses": ["192.168.1.100"],
        "gateway": "192.168.1.1",
        "is_up": true,
        "is_wireless": false,
        "link_speed_mbps": 1000,
        "current_metric": 10
    }"#;
    let from_proto: AdapterInfo =
        serde_json::from_str(proto_json).expect("Parse PROTOCOL.md schema");
    assert_eq!(from_proto.name, "Ethernet");
    assert_eq!(from_proto.link_speed_mbps, 1000);
    assert_eq!(from_proto.current_metric, 10);
    assert_eq!(from_proto.gateway.as_deref(), Some("192.168.1.1"));

    // Test PROJECT.md schema
    let proj_json = r#"{
        "id": "wlan0",
        "name": "Wi-Fi",
        "adapter_type": "Wi-Fi",
        "ip_address": "192.168.1.150",
        "is_active": true,
        "is_default": true,
        "current_metric": 20,
        "link_speed_mbps": 512
    }"#;
    let from_proj: AdapterInfo = serde_json::from_str(proj_json).expect("Parse PROJECT.md schema");
    assert_eq!(from_proj.name, "Wi-Fi");
    assert_eq!(from_proj.is_default, Some(true));
    assert_eq!(from_proj.ip_address.as_deref(), Some("192.168.1.150"));
}

#[test]
fn test_m5_serde_telemetry_metric_hashmap_roundtrip() {
    let metrics = sample_telemetry_fixtures();
    assert_eq!(metrics.len(), 3);

    let json_str = serde_json::to_string(&metrics).expect("Serialize TelemetryMetric map");
    let parsed: HashMap<String, TelemetryMetric> =
        serde_json::from_str(&json_str).expect("Deserialize TelemetryMetric map");
    assert_eq!(metrics, parsed);

    // Verify individual fields
    let wifi = parsed.get("Wi-Fi").expect("Wi-Fi metric present");
    assert_eq!(wifi.latency_ms, 9.2);
    assert_eq!(wifi.jitter_ms, 1.1);
    assert_eq!(wifi.packet_loss_pct, 0.0);
    assert_eq!(wifi.throughput_mbps, Some(512.0));
    assert_eq!(wifi.last_updated, Some(1793235600));
}

#[test]
fn test_m5_serde_optimization_result_and_route_scores() {
    let mut scores = HashMap::new();
    scores.insert(
        "Ethernet".to_string(),
        RouteScore {
            composite: 85,
            latency_score: 80,
            stability_score: 90,
            throughput_score: 100,
        },
    );

    let mut rationales = HashMap::new();
    rationales.insert("Ethernet".to_string(), "Optimal link.".to_string());

    let opt_result = OptimizationResult {
        recommended_adapter: "Ethernet".to_string(),
        explanation: "Ethernet has the strongest score.".to_string(),
        rankings: vec![RouteRanking {
            name: "Ethernet".to_string(),
            score: 85,
            latency_score: 80,
            stability_score: 90,
            throughput_score: 100,
        }],
        current_adapter: "Wi-Fi".to_string(),
        confidence_score: 85,
        scores,
        rationales,
        should_switch: true,
    };

    let json_str = serde_json::to_string(&opt_result).expect("Serialize OptimizationResult");
    let parsed: OptimizationResult =
        serde_json::from_str(&json_str).expect("Deserialize OptimizationResult");
    assert_eq!(opt_result, parsed);
    assert!(parsed.should_switch);
    assert_eq!(parsed.recommended_adapter, "Ethernet");
    assert_eq!(parsed.rankings[0].latency_score, 80);
}

#[test]
fn test_m5_serde_route_apply_result_roundtrip() {
    let result = RouteApplyResult {
        success: true,
        active_preferred: "Ethernet".to_string(),
        metric_assigned: 5,
        adapter_name: "Ethernet".to_string(),
        assigned_metric: 5,
        message: "Successfully assigned metric 5 to Ethernet.".to_string(),
    };

    let json_str = serde_json::to_string(&result).expect("Serialize RouteApplyResult");
    let parsed: RouteApplyResult =
        serde_json::from_str(&json_str).expect("Deserialize RouteApplyResult");
    assert_eq!(result, parsed);
    assert!(parsed.success);
    assert_eq!(parsed.metric_assigned, 5);
}

#[test]
fn test_m5_serde_lockdown_request_and_result_roundtrip() {
    // 1. Test PROTOCOL.md format with aliases: enabled & timeout_minutes
    let req_proto = r#"{
        "enabled": true,
        "allowed_executables": ["cs2.exe", "discord.exe"],
        "timeout_minutes": 15
    }"#;
    let parsed_req: LockdownRequest =
        serde_json::from_str(req_proto).expect("Parse LockdownRequest proto");
    assert_eq!(parsed_req.enabled, Some(true));
    assert_eq!(parsed_req.allowed_executables.len(), 2);
    assert_eq!(parsed_req.timeout_minutes, Some(15));

    // 2. Test PROJECT.md format with aliases: enable & lease_minutes
    let req_proj = r#"{
        "enable": true,
        "allowed_executables": ["valorant.exe"],
        "lease_minutes": 30
    }"#;
    let parsed_proj: LockdownRequest =
        serde_json::from_str(req_proj).expect("Parse LockdownRequest proj");
    assert_eq!(parsed_proj.enabled, Some(true));
    assert_eq!(parsed_proj.timeout_minutes, Some(30));

    // 3. Test LockdownResult roundtrip
    let res = LockdownResult {
        status: "active".to_string(),
        blocked_app_count_estimate: 42,
        expires_at_unix: 1793240000,
        active: true,
        blocked_interfaces: vec!["wlan0".to_string()],
        firewall_rules_count: 7,
        watchdog_lease_seconds: 900,
        message: "Gaming lockdown active.".to_string(),
    };
    let res_json = serde_json::to_string(&res).expect("Serialize LockdownResult");
    let parsed_res: LockdownResult =
        serde_json::from_str(&res_json).expect("Deserialize LockdownResult");
    assert_eq!(res, parsed_res);
}

#[test]
fn test_m5_serde_emergency_unlock_result_roundtrip() {
    let result = EmergencyUnlockResult {
        cleared: true,
        message: "All firewall restrictions removed; metrics normalized.".to_string(),
        success: true,
        rules_flushed: 6,
        metrics_restored: true,
    };

    let json_str = serde_json::to_string(&result).expect("Serialize EmergencyUnlockResult");
    let parsed: EmergencyUnlockResult =
        serde_json::from_str(&json_str).expect("Deserialize EmergencyUnlockResult");
    assert_eq!(result, parsed);
    assert!(parsed.cleared);
    assert!(parsed.success);
    assert_eq!(parsed.rules_flushed, 6);
}

// ============================================================================
// 2. All 3 Push Event Payloads Roundtrip Serde
// ============================================================================

#[test]
fn test_m5_serde_push_event_telemetry_tick() {
    let tick = TelemetryTickEvent {
        adapter: "Ethernet".to_string(),
        latency: 12.4,
        jitter: 1.8,
        loss: 0.0,
        throughput: Some(1000.0),
        timestamp: Some(1793235600000),
    };

    let json_str = serde_json::to_string(&tick).expect("Serialize TelemetryTickEvent");
    let parsed: TelemetryTickEvent =
        serde_json::from_str(&json_str).expect("Deserialize TelemetryTickEvent");
    assert_eq!(tick, parsed);

    // Test PROTOCOL.md minimal format without optional throughput and timestamp
    let min_tick_json = r#"{
        "adapter": "Wi-Fi",
        "latency": 24.5,
        "jitter": 3.2,
        "loss": 1.0
    }"#;
    let parsed_min: TelemetryTickEvent =
        serde_json::from_str(min_tick_json).expect("Parse minimal tick");
    assert_eq!(parsed_min.adapter, "Wi-Fi");
    assert_eq!(parsed_min.latency, 24.5);
    assert_eq!(parsed_min.throughput, None);
    assert_eq!(parsed_min.timestamp, None);
}

#[test]
fn test_m5_serde_push_event_route_auto_switched() {
    let event = RouteAutoSwitchedEvent {
        new_adapter: "Ethernet".to_string(),
        old_adapter: "Wi-Fi".to_string(),
        reason: "Ethernet score exceeded Wi-Fi by 25% for > 5.0s".to_string(),
        timestamp: Some(1793235700000),
    };

    let json_str = serde_json::to_string(&event).expect("Serialize RouteAutoSwitchedEvent");
    let parsed: RouteAutoSwitchedEvent =
        serde_json::from_str(&json_str).expect("Deserialize RouteAutoSwitchedEvent");
    assert_eq!(event, parsed);

    // Without timestamp
    let no_ts_json = r#"{
        "new_adapter": "Ethernet",
        "old_adapter": "Wi-Fi",
        "reason": "Carrier loss detected on Wi-Fi"
    }"#;
    let parsed_no_ts: RouteAutoSwitchedEvent =
        serde_json::from_str(no_ts_json).expect("Parse auto-switched event without ts");
    assert_eq!(parsed_no_ts.timestamp, None);
    assert_eq!(parsed_no_ts.new_adapter, "Ethernet");
}

#[test]
fn test_m5_serde_push_event_game_detected() {
    // 1. Full schema with executable_path and profile_applied
    let ev_full = GameDetectedEvent::new(
        "Counter-Strike 2",
        Some("C:\\Program Files (x86)\\Steam\\steamapps\\common\\Counter-Strike Global Offensive\\game\\bin\\win64\\cs2.exe".to_string()),
        "Competitive Latency",
    );
    let s_full = serde_json::to_string(&ev_full).expect("Serialize full GameDetectedEvent");
    let parsed_full: GameDetectedEvent =
        serde_json::from_str(&s_full).expect("Deserialize full GameDetectedEvent");
    assert_eq!(ev_full, parsed_full);

    // 2. PROTOCOL.md format with `profile` alias and missing executable_path
    let proto_json = r#"{
        "game_title": "VALORANT",
        "profile": "Ultra Low Latency"
    }"#;
    let parsed_proto: GameDetectedEvent =
        serde_json::from_str(proto_json).expect("Parse PROTOCOL.md game detected");
    assert_eq!(parsed_proto.game_title, "VALORANT");
    assert_eq!(parsed_proto.profile_applied, "Ultra Low Latency");
    assert_eq!(parsed_proto.executable_path, None);
}

// ============================================================================
// 3. Forward Compatibility, Missing Fields, and Malformed JSON Rejection
// ============================================================================

#[test]
fn test_m5_serde_forward_compatibility_extra_fields() {
    // Extra unknown fields from future protocol extensions must not cause failure
    let json_with_extra = r#"{
        "id": "eth0",
        "name": "Ethernet",
        "link_speed_mbps": 1000,
        "current_metric": 25,
        "future_hardware_accel_flag": true,
        "future_vendor_uuid": "c3d4e5f6-1234-5678-9abc-def012345678"
    }"#;
    let parsed: Result<AdapterInfo, _> = serde_json::from_str(json_with_extra);
    assert!(
        parsed.is_ok(),
        "Extra unknown fields must be ignored gracefully"
    );
    let adapter = parsed.unwrap();
    assert_eq!(adapter.name, "Ethernet");
    assert_eq!(adapter.link_speed_mbps, 1000);
}

#[test]
fn test_m5_serde_missing_optional_fields_null_safety() {
    // Payload with missing optional fields should default safely
    let minimal_lockdown = r#"{}"#;
    let req: LockdownRequest =
        serde_json::from_str(minimal_lockdown).expect("Default LockdownRequest");
    assert_eq!(req.enabled, None);
    assert!(req.allowed_executables.is_empty());
    assert_eq!(req.timeout_minutes, None);
}

#[test]
fn test_m5_serde_malformed_json_rejection() {
    // Syntax error: truncated JSON
    let truncated = r#"{"name": "Ethernet", "link_speed"#;
    let res: Result<AdapterInfo, _> = serde_json::from_str(truncated);
    assert!(res.is_err());

    // Type error: string passed where u32 expected
    let type_mismatch = r#"{
        "id": "eth0",
        "name": "Ethernet",
        "link_speed_mbps": "invalid_speed_string",
        "current_metric": 25
    }"#;
    let res2: Result<AdapterInfo, _> = serde_json::from_str(type_mismatch);
    assert!(res2.is_err());
}

#[test]
fn test_m5_serde_extreme_values_and_saturation() {
    // Test u64::MAX in link_speed_mbps
    let extreme_json = format!(
        r#"{{
            "id": "opt0",
            "name": "Optical",
            "link_speed_mbps": {},
            "current_metric": 0
        }}"#,
        u64::MAX
    );
    let parsed: AdapterInfo =
        serde_json::from_str(&extreme_json).expect("Parse extreme u64::MAX link speed");
    assert_eq!(parsed.link_speed_mbps, u64::MAX);

    // Test large string buffer (1MB string in reason)
    let big_string = "a".repeat(1_000_000);
    let big_event = RouteAutoSwitchedEvent {
        new_adapter: "Ethernet".to_string(),
        old_adapter: "Wi-Fi".to_string(),
        reason: big_string.clone(),
        timestamp: None,
    };
    let s = serde_json::to_string(&big_event).expect("Serialize 1MB string payload");
    let parsed_big: RouteAutoSwitchedEvent =
        serde_json::from_str(&s).expect("Deserialize 1MB string payload");
    assert_eq!(parsed_big.reason.len(), 1_000_000);
}
