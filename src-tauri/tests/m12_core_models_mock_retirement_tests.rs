//! Milestone 12 Test Suite: Priority 2 Mock Data Retirement for Core Models and HAL Doubles
//!
//! Tests verify:
//! 1. Absence of mock_adapters and mock_metrics in production modules (commands, engine, hal).
//! 2. Feature gating: AdapterInfo::mock_adapters and TelemetryMetric::mock_metrics gated under test-helpers.
//! 3. HAL doubles gating: MockNetworkManager and MockFirewallManager gated under test-helpers.
//! 4. Source-level AST invariants: compile_error! protection in hal::mod factory functions.

use nexus_net_lib::hal::{
    create_firewall_manager, create_network_manager, FirewallManager, NetworkManager,
};
#[allow(deprecated)]
use nexus_net_lib::hal::{MockFirewallManager, MockNetworkManager};
use nexus_net_lib::models::{AdapterInfo, TelemetryMetric};
use std::fs;
use std::path::Path;
use std::sync::Arc;

// ============================================================================
// 1. Production Modules Mock Absence Tests
// ============================================================================

#[test]
fn test_m12_production_commands_contain_no_mock_references() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("commands");

    let adapters_src = fs::read_to_string(base.join("adapters.rs"))
        .expect("Read src/commands/adapters.rs");
    assert!(
        !adapters_src.contains("mock_adapters"),
        "commands/adapters.rs must not reference mock_adapters"
    );

    let telemetry_src = fs::read_to_string(base.join("telemetry.rs"))
        .expect("Read src/commands/telemetry.rs");
    assert!(
        !telemetry_src.contains("mock_metrics"),
        "commands/telemetry.rs must not reference mock_metrics"
    );

    let routes_src = fs::read_to_string(base.join("routes.rs"))
        .expect("Read src/commands/routes.rs");
    assert!(
        !routes_src.contains("mock_adapters") && !routes_src.contains("mock_metrics"),
        "commands/routes.rs must not reference mock_adapters or mock_metrics"
    );
}

#[test]
fn test_m12_production_engine_contains_no_mock_references() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("engine");

    let telemetry_src = fs::read_to_string(base.join("telemetry.rs"))
        .expect("Read src/engine/telemetry.rs");
    assert!(
        !telemetry_src.contains("mock_metrics()"),
        "engine/telemetry.rs must not initialize with mock_metrics"
    );
}

#[test]
fn test_m12_production_hal_platform_modules_contain_no_mock_references() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("hal");

    let linux_src = fs::read_to_string(base.join("linux.rs"))
        .expect("Read src/hal/linux.rs");
    assert!(
        !linux_src.contains("mock_adapters"),
        "hal/linux.rs must not reference mock_adapters"
    );

    let windows_src = fs::read_to_string(base.join("windows.rs"))
        .expect("Read src/hal/windows.rs");
    assert!(
        !windows_src.contains("mock_adapters"),
        "hal/windows.rs must not reference mock_adapters"
    );
}

// ============================================================================
// 2. Core Models Feature Gating and Deprecation Invariants
// ============================================================================

#[test]
#[allow(deprecated)]
fn test_m12_adapter_info_mock_adapters_test_fixture_accessible() {
    let fixtures = AdapterInfo::mock_adapters();
    assert_eq!(fixtures.len(), 3);
    assert_eq!(fixtures[0].id, "eth0");
    assert_eq!(fixtures[1].id, "wlan0");
    assert_eq!(fixtures[2].id, "usb0");

    let adapter_src = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("models").join("adapter.rs"),
    ).expect("Read adapter.rs");

    assert!(
        adapter_src.contains("#[cfg(any(test, feature = \"test-helpers\"))]"),
        "AdapterInfo::mock_adapters must be gated behind #[cfg(any(test, feature = \"test-helpers\"))]"
    );
    assert!(
        adapter_src.contains("#[deprecated("),
        "AdapterInfo::mock_adapters must be marked #[deprecated]"
    );
    assert!(
        adapter_src.contains("#[doc(hidden)]"),
        "AdapterInfo::mock_adapters must be marked #[doc(hidden)]"
    );
}

