use serde::{Deserialize, Serialize};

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

impl AdapterInfo {
    pub fn mock_adapters() -> Vec<Self> {
        vec![
            Self {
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
            Self {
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
            Self {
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
}
