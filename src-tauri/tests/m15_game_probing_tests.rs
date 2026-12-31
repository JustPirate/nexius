//! Milestone 15-B Integration Tests: Game Server IP Discovery & Targeted Probing
//!
//! Verifies:
//! - Feature 6: Active Socket Table Inspection (/proc/net/udp, /proc/net/tcp, inode correlation)
//! - Feature 7: Regional Game Server Cluster Database (Riot, Valve SDR, Blizzard, EA, Epic)
//! - Feature 8: Targeted Game Endpoint Probing & Dynamic Telemetry Targets

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use tokio::net::UdpSocket;

use nexus_net_lib::engine::game_clusters::{
    get_cluster_by_process_name, get_clusters, match_cluster_by_ip, resolve_probe_target_for_game,
    GameServerDatabase,
};
use nexus_net_lib::engine::prober::{
    ProbeTargetType, UdpProber, A2S_PING_PAYLOAD, GENERIC_PROBE_HEADER,
};
use nexus_net_lib::engine::socket_inspector::{
    get_process_active_endpoints, SocketInspector,
};
use nexus_net_lib::engine::telemetry::TelemetryEngine;

// ============================================================================
// FEATURE 6: Active Socket Table Inspection Tests
// ============================================================================

#[test]
fn test_f6_proc_net_udp_endianness_and_address_parsing() {
    // 0189A8C0:0043 -> 192.168.137.1:67
    let ep = SocketInspector::parse_hex_v4_endpoint("0189A8C0:0043").expect("Must parse valid IPv4 hex");
    assert_eq!(ep.ip(), &Ipv4Addr::new(192, 168, 137, 1));
    assert_eq!(ep.port(), 67);

    // 2D82A068:C822 -> 104.160.130.45:51234
    // 2D=45, 82=130, A0=160, 68=104. Port C822=51234
    let ep_game = SocketInspector::parse_hex_v4_endpoint("2D82A068:C822").expect("Must parse game endpoint");
    assert_eq!(ep_game.ip(), &Ipv4Addr::new(104, 160, 130, 45));
    assert_eq!(ep_game.port(), 51234);

    // Roundtrip verification
    let formatted = SocketInspector::format_hex_v4_endpoint(&ep_game);
    assert_eq!(formatted, "2D82A068:C822");
}

#[test]
fn test_f6_proc_net_content_synthetic_parsing_and_inode_filtering() {
    let synthetic_proc_udp = "\
   sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops            
  100: 0100007F:1000 00000000:0000 07 00000000:00000000 00:00000000 00000000  1000        0 11111 2 0 0         
  101: 3500007F:0035 00000000:0000 07 00000000:00000000 00:00000000 00000000   101        0 22222 2 0 0         
  102: E889A8C0:C001 2D82A068:C822 01 00000000:00000000 00:00000000 00000000  1000        0 33333 2 0 0         
  103: E889A8C0:C002 0100007F:1234 01 00000000:00000000 00:00000000 00000000  1000        0 44444 2 0 0         
";

    let entries = SocketInspector::parse_proc_net_content(synthetic_proc_udp);
    assert_eq!(entries.len(), 4);

    let mut inode_pid_map = HashMap::new();
    let target_pid = 4242;
    inode_pid_map.insert(11111, target_pid); // Listening 0.0.0.0:0 -> must be filtered out
    inode_pid_map.insert(33333, target_pid); // Active 104.160.130.45:51234 -> must be included
    inode_pid_map.insert(44444, target_pid); // Loopback 127.0.0.1:1234 -> must be filtered out

    let endpoints = SocketInspector::extract_match_endpoints(&entries, target_pid, &inode_pid_map);
    assert_eq!(endpoints.len(), 1);
    assert_eq!(endpoints[0], "104.160.130.45:51234".parse().unwrap());
}

