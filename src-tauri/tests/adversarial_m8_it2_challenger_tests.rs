//! Empirical Challenger Stress & Verification Suite for Milestone 8 Iteration 2
//! Target: `src-tauri/src/hal/windows.rs` (`WindowsNetworkManager::classify_windows_adapter`)
//! Challenger: `challenger_m8_it2_1`

use nexus_net_lib::hal::windows::WindowsNetworkManager;
use tokio::task::JoinSet;

// ============================================================================
// 1. Authoritative Reproduction & Fix Verification for Sierra Wireless
// ============================================================================

#[test]
fn test_it2_sierra_wireless_em7455_authoritative_resolution() {
    // 1.1 Direct NDIS 244 with Sierra Wireless
    let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
        244,
        "Cellular 2",
        "Sierra Wireless EM7455",
    );
    assert_eq!(cat, "USB tethering", "Must map to USB tethering category");
    assert_eq!(typ, "Cellular", "Must map to Cellular interface type");
    assert!(!is_w, "Cellular must have is_wireless == false");
    assert!(is_c, "Cellular must have is_cellular == true");

    // 1.2 PowerShell Fallback (if_type = 0) with Name="Mobile Broadband", Desc="Sierra Wireless EM7455"
    let (cat0, typ0, is_w0, is_c0) = WindowsNetworkManager::classify_windows_adapter(
        0,
        "Mobile Broadband",
        "Sierra Wireless EM7455",
    );
    assert_eq!(cat0, "USB tethering");
    assert_eq!(typ0, "Cellular");
    assert!(!is_w0);
    assert!(is_c0);

    // 1.3 NDIS 243 with Sierra Wireless
    let (cat243, typ243, is_w243, is_c243) = WindowsNetworkManager::classify_windows_adapter(
        243,
        "Cellular",
        "Sierra Wireless EM7345 4G LTE",
    );
    assert_eq!(cat243, "USB tethering");
    assert_eq!(typ243, "Cellular");
    assert!(!is_w243);
    assert!(is_c243);
}

// ============================================================================
// 2. NDIS IfType Authoritative Precedence & Edge Case Matrix
// ============================================================================

#[test]
fn test_it2_ndis_iftype_edge_cases_and_precedence() {
    // 2.1 NDIS 71 (IF_TYPE_IEEE80211) must ALWAYS yield Wi-Fi, regardless of deceptive strings
    let deceptive_wifi_cases = [
        (71, "Cellular", "LTE Mobile Broadband Adapter"),
        (71, "Mobile Connection", "Sierra Wireless Gateway"),
        (71, "NDIS Adapter", "Remote NDIS Compatible Device"),
        (71, "Unknown", "Unknown"),
        (71, "", ""),
    ];
    for (if_type, name, desc) in deceptive_wifi_cases {
        let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!((cat, typ, is_w, is_c), ("Wi-Fi", "Wi-Fi", true, false),
            "NDIS 71 must override any descriptor keywords: name='{}', desc='{}'", name, desc);
    }

    // 2.2 NDIS 243 & 244 (IF_TYPE_WWANPP & IF_TYPE_WWANPP2) must ALWAYS yield Cellular, regardless of Wi-Fi strings
    let deceptive_cellular_cases = [
        (243, "Wi-Fi", "Intel Wi-Fi 6E AX211"),
        (243, "Wireless Network Connection", "Generic 802.11ac Adapter"),
        (244, "Wi-Fi 2", "Qualcomm Wireless 802.11ax"),
        (244, "Wireless LAN", "Broadcom Wireless Network Adapter"),
        (243, "Unknown", "Unknown"),
        (244, "", ""),
    ];
    for (if_type, name, desc) in deceptive_cellular_cases {
        let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!((cat, typ, is_w, is_c), ("USB tethering", "Cellular", false, true),
            "NDIS 243/244 must override any Wi-Fi keywords: if_type={}, name='{}', desc='{}'", if_type, name, desc);
    }

    // 2.3 Edge Case NDIS Types: 0, 6, 24, 131, u32::MAX, u32::MAX - 1
    // Standard Ethernet (no wireless or cellular keywords)
    let standard_ethernet_types = [0, 6, 24, 131, u32::MAX, u32::MAX - 1, 1, 999];
    for if_type in standard_ethernet_types {
        let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
            if_type,
            "Local Area Connection",
            "Intel(R) Ethernet Controller I225-V",
        );
        assert_eq!((cat, typ, is_w, is_c), ("Ethernet", "Ethernet", false, false),
            "Expected Ethernet fallback for if_type={}", if_type);
    }
}