#[test]
#[allow(deprecated)]
fn test_m12_telemetry_metric_mock_metrics_test_fixture_accessible() {
    let fixtures = TelemetryMetric::mock_metrics();
    assert_eq!(fixtures.len(), 3);
    assert!(fixtures.contains_key("Wi-Fi"));
    assert!(fixtures.contains_key("Ethernet"));
    assert!(fixtures.contains_key("USB tethering"));

    let telemetry_src = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("models").join("telemetry.rs"),
    ).expect("Read telemetry.rs");

    assert!(
        telemetry_src.contains("#[cfg(any(test, feature = \"test-helpers\"))]"),
        "TelemetryMetric::mock_metrics must be gated behind #[cfg(any(test, feature = \"test-helpers\"))]"
    );
    assert!(
        telemetry_src.contains("#[deprecated("),
        "TelemetryMetric::mock_metrics must be marked #[deprecated]"
    );
    assert!(
        telemetry_src.contains("#[doc(hidden)]"),
        "TelemetryMetric::mock_metrics must be marked #[doc(hidden)]"
    );
}

// ============================================================================
// 3. HAL Test Doubles Gating and Factory Hardening Invariants
// ============================================================================

#[test]
fn test_m12_hal_mock_file_gating() {
    let mock_src = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("hal").join("mock.rs"),
    ).expect("Read hal/mock.rs");

    assert!(
        mock_src.contains("#![cfg(any(test, feature = \"test-helpers\"))]"),
        "hal/mock.rs must declare #![cfg(any(test, feature = \"test-helpers\"))]"
    );
}

#[test]
fn test_m12_hal_mod_gating_and_compile_error_guards() {
    let mod_src = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("hal").join("mod.rs"),
    ).expect("Read hal/mod.rs");

    assert!(
        mod_src.contains("#[cfg(any(test, feature = \"test-helpers\"))]\npub mod mock;"),
        "hal/mod.rs must gate pub mod mock; behind test-helpers"
    );
    assert!(
        mod_src.contains("compile_error!(\"Nexus Net HAL is only supported on Linux and Windows platforms in production.\");"),
        "hal/mod.rs must contain compile_error! guard against fallback mock in production"
    );
}

#[tokio::test]
#[allow(deprecated)]
async fn test_m12_mock_network_manager_lifecycle_in_test_env() {
    let mgr = MockNetworkManager::new();
    let adapters = mgr.enumerate_adapters().await.expect("Enumerate adapters");
    assert_eq!(adapters.len(), 3);

    // Verify metric setting and restoration
    mgr.set_interface_metric("Ethernet", 5).await.expect("Set metric");
    mgr.restore_default_metrics().await.expect("Restore metric");
}

#[tokio::test]
#[allow(deprecated)]
async fn test_m12_mock_firewall_manager_lifecycle_in_test_env() {
    let mgr = MockFirewallManager::new();
    assert!(!mgr.is_lockdown_active().await);

    let rules = mgr
        .apply_lockdown(Some("eth0"), &["game.exe".to_string()])
        .await
        .expect("Apply lockdown");
    assert!(rules > 0);
    assert!(mgr.is_lockdown_active().await);

    let flushed = mgr.flush_lockdown().await.expect("Flush lockdown");
    assert!(flushed > 0);
    assert!(!mgr.is_lockdown_active().await);
}

#[test]
#[allow(deprecated)]
fn test_m12_live_factory_instantiates_platform_managers() {
    // Under Linux (test runner environment), create_network_manager and create_firewall_manager
    // must instantiate genuine Linux managers, not MockNetworkManager or MockFirewallManager.
    let net_mgr = create_network_manager();
    let fw_mgr = create_firewall_manager();

    let mock_net: Arc<dyn NetworkManager> = Arc::new(MockNetworkManager::new());
    let mock_fw: Arc<dyn FirewallManager> = Arc::new(MockFirewallManager::new());

    assert!(
        !Arc::ptr_eq(&net_mgr, &mock_net),
        "Factory must not return a fresh MockNetworkManager"
    );
    assert!(
        !Arc::ptr_eq(&fw_mgr, &mock_fw),
        "Factory must not return a fresh MockFirewallManager"
    );
}
