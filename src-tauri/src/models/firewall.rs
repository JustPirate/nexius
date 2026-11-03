use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockdownRequest {
    #[serde(alias = "enable", default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub allowed_executables: Vec<String>,
    #[serde(alias = "lease_minutes", default)]
    pub timeout_minutes: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockdownResult {
    // PROTOCOL.md fields
    pub status: String,
    pub blocked_app_count_estimate: u32,
    pub expires_at_unix: u64,

    // PROJECT.md fields
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub blocked_interfaces: Vec<String>,
    #[serde(default)]
    pub firewall_rules_count: u32,
    #[serde(default)]
    pub watchdog_lease_seconds: u32,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmergencyUnlockResult {
    // PROTOCOL.md fields
    pub cleared: bool,
    pub message: String,

    // PROJECT.md fields
    #[serde(default)]
    pub success: bool,
    #[serde(default)]
    pub rules_flushed: u32,
    #[serde(default)]
    pub metrics_restored: bool,
}