// ============================================================================
// 3. Exhaustive Sierra Wireless & WWAN Ecosystem Matrix
// ============================================================================

#[test]
fn test_it2_sierra_wireless_and_wwan_fuzz_matrix() {
    let wwan_models = vec![
        // Sierra Wireless catalog
        (0, "Cellular", "Sierra Wireless EM7455 Qualcomm Snapdragon X7 LTE-A"),
        (0, "Mobile Broadband", "Sierra Wireless AirPrime EM7565 LTE-Advanced Pro"),
        (0, "Cellular 1", "Sierra Wireless EM7345 4G LTE"),
        (0, "WAN Adapter", "Sierra Wireless AirPrime EM9190 5G NR"),
        (0, "Mobile Data", "Sierra Wireless MC7700 Gobi 3000"),
        (0, "Cellular Connection", "Sierra Wireless MC7455"),
        (0, "Sierra Wireless Mobile", "Generic Modem Interface"),
        // Mixed casing for Sierra Wireless
        (0, "cellular", "sierra wireless em7455"),
        (0, "MOBILE BROADBAND", "SIERRA WIRELESS EM7565"),
        (0, "Cellular", "SiErRa WiReLeSs EM9190"),
        // Other OEM WWAN vendor models
        (0, "Cellular", "Fibocom L850-GL LTE Wireless Module"),
        (0, "Cellular 2", "Fibocom FM350-GL 5G Sub-6"),
        (0, "Mobile Broadband", "Telit LN940 Mobile Broadband"),
        (0, "Cellular", "Telit FN980m 5G WWAN"),
        (0, "Mobile Broadband", "Quectel EM120R-GL LTE-A"),
        (0, "Cellular", "Quectel RM500Q-GL 5G NR"),
        (0, "Mobile Broadband", "Qualcomm Snapdragon X55 5G Modem"),
        (0, "Cellular", "Qualcomm Snapdragon X65 5G WWAN Controller"),
        (0, "Mobile Broadband", "HUAWEI Mobile Connect - 3G Network Card"),
        (0, "Cellular", "Samsung Mobile USB Remote NDIS Network Device"),
        // USB Tethering Dongles
        (0, "Ethernet 3", "Remote NDIS Compatible Device"),
        (6, "Tethering", "USB RNDIS6 Adapter"),
        (0, "Tethered Device", "Android USB Tethering Interface"),
    ];

    for (if_type, name, desc) in wwan_models {
        let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!(
            (cat, typ, is_w, is_c),
            ("USB tethering", "Cellular", false, true),
            "Failed cellular classification for: if_type={}, name='{}', desc='{}'",
            if_type,
            name,
            desc
        );
    }
}

// ============================================================================
// 4. Wi-Fi Vendor Matrix & Case Sensitivity
// ============================================================================

#[test]
fn test_it2_wifi_vendor_matrix() {
    let wifi_models = vec![
        (0, "Wi-Fi", "Intel(R) Wi-Fi 6 AX200 160MHz"),
        (0, "Wi-Fi 2", "Intel(R) Wi-Fi 6E AX211 160MHz"),
        (0, "Wireless Network Connection", "Intel(R) Dual Band Wireless-AC 8265"),
        (0, "Wireless", "Killer Wireless-n/a/ac 1535 Wireless Network Adapter"),
        (0, "Wi-Fi", "Realtek RTL8821CE 802.11ac PCIe Adapter"),
        (0, "Wi-Fi", "MediaTek Wi-Fi 6E MT7922 (RZ616) 160MHz PCIe Adapter"),
        (0, "Wi-Fi", "Broadcom 802.11ac Wireless Network Adapter"),
        (0, "Wireless LAN", "Qualcomm Atheros QCA61x4A Wireless Network Adapter"),
        // Casing variations
        (0, "wi-fi", "intel wi-fi 6 ax200"),
        (0, "WI-FI", "REALTEK 802.11AC WIRELESS"),
        (0, "Wi-Fi", "QUALCOMM FASTCONNECT 6900 WI-FI 6E"),
    ];

    for (if_type, name, desc) in wifi_models {
        let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(if_type, name, desc);
        assert_eq!(
            (cat, typ, is_w, is_c),
            ("Wi-Fi", "Wi-Fi", true, false),
            "Failed Wi-Fi classification for: if_type={}, name='{}', desc='{}'",
            if_type,
            name,
            desc
        );
    }
}

