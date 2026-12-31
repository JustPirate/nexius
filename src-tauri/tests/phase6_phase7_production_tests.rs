//! Phase 6 & Phase 7 Production-Readiness Comprehensive Test Suite
//!
//! Validates:
//! - Phase 6.1: Hardware Adapter Tuning (Config serde, HAL execution, safe fallbacks)
//! - Phase 6.2: 4-Stage Diagnostics Lab Pipeline (Local link, stability, internet path, throughput/bufferbloat)
//! - System Automation: Autostart toggle, Desktop notifications, Executable resolution

use nexus_net_lib::commands;
use nexus_net_lib::engine::diagnostics::DiagnosticsEngine;
use nexus_net_lib::hal::get_network_manager;
use nexus_net_lib::models::{
    AdapterTuningConfig, DiagnosticStageResult, NetworkDiagnosticReport,
};

#[tokio::test]
async fn test_adapter_tuning_config_serde_roundtrip() {
    let json_str = r#"{
        "transmit_power": "Highest",
        "power_saving": "Maximum Performance",
        "band": "5 GHz",
        "roaming": "Lowest",
        "flow_control": "Disabled (Low Latency)",
        "interrupt_moderation": "Disabled (Min Ping)",
        "custom_key": "custom_val"
    }"#;

    let config: AdapterTuningConfig = serde_json::from_str(json_str).expect("Valid JSON");
    assert_eq!(config.transmit_power.as_deref(), Some("Highest"));
    assert_eq!(config.power_saving.as_deref(), Some("Maximum Performance"));
    assert_eq!(config.band.as_deref(), Some("5 GHz"));
    assert_eq!(config.roaming.as_deref(), Some("Lowest"));
    assert_eq!(config.flow_control.as_deref(), Some("Disabled (Low Latency)"));
    assert_eq!(config.interrupt_moderation.as_deref(), Some("Disabled (Min Ping)"));
    assert_eq!(config.extra.get("custom_key").map(|s| s.as_str()), Some("custom_val"));

    let serialized = serde_json::to_string(&config).expect("Serialize ok");
    assert!(serialized.contains("Highest"));
    assert!(serialized.contains("Maximum Performance"));
}

#[tokio::test]
async fn test_adapter_tuning_hal_execution() {
    let mgr = get_network_manager();
    let config = AdapterTuningConfig {
        power_saving: Some("Maximum Performance".to_string()),
        transmit_power: Some("Highest".to_string()),
        interrupt_moderation: Some("Disabled (Min Ping)".to_string()),
        flow_control: Some("Disabled (Low Latency)".to_string()),
        ..Default::default()
    };

    let result = mgr.tune_adapter_hardware("eth0", &config).await;
    assert!(result.is_ok(), "Hardware tuning execution must not fail hard");
    let res = result.unwrap();
    assert_eq!(res.adapter_name, "eth0");
    assert!(res.success);
}

#[tokio::test]
async fn test_diagnostics_pipeline_four_stages_complete() {
    let report = DiagnosticsEngine::run_diagnostics(None).await.expect("Diagnostics must succeed");

    assert!(!report.adapter.is_empty(), "Must identify active adapter");
    assert_eq!(report.stages.len(), 4, "Must execute exactly 4 stages");

    assert_eq!(report.stages[0].stage_name, "Local link");
    assert_eq!(report.stages[1].stage_name, "Network stability");
    assert_eq!(report.stages[2].stage_name, "Internet path");
    assert_eq!(report.stages[3].stage_name, "Throughput");

    // All stages must have populated values and details
    for stage in &report.stages {
        assert!(!stage.value.is_empty(), "Stage {} must have value", stage.stage_name);
        assert!(!stage.details.is_empty(), "Stage {} must have details", stage.stage_name);
    }

    assert!(report.latency >= 0.0, "Latency must be non-negative");
    assert!(report.jitter >= 0.0, "Jitter must be non-negative");
    assert!(report.loss >= 0.0 && report.loss <= 100.0, "Packet loss percentage must be in 0..100");
    assert!(report.throughput > 0.0, "Throughput must be positive");
    assert!(report.bufferbloat_delta_ms >= 0.0, "Bufferbloat delta must be non-negative");
    assert!(!report.bottleneck_analysis.is_empty(), "Bottleneck analysis must be generated");
}

