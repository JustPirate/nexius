//! Milestone 15-C Integration Tests: Privilege Elevation Broker & UI Mode Badges
//!
//! Verifies:
//! - Feature 13: Privilege Elevation Broker (PrivilegeStatus models, Polkit policy XML, Tauri elevation commands, UI badges)

use std::fs;
use std::path::Path;
use std::sync::Mutex;

use nexus_net_lib::commands::privilege::{get_privilege_status, request_privilege_elevation};
use nexus_net_lib::models::PrivilegeStatus;

// Global mutex to serialize tests that manipulate process-wide environment variables
static ENV_MUTEX: Mutex<()> = Mutex::new(());

// ============================================================================
// FEATURE 13: Privilege Elevation Broker Tests
// ============================================================================

#[test]
fn test_f13_privilege_status_unprivileged_constructor() {
    let status = PrivilegeStatus::new_unprivileged(
        "linux",
        true,
        false,
        "Operating in telemetry and recommendation mode",
    );

    assert!(!status.is_elevated, "Must be unprivileged");
    assert_eq!(status.mode, "Recommendation & Telemetry Mode");
    assert_eq!(status.platform, "linux");
    assert!(status.polkit_available);
    assert!(!status.uac_available);
    assert_eq!(status.badge_label, "Recommendation & Telemetry Mode");
    assert_eq!(status.badge_css_class, "badge-unprivileged-telemetry");
}

#[test]
fn test_f13_privilege_status_elevated_constructor() {
    let status = PrivilegeStatus::new_elevated(
        "linux",
        true,
        false,
        "CAP_NET_ADMIN acquired; kernel policy routing active",
    );

    assert!(status.is_elevated, "Must be elevated");
    assert_eq!(status.mode, "Active Kernel Routing Mode");
    assert_eq!(status.platform, "linux");
    assert!(status.polkit_available);
    assert!(!status.uac_available);
    assert_eq!(status.badge_label, "Active Kernel Routing Mode");
    assert_eq!(status.badge_css_class, "badge-elevated-kernel");
}

#[test]
fn test_f13_privilege_status_windows_constructor() {
    let status_win = PrivilegeStatus::new_elevated(
        "windows",
        false,
        true,
        "Administrator privileges confirmed",
    );

    assert!(status_win.is_elevated);
    assert_eq!(status_win.platform, "windows");
    assert!(!status_win.polkit_available);
    assert!(status_win.uac_available);
    assert_eq!(status_win.badge_label, "Active Kernel Routing Mode");
    assert_eq!(status_win.badge_css_class, "badge-elevated-kernel");
}

#[test]
fn test_f13_privilege_status_serde_roundtrip() {
    let original = PrivilegeStatus::new_elevated(
        "linux",
        true,
        false,
        "Active kernel routing active",
    );

    let serialized = serde_json::to_string(&original).expect("Must serialize PrivilegeStatus");
    let deserialized: PrivilegeStatus =
        serde_json::from_str(&serialized).expect("Must deserialize PrivilegeStatus");

    assert_eq!(original, deserialized);
    assert!(deserialized.is_elevated);
    assert_eq!(deserialized.badge_css_class, "badge-elevated-kernel");
}