#[test]
fn test_f6_proc_net_tcp_synthetic_parsing() {
    let synthetic_proc_tcp = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode                                                     
   0: 0100007F:075B 00000000:0000 0A 00000000:00000000 00:00000000 00000000   130        0 55555 1 0 100 0 0 10 0                     
   1: E889A8C0:C003 0CF8859B:6987 01 00000000:00000000 00:00000000 00000000  1000        0 66666 2 0 100 0 0 10 0                     
";
    // 0CF8859B:6987 -> 0C=12, F8=248, 85=133, 9B=155 -> 155.133.248.12
    // Port 6987 = 27015 (Valve CS2 SDR)
    let entries = SocketInspector::parse_proc_net_content(synthetic_proc_tcp);
    assert_eq!(entries.len(), 2);

    let mut map = HashMap::new();
    map.insert(66666, 9999);
    let endpoints = SocketInspector::extract_match_endpoints(&entries, 9999, &map);
    assert_eq!(endpoints.len(), 1);
    assert_eq!(endpoints[0], "155.133.248.12:27015".parse().unwrap());
}

#[test]
fn test_f6_invalid_remote_endpoint_exclusion() {
    assert!(!SocketInspector::is_valid_remote_endpoint(&"0.0.0.0:0".parse().unwrap()));
    assert!(!SocketInspector::is_valid_remote_endpoint(&"0.0.0.0:27015".parse().unwrap()));
    assert!(!SocketInspector::is_valid_remote_endpoint(&"127.0.0.1:51234".parse().unwrap()));
    assert!(!SocketInspector::is_valid_remote_endpoint(&"127.0.0.53:53".parse().unwrap()));
    assert!(!SocketInspector::is_valid_remote_endpoint(&"255.255.255.255:80".parse().unwrap()));
    assert!(!SocketInspector::is_valid_remote_endpoint(&"224.0.0.251:5353".parse().unwrap()));
    assert!(!SocketInspector::is_valid_remote_endpoint(&"[::1]:80".parse().unwrap()));
    assert!(!SocketInspector::is_valid_remote_endpoint(&"104.160.130.45:0".parse().unwrap()));

    assert!(SocketInspector::is_valid_remote_endpoint(&"104.160.130.45:51234".parse().unwrap()));
    assert!(SocketInspector::is_valid_remote_endpoint(&"155.133.248.12:27015".parse().unwrap()));
    assert!(SocketInspector::is_valid_remote_endpoint(&"24.105.30.1:1119".parse().unwrap()));
}

#[test]
fn test_f6_live_process_active_endpoints_execution() {
    let my_pid = std::process::id();
    let endpoints = get_process_active_endpoints(my_pid);
    // Verified to execute without crashing or panicking on live OS
    log::info!("Live process endpoints count for PID {}: {}", my_pid, endpoints.len());
}

// ============================================================================
// FEATURE 7: Regional Game Server Database & Subnet Matching Tests
// ============================================================================

#[test]
fn test_f7_get_clusters_count() {
    let clusters = get_clusters();
    assert!(clusters.len() >= 5);
}

#[test]
fn test_f7_riot_direct_cluster_matching() {
    // NA West (104.160.130.0/24)
    let ip_west: IpAddr = "104.160.130.45".parse().unwrap();
    let (cluster_west, reg_west) = match_cluster_by_ip(ip_west).expect("Riot NA West match");
    assert_eq!(cluster_west.game_id, "riot_valorant");
    assert_eq!(reg_west.region_id, "na_west");

    // NA East (104.160.141.0/24)
    let ip_east: IpAddr = "104.160.141.10".parse().unwrap();
    let (cluster_east, reg_east) = match_cluster_by_ip(ip_east).expect("Riot NA East match");
    assert_eq!(cluster_east.game_id, "riot_valorant");
    assert_eq!(reg_east.region_id, "na_east");

    // EU Central (162.249.72.0/24)
    let ip_eu: IpAddr = "162.249.72.100".parse().unwrap();
    let (_cluster_eu, reg_eu) = match_cluster_by_ip(ip_eu).expect("Riot EU Central match");
    assert_eq!(reg_eu.region_id, "eu_central");
}

