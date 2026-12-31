use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub ip_addresses: Vec<String>,
    #[serde(default)]
    pub gateway: Option<String>,
    #[serde(default)]
    pub is_up: bool,
    #[serde(default)]
    pub is_wireless: bool,
    pub link_speed_mbps: u64,
    pub current_metric: u32,

    // Supplementary compatibility fields
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterProperty {
    pub key: String,
    pub label: String,
    pub description: String,
    pub category: String,
    pub value: String,
    pub options: Vec<String>,
    pub writable: bool,
}

/// Dual-stack IPv4/IPv6 interface metric status representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DualStackInterfaceMetrics {
    pub adapter_name: String,
    pub ipv4_metric: u32,
    pub ipv6_metric: u32,
    pub has_global_v6: bool,
}

/// Hardware adapter tuning configuration parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AdapterTuningConfig {
    #[serde(default)]
    pub transmit_power: Option<String>,
    #[serde(default)]
    pub power_saving: Option<String>,
    #[serde(default)]
    pub band: Option<String>,
    #[serde(default)]
    pub roaming: Option<String>,
    #[serde(default)]
    pub channel_width: Option<String>,
    #[serde(default)]
    pub wireless_mode: Option<String>,
    #[serde(default)]
    pub flow_control: Option<String>,
    #[serde(default)]
    pub energy_efficient: Option<String>,
    #[serde(default)]
    pub speed_duplex: Option<String>,
    #[serde(default)]
    pub interrupt_moderation: Option<String>,
    #[serde(default)]
    pub rss: Option<String>,
    #[serde(default)]
    pub jumbo_frames: Option<String>,
    #[serde(flatten)]
    pub extra: HashMap<String, String>,
}

/// Structured outcome of applying adapter hardware configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterTuningResult {
    pub success: bool,
    pub adapter_name: String,
    pub message: String,
    pub applied_settings: Vec<String>,
}