// ============================================================================
// 5. Hostile Strings, Unicode, Nulls, & Extreme Payloads
// ============================================================================

#[test]
fn test_it2_hostile_strings_and_boundaries() {
    // 5.1 Empty and whitespace strings
    let (c1, t1, w1, cl1) = WindowsNetworkManager::classify_windows_adapter(0, "", "");
    assert_eq!((c1, t1, w1, cl1), ("Ethernet", "Ethernet", false, false));

    let (c2, t2, w2, cl2) = WindowsNetworkManager::classify_windows_adapter(0, "   ", "\t\r\n");
    assert_eq!((c2, t2, w2, cl2), ("Ethernet", "Ethernet", false, false));

    // 5.2 Unicode emojis and special characters
    let (c3, t3, w3, cl3) = WindowsNetworkManager::classify_windows_adapter(0, "📶 Mobile Broadband", "5G NR Modem");
    assert_eq!((c3, t3, w3, cl3), ("USB tethering", "Cellular", false, true));

    let (c4, t4, w4, cl4) = WindowsNetworkManager::classify_windows_adapter(0, "🛜 Wi-Fi Connection", "Dual Band 802.11ax");
    assert_eq!((c4, t4, w4, cl4), ("Wi-Fi", "Wi-Fi", true, false));

    // 5.3 Embedded nulls / control bytes
    let (c5, t5, w5, cl5) = WindowsNetworkManager::classify_windows_adapter(0, "Ethernet\0Exploit", "Intel\0I219-V");
    assert_eq!((c5, t5, w5, cl5), ("Ethernet", "Ethernet", false, false));

    // 5.4 64KB oversized string with keyword embedded at tail
    let mut large_name = "A".repeat(65536);
    large_name.push_str("cellular");
    let (c6, t6, w6, cl6) = WindowsNetworkManager::classify_windows_adapter(0, &large_name, "Oversized Payload");
    assert_eq!((c6, t6, w6, cl6), ("USB tethering", "Cellular", false, true));

    let mut large_desc = "B".repeat(65536);
    large_desc.push_str("sierra wireless");
    let (c7, t7, w7, cl7) = WindowsNetworkManager::classify_windows_adapter(0, "NormalName", &large_desc);
    assert_eq!((c7, t7, w7, cl7), ("USB tethering", "Cellular", false, true));
}

// ============================================================================
// 6. High-Throughput Concurrent Classification Stress
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_it2_concurrent_classification_hammer() {
    let mut tasks = JoinSet::new();
    let num_tasks = 200;

    for task_id in 0..num_tasks {
        tasks.spawn(async move {
            match task_id % 3 {
                0 => {
                    // Sierra Wireless Cellular
                    let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
                        0,
                        "Mobile Broadband",
                        "Sierra Wireless EM7455",
                    );
                    assert_eq!((cat, typ, is_w, is_c), ("USB tethering", "Cellular", false, true));
                }
                1 => {
                    // Wi-Fi
                    let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
                        71,
                        "Wi-Fi",
                        "Intel Wi-Fi 6E AX211",
                    );
                    assert_eq!((cat, typ, is_w, is_c), ("Wi-Fi", "Wi-Fi", true, false));
                }
                2 => {
                    // Ethernet
                    let (cat, typ, is_w, is_c) = WindowsNetworkManager::classify_windows_adapter(
                        6,
                        "Ethernet",
                        "Intel Ethernet Controller I225-V",
                    );
                    assert_eq!((cat, typ, is_w, is_c), ("Ethernet", "Ethernet", false, false));
                }
                _ => unreachable!(),
            }
        });
    }

    let mut finished = 0;
    while let Some(res) = tasks.join_next().await {
        assert!(res.is_ok(), "Concurrent classification task panicked");
        finished += 1;
    }
    assert_eq!(finished, num_tasks);
}