#[test]
fn test_f13_polkit_policy_file_validation() {
    let policy_path = if Path::new("packaging/linux/org.nexusnet.policy").exists() {
        Path::new("packaging/linux/org.nexusnet.policy")
    } else {
        Path::new("../packaging/linux/org.nexusnet.policy")
    };
    assert!(
        policy_path.exists(),
        "packaging/linux/org.nexusnet.policy must exist on disk"
    );

    let xml = fs::read_to_string(policy_path).expect("Failed to read org.nexusnet.policy");
    assert!(xml.contains("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("<!DOCTYPE policyconfig"));
    assert!(
        xml.contains("<action id=\"org.nexusnet.policy.kernel-route\">"),
        "Polkit policy must declare action org.nexusnet.policy.kernel-route"
    );
    assert!(xml.contains("<description>Nexus Net Kernel Routing Optimization</description>"));
    assert!(xml.contains("<message>Authentication is required to configure kernel policy routing tables.</message>"));
    assert!(xml.contains("<allow_any>auth_admin</allow_any>"));
    assert!(xml.contains("<allow_inactive>auth_admin</allow_inactive>"));
    assert!(xml.contains("<allow_active>auth_admin_keep</allow_active>"));
    assert!(
        xml.contains("<annotate key=\"org.freedesktop.policykit.exec.path\">/usr/libexec/nexus-net-helper</annotate>"),
        "Polkit policy must specify helper executable path"
    );
}

#[tokio::test]
async fn test_f13_command_get_privilege_status_schema() {
    let _guard = ENV_MUTEX.lock().unwrap();
    std::env::remove_var("NEXUS_FORCE_ELEVATED");
    std::env::remove_var("NEXUS_MOCK_ELEVATE");

    let status = get_privilege_status().await.expect("get_privilege_status must succeed");
    assert!(!status.mode.is_empty());
    assert!(!status.badge_label.is_empty());
    assert!(!status.badge_css_class.is_empty());

    if status.is_elevated {
        assert_eq!(status.mode, "Active Kernel Routing Mode");
        assert_eq!(status.badge_label, "Active Kernel Routing Mode");
        assert_eq!(status.badge_css_class, "badge-elevated-kernel");
    } else {
        assert_eq!(status.mode, "Recommendation & Telemetry Mode");
        assert_eq!(status.badge_label, "Recommendation & Telemetry Mode");
        assert_eq!(status.badge_css_class, "badge-unprivileged-telemetry");
    }
}

#[tokio::test]
async fn test_f13_command_get_privilege_status_forced_elevation() {
    let _guard = ENV_MUTEX.lock().unwrap();
    std::env::set_var("NEXUS_FORCE_ELEVATED", "1");

    let status = get_privilege_status().await.expect("get_privilege_status must succeed");
    assert!(status.is_elevated, "Must report elevated when NEXUS_FORCE_ELEVATED=1");
    assert_eq!(status.mode, "Active Kernel Routing Mode");
    assert_eq!(status.badge_label, "Active Kernel Routing Mode");
    assert_eq!(status.badge_css_class, "badge-elevated-kernel");

    std::env::remove_var("NEXUS_FORCE_ELEVATED");
}

#[tokio::test]
async fn test_f13_command_request_privilege_elevation_mock() {
    let _guard = ENV_MUTEX.lock().unwrap();
    std::env::remove_var("NEXUS_FORCE_ELEVATED");
    std::env::set_var("NEXUS_MOCK_ELEVATE", "1");

    let elevated = request_privilege_elevation()
        .await
        .expect("request_privilege_elevation with NEXUS_MOCK_ELEVATE must succeed");

    assert!(elevated.is_elevated);
    assert_eq!(elevated.mode, "Active Kernel Routing Mode");
    assert_eq!(elevated.badge_label, "Active Kernel Routing Mode");
    assert_eq!(elevated.badge_css_class, "badge-elevated-kernel");

    std::env::remove_var("NEXUS_MOCK_ELEVATE");
}

#[tokio::test]
async fn test_f13_command_request_elevation_already_elevated_noop() {
    let _guard = ENV_MUTEX.lock().unwrap();
    std::env::set_var("NEXUS_FORCE_ELEVATED", "1");

    let status = request_privilege_elevation()
        .await
        .expect("request_privilege_elevation when already elevated must succeed");

    assert!(status.is_elevated);
    assert_eq!(status.mode, "Active Kernel Routing Mode");

    std::env::remove_var("NEXUS_FORCE_ELEVATED");
}

#[test]
fn test_f13_ui_badge_styling_contract() {
    // Mode badge contract matching src-ui/js/screens/routeOptimizer.js and src-ui/css/style.css:
    // Elevated: class "badge-elevated-kernel", label "Active Kernel Routing Mode"
    // Unprivileged: class "badge-unprivileged-telemetry", label "Recommendation & Telemetry Mode"
    let unpriv = PrivilegeStatus::new_unprivileged("linux", true, false, "telemetry only");
    assert_eq!(unpriv.badge_css_class, "badge-unprivileged-telemetry");
    assert_eq!(unpriv.badge_label, "Recommendation & Telemetry Mode");

    let elev = PrivilegeStatus::new_elevated("linux", true, false, "kernel routing");
    assert_eq!(elev.badge_css_class, "badge-elevated-kernel");
    assert_eq!(elev.badge_label, "Active Kernel Routing Mode");
}