#[test]
fn test_f7_valve_sdr_cluster_matching() {
    // US West Seattle (155.133.248.0/24)
    let ip_sdr: IpAddr = "155.133.248.12".parse().unwrap();
    let (cluster, reg) = match_cluster_by_ip(ip_sdr).expect("Valve SDR US West match");
    assert_eq!(cluster.game_id, "valve_cs2");
    assert_eq!(reg.region_id, "sdr_us_west");

    // US East Sterling (162.254.192.0/24)
    let ip_east: IpAddr = "162.254.192.10".parse().unwrap();
    let (_, reg_east) = match_cluster_by_ip(ip_east).expect("Valve SDR US East match");
    assert_eq!(reg_east.region_id, "sdr_us_east");

    // Anycast Relays (155.133.224.0/19)
    let ip_anycast: IpAddr = "155.133.225.5".parse().unwrap();
    let (_, reg_anycast) = match_cluster_by_ip(ip_anycast).expect("Valve SDR Anycast match");
    assert_eq!(reg_anycast.region_id, "sdr_anycast");
}

#[test]
fn test_f7_blizzard_cluster_matching() {
    // US West Irvine (24.105.30.0/24)
    let ip_bnet: IpAddr = "24.105.30.1".parse().unwrap();
    let (cluster, reg) = match_cluster_by_ip(ip_bnet).expect("Blizzard US West match");
    assert_eq!(cluster.game_id, "blizzard_bnet");
    assert_eq!(reg.region_id, "bnet_us_west");

    // EU Frankfurt (185.60.112.0/22)
    let ip_eu: IpAddr = "185.60.112.157".parse().unwrap();
    let (_, reg_eu) = match_cluster_by_ip(ip_eu).expect("Blizzard EU match");
    assert_eq!(reg_eu.region_id, "bnet_eu");
}

#[test]
fn test_f7_ea_cluster_matching() {
    // NA East / Central (159.153.64.0/18)
    let ip_ea: IpAddr = "159.153.64.10".parse().unwrap();
    let (cluster, reg) = match_cluster_by_ip(ip_ea).expect("EA NA East match");
    assert_eq!(cluster.game_id, "ea_apex");
    assert_eq!(reg.region_id, "ea_na_east");
}

#[test]
fn test_f7_epic_games_cluster_matching() {
    // US East Virginia (3.80.0.0/12)
    let ip_epic: IpAddr = "3.80.12.34".parse().unwrap();
    let (cluster, reg) = match_cluster_by_ip(ip_epic).expect("Epic US East match");
    assert_eq!(cluster.game_id, "epic_fortnite");
    assert_eq!(reg.region_id, "epic_us_east");
}

#[test]
fn test_f7_longest_prefix_matching_precedence() {
    // Blizzard Americas is /16 (24.105.0.0/16) while US West is /24 (24.105.30.0/24)
    // 24.105.30.1 belongs to both; LPM must pick /24 (US West) over /16 (Americas)
    let ip: IpAddr = "24.105.30.1".parse().unwrap();
    let (_, reg) = match_cluster_by_ip(ip).expect("Must match");
    assert_eq!(reg.region_id, "bnet_us_west");

    // 24.105.10.1 matches only /16 (Americas)
    let ip_general: IpAddr = "24.105.10.1".parse().unwrap();
    let (_, reg_general) = match_cluster_by_ip(ip_general).expect("Must match general");
    assert_eq!(reg_general.region_id, "bnet_us_east");
}

#[test]
fn test_f7_unknown_ip_returns_none() {
    let unknown: IpAddr = "1.2.3.4".parse().unwrap();
    assert!(match_cluster_by_ip(unknown).is_none());
}

#[test]
fn test_f7_get_cluster_by_process_name_comprehensive() {
    assert_eq!(
        get_cluster_by_process_name("VALORANT-Win64-Shipping.exe").unwrap().game_id,
        "riot_valorant"
    );
    assert_eq!(
        get_cluster_by_process_name("cs2.exe").unwrap().game_id,
        "valve_cs2"
    );
    assert_eq!(
        get_cluster_by_process_name("Overwatch.exe").unwrap().game_id,
        "blizzard_bnet"
    );
    assert_eq!(
        get_cluster_by_process_name("r5apex.exe").unwrap().game_id,
        "ea_apex"
    );
    assert_eq!(
        get_cluster_by_process_name("fortniteclient-win64-shipping.exe").unwrap().game_id,
        "epic_fortnite"
    );
    assert!(get_cluster_by_process_name("calculator.exe").is_none());
}