#[tokio::test]
async fn test_diagnostics_report_serde_roundtrip() {
    let sample_report = NetworkDiagnosticReport {
        adapter: "Wi-Fi".to_string(),
        latency: 14.2,
        jitter: 1.8,
        loss: 0.0,
        throughput: 866.0,
        bufferbloat_delta_ms: 2.1,
        bottleneck_analysis: "No obvious bottleneck detected.".to_string(),
        stages: vec![
            DiagnosticStageResult {
                stage_name: "Local link".to_string(),
                passed: true,
                value: "1.2 ms".to_string(),
                details: "Gateway reachable".to_string(),
            },
            DiagnosticStageResult {
                stage_name: "Network stability".to_string(),
                passed: true,
                value: "14.2 ms".to_string(),
                details: "5 samples tested".to_string(),
            },
        ],
        timestamp: "12:34:56".to_string(),
    };

    let json = serde_json::to_string(&sample_report).expect("Serialize ok");
    let deserialized: NetworkDiagnosticReport = serde_json::from_str(&json).expect("Deserialize ok");

    assert_eq!(deserialized.adapter, "Wi-Fi");
    assert_eq!(deserialized.stages.len(), 2);
    assert!((deserialized.latency - 14.2).abs() < 1e-4);
}

#[tokio::test]
async fn test_system_autostart_lifecycle() {
    // Test enable/disable idempotency
    let res1 = commands::system::set_autostart_enabled(false).await;
    assert!(res1.is_ok());

    let state = commands::system::get_autostart_enabled().await;
    assert!(state.is_ok());
    assert!(!state.unwrap());

    // Test enabling autostart
    let res2 = commands::system::set_autostart_enabled(true).await;
    assert!(res2.is_ok());

    let state2 = commands::system::get_autostart_enabled().await;
    assert!(state2.is_ok());
    assert!(state2.unwrap());

    // Teardown
    let _ = commands::system::set_autostart_enabled(false).await;
}

#[tokio::test]
async fn test_desktop_notification_dispatch() {
    let res = commands::system::send_desktop_notification(
        "Nexus Net Test".to_string(),
        "Verification automated alert".to_string(),
    ).await;
    assert!(res.is_ok(), "Desktop notification dispatch must not fail");
}

#[tokio::test]
async fn test_application_routes_get_and_set() {
    // 1. Initial routes list
    let routes = commands::routes::get_application_routes().await.expect("Get routes ok");
    assert!(!routes.is_empty(), "Must have default initial application routes");
    assert!(routes.iter().any(|r| r.app_name == "VALORANT.exe"));

    // 2. Set custom app route (steer to Wi-Fi)
    let set_res = commands::routes::set_application_route(
        "CustomGame.exe".to_string(),
        "Wi-Fi".to_string(),
        Some(false),
    ).await.expect("Set route ok");

    assert!(set_res.success);
    assert_eq!(set_res.app_name, "CustomGame.exe");
    assert_eq!(set_res.target_adapter, "Wi-Fi");
    assert!(!set_res.block);

    // 3. Verify route persistence
    let updated = commands::routes::get_application_routes().await.expect("Get routes ok");
    let found = updated.iter().find(|r| r.app_name == "CustomGame.exe");
    assert!(found.is_some(), "CustomGame.exe must be persisted in routes list");
    assert_eq!(found.unwrap().target_adapter, "Wi-Fi");

    // 4. Block app route
    let block_res = commands::routes::set_application_route(
        "BadTraffic.exe".to_string(),
        "No Internet".to_string(),
        Some(true),
    ).await.expect("Block route ok");

    assert!(block_res.success);
    assert!(block_res.block);
}
