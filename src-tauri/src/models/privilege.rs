//! Privilege Status and Elevation Broker Models
//!
//! Provides data structures representing system privilege elevation state,
//! operating modes ("Active Kernel Routing Mode" vs "Recommendation & Telemetry Mode"),
//! and platform-specific elevation broker availability (Polkit on Linux, UAC on Windows).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrivilegeStatus {
    pub is_elevated: bool,
    pub mode: String,
    pub platform: String,
    pub polkit_available: bool,
    pub uac_available: bool,
    pub message: String,
    pub badge_label: String,
    pub badge_css_class: String,
}

impl PrivilegeStatus {
    pub fn new_elevated(
        platform: &str,
        polkit_available: bool,
        uac_available: bool,
        message: &str,
    ) -> Self {
        Self {
            is_elevated: true,
            mode: "Active Kernel Routing Mode".to_string(),
            platform: platform.to_string(),
            polkit_available,
            uac_available,
            message: message.to_string(),
            badge_label: "Active Kernel Routing Mode".to_string(),
            badge_css_class: "badge-elevated-kernel".to_string(),
        }
    }

    pub fn new_unprivileged(
        platform: &str,
        polkit_available: bool,
        uac_available: bool,
        message: &str,
    ) -> Self {
        Self {
            is_elevated: false,
            mode: "Recommendation & Telemetry Mode".to_string(),
            platform: platform.to_string(),
            polkit_available,
            uac_available,
            message: message.to_string(),
            badge_label: "Recommendation & Telemetry Mode".to_string(),
            badge_css_class: "badge-unprivileged-telemetry".to_string(),
        }
    }
}