#[test]
fn test_f7_resolve_probe_target_for_game_hierarchy() {
    let live_ep: SocketAddr = "104.160.130.45:51234".parse().unwrap();

    // 1. Detected endpoints take precedence
    let target1 = resolve_probe_target_for_game("VALORANT", &[live_ep]);
    assert_eq!(target1, live_ep);

    // 2. Regional fallback if detected endpoints are empty
    let target2 = resolve_probe_target_for_game("VALORANT", &[]);
    assert_eq!(target2, "104.160.130.1:51234".parse().unwrap());

    // 3. Fallback to Anycast DNS for unknown game
    let target3 = resolve_probe_target_for_game("NonExistentGame", &[]);
    assert_eq!(target3, "1.1.1.1:53".parse().unwrap());
}

#[test]
fn test_f7_game_server_database_compat_layer() {
    let clusters = GameServerDatabase::get_clusters();
    assert!(clusters.len() >= 5);

    let ip: IpAddr = "155.133.248.12".parse().unwrap();
    let (game, reg, target) = GameServerDatabase::match_ip(ip).expect("Must match");
    assert_eq!(game, "Counter-Strike 2");
    assert!(reg.contains("Valve SDR"));
    assert_eq!(target.port(), 27015);
}

// ============================================================================
// FEATURE 8: Targeted Game Endpoint Probing & Dynamic Telemetry Targets
// ============================================================================

#[tokio::test]
async fn test_f8_prober_valve_sdr_a2s_ping_loopback() {
    let server_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server_socket.local_addr().unwrap();

    let client_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let prober = UdpProber::with_target_type(
        client_socket,
        Some(server_addr),
        ProbeTargetType::SourceEnginePing,
    );

    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        let (len, peer) = server_socket.recv_from(&mut buf).await.unwrap();
        assert_eq!(&buf[..len], A2S_PING_PAYLOAD);
        // Source Engine reply header (\xFF\xFF\xFF\xFF\x6A)
        let resp = b"\xFF\xFF\xFF\xFF\x6Aj";
        server_socket.send_to(resp, peer).await.unwrap();
    });

    let rtt = prober.execute_probe().await.expect("A2S_PING probe must succeed");
    assert!(rtt.as_millis() < 500);
    responder.await.unwrap();
}

#[tokio::test]
async fn test_f8_prober_generic_udp_probe_loopback() {
    let server_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server_socket.local_addr().unwrap();

    let client_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let prober = UdpProber::with_target_type(
        client_socket,
        Some(server_addr),
        ProbeTargetType::GenericUdp,
    );

    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        let (len, peer) = server_socket.recv_from(&mut buf).await.unwrap();
        assert!(len >= 14);
        assert_eq!(&buf[..12], GENERIC_PROBE_HEADER);
        // Echo response back
        server_socket.send_to(&buf[..len], peer).await.unwrap();
    });

    let rtt = prober.execute_probe().await.expect("Generic UDP probe must succeed");
    assert!(rtt.as_millis() < 500);
    responder.await.unwrap();
}

#[tokio::test]
async fn test_f8_telemetry_engine_dynamic_target_switching() {
    let engine = TelemetryEngine::get_or_init();

    // Default should be None
    assert_eq!(engine.get_target_probe_endpoint().await, None);

    // Set dynamic match endpoint target
    let game_endpoint: SocketAddr = "104.160.130.45:51234".parse().unwrap();
    engine.set_target_probe_endpoint(Some(game_endpoint)).await;
    assert_eq!(engine.get_target_probe_endpoint().await, Some(game_endpoint));

    // Reset to None (fallback to 1.1.1.1:53)
    engine.set_target_probe_endpoint(None).await;
    assert_eq!(engine.get_target_probe_endpoint().await, None);
}
