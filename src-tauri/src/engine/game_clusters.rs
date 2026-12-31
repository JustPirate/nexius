//! Regional Game Server Cluster Database & Targeted Probe Resolver
//!
//! Curated database of regional game server cluster ranges:
//! - Riot Direct (AS6507 — Valorant, League of Legends)
//! - Valve SDR (Steam Datagram Relay, AS32590 — Counter-Strike 2, Dota 2, TF2)
//! - Blizzard Battle.net (AS57976, AS393967 — Overwatch 2, Diablo IV)
//! - Electronic Arts (AS44217, AS17334 — Apex Legends, Battlefield)
//! - Epic Games (Fortnite, Rocket League)
//!
//! Provides Longest Prefix Match (LPM) CIDR subnet matching, process-to-cluster lookup,
//! and probe target resolution.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};

/// Represents a single regional datacenter cluster belonging to a game provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionalCluster {
    pub region_id: &'static str,
    pub region_code: &'static str,
    pub region_name: &'static str,
    pub probe_targets: &'static [SocketAddr],
    pub ping_target: SocketAddr,
    pub cidr_ranges: &'static [&'static str],
}

/// Represents a game provider / cluster definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameServerCluster {
    pub provider_id: &'static str,
    pub provider_name: &'static str,
    pub game_id: &'static str,
    pub game_name: &'static str,
    pub game_identifiers: &'static [&'static str],
    pub process_names: &'static [&'static str],
    pub regions: &'static [RegionalCluster],
}

// ============================================================================
// Curated Regional Game Server Clusters
// ============================================================================

const RIOT_REGIONS: &[RegionalCluster] = &[
    RegionalCluster {
        region_id: "na_west",
        region_code: "na_west",
        region_name: "US West (Northern California)",
        probe_targets: &[
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 130, 1), 51234)),
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 141, 1), 80)),
        ],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 130, 1), 51234)),
        cidr_ranges: &["104.160.130.0/24"],
    },
    RegionalCluster {
        region_id: "na_east",
        region_code: "na_east",
        region_name: "US East (Virginia)",
        probe_targets: &[
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 141, 1), 51234)),
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 130, 1), 80)),
        ],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 141, 1), 51234)),
        cidr_ranges: &["104.160.141.0/24", "162.249.72.0/22"],
    },
    RegionalCluster {
        region_id: "eu_central",
        region_code: "eu_central",
        region_name: "Europe Central (Frankfurt)",
        probe_targets: &[
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(162, 249, 72, 1), 51234)),
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 142, 1), 80)),
        ],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(162, 249, 72, 1), 51234)),
        cidr_ranges: &["104.160.142.0/24", "162.249.72.0/24"],
    },
    RegionalCluster {
        region_id: "eu_north",
        region_code: "eu_north",
        region_name: "Europe North (Stockholm)",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(104, 160, 143, 1),
            80,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 143, 1), 80)),
        cidr_ranges: &["104.160.143.0/24"],
    },
    RegionalCluster {
        region_id: "ap",
        region_code: "ap",
        region_name: "Asia Pacific (Tokyo / Seoul)",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(104, 160, 156, 1),
            80,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(104, 160, 156, 1), 80)),
        cidr_ranges: &["104.160.156.0/24"],
    },
];

const VALVE_REGIONS: &[RegionalCluster] = &[
    RegionalCluster {
        region_id: "sdr_us_west",
        region_code: "sdr_us_west",
        region_name: "Valve SDR US West (Seattle)",
        probe_targets: &[
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(155, 133, 248, 12), 27015)),
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(162, 254, 196, 1), 27015)),
        ],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(155, 133, 248, 12), 27015)),
        cidr_ranges: &["155.133.248.0/24", "162.254.196.0/24"],
    },
    RegionalCluster {
        region_id: "sdr_us_east",
        region_code: "sdr_us_east",
        region_name: "Valve SDR US East (Sterling)",
        probe_targets: &[
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(162, 254, 192, 10), 27015)),
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(162, 254, 193, 1), 27015)),
        ],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(162, 254, 192, 10), 27015)),
        cidr_ranges: &["162.254.192.0/24", "162.254.193.0/24"],
    },
    RegionalCluster {
        region_id: "sdr_eu_west",
        region_code: "sdr_eu_west",
        region_name: "Valve SDR EU West (Luxembourg)",
        probe_targets: &[
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(155, 133, 230, 1), 27015)),
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(162, 254, 197, 1), 27015)),
        ],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(155, 133, 230, 1), 27015)),
        cidr_ranges: &["155.133.230.0/24", "162.254.197.0/24"],
    },
    RegionalCluster {
        region_id: "sdr_eu_central",
        region_code: "sdr_eu_central",
        region_name: "Valve SDR EU Central (Frankfurt)",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(162, 254, 195, 1),
            27015,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(162, 254, 195, 1), 27015)),
        cidr_ranges: &["162.254.195.0/24"],
    },
    RegionalCluster {
        region_id: "sdr_eu_north",
        region_code: "sdr_eu_north",
        region_name: "Valve SDR EU North (Stockholm)",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(162, 254, 198, 1),
            27015,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(162, 254, 198, 1), 27015)),
        cidr_ranges: &["162.254.198.0/24"],
    },
    RegionalCluster {
        region_id: "sdr_anycast",
        region_code: "sdr_anycast",
        region_name: "Valve SDR Anycast Relays",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(155, 133, 224, 1),
            27015,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(155, 133, 224, 1), 27015)),
        cidr_ranges: &["155.133.224.0/19"],
    },
];

const BLIZZARD_REGIONS: &[RegionalCluster] = &[
    RegionalCluster {
        region_id: "bnet_us_west",
        region_code: "bnet_us_west",
        region_name: "Blizzard US West (Irvine)",
        probe_targets: &[
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(24, 105, 30, 1), 3724)),
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(24, 105, 30, 1), 1119)),
        ],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(24, 105, 30, 1), 3724)),
        cidr_ranges: &["24.105.30.0/24"],
    },
    RegionalCluster {
        region_id: "bnet_us_east",
        region_code: "bnet_us",
        region_name: "Blizzard Americas",
        probe_targets: &[
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(24, 105, 0, 1), 3724)),
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(24, 105, 62, 1), 1119)),
        ],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(24, 105, 0, 1), 3724)),
        cidr_ranges: &["24.105.0.0/16", "24.105.62.0/24"],
    },
    RegionalCluster {
        region_id: "bnet_eu",
        region_code: "bnet_eu",
        region_name: "Blizzard Europe",
        probe_targets: &[
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(137, 221, 100, 1), 3724)),
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(185, 60, 112, 157), 1119)),
        ],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(137, 221, 100, 1), 3724)),
        cidr_ranges: &["137.221.0.0/16", "185.60.112.0/22", "37.244.0.0/16"],
    },
    RegionalCluster {
        region_id: "bnet_asia",
        region_code: "bnet_asia",
        region_name: "Blizzard Asia (Seoul / Taipei)",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(211, 234, 110, 1),
            1119,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(211, 234, 110, 1), 1119)),
        cidr_ranges: &["211.234.110.0/24"],
    },
];

const EA_REGIONS: &[RegionalCluster] = &[
    RegionalCluster {
        region_id: "ea_na_east",
        region_code: "ea_na_east",
        region_name: "EA NA East / Central",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(159, 153, 64, 1),
            443,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(159, 153, 64, 1), 443)),
        cidr_ranges: &["159.153.64.0/18"],
    },
    RegionalCluster {
        region_id: "ea_na_west",
        region_code: "ea_na_west",
        region_name: "EA NA West",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(159, 153, 0, 1),
            443,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(159, 153, 0, 1), 443)),
        cidr_ranges: &["159.153.0.0/18"],
    },
    RegionalCluster {
        region_id: "ea_eu_west",
        region_code: "ea_eu_west",
        region_name: "EA Europe West",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(159, 153, 92, 1),
            443,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(159, 153, 92, 1), 443)),
        cidr_ranges: &["159.153.92.0/22"],
    },
];

const EPIC_REGIONS: &[RegionalCluster] = &[
    RegionalCluster {
        region_id: "epic_us_east",
        region_code: "epic_us_east",
        region_name: "Epic Games US East (Virginia)",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(3, 80, 0, 1),
            443,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(3, 80, 0, 1), 443)),
        cidr_ranges: &["3.80.0.0/12", "54.240.0.0/16"],
    },
    RegionalCluster {
        region_id: "epic_us_west",
        region_code: "epic_us_west",
        region_name: "Epic Games US West (Oregon)",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(52, 9, 0, 1),
            443,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(52, 9, 0, 1), 443)),
        cidr_ranges: &["52.9.0.0/16", "52.84.0.0/15"],
    },
    RegionalCluster {
        region_id: "epic_eu_central",
        region_code: "epic_eu_central",
        region_name: "Epic Games EU Central (Frankfurt)",
        probe_targets: &[SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(18, 194, 0, 1),
            443,
        ))],
        ping_target: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(18, 194, 0, 1), 443)),
        cidr_ranges: &["18.194.0.0/15", "35.156.0.0/14"],
    },
];

pub static GAME_SERVER_CLUSTERS: &[GameServerCluster] = &[
    GameServerCluster {
        provider_id: "riot_direct",
        provider_name: "Riot Direct",
        game_id: "riot_valorant",
        game_name: "VALORANT",
        game_identifiers: &["valorant", "league_of_legends", "lol", "riot"],
        process_names: &[
            "VALORANT-Win64-Shipping.exe",
            "valorant.exe",
            "VALORANT",
            "leagueclient.exe",
            "league of legends.exe",
            "riotclient.exe",
        ],
        regions: RIOT_REGIONS,
    },
    GameServerCluster {
        provider_id: "valve_sdr",
        provider_name: "Valve SDR",
        game_id: "valve_cs2",
        game_name: "Counter-Strike 2",
        game_identifiers: &[
            "cs2",
            "counter_strike_2",
            "counter-strike 2",
            "dota2",
            "tf2",
            "team_fortress_2",
            "valve",
        ],
        process_names: &[
            "cs2.exe",
            "cs2",
            "csgo.exe",
            "dota2.exe",
            "dota2",
            "tf_win64.exe",
            "hl2.exe",
        ],
        regions: VALVE_REGIONS,
    },
    GameServerCluster {
        provider_id: "blizzard_bnet",
        provider_name: "Blizzard Battle.net",
        game_id: "blizzard_bnet",
        game_name: "Battle.net / Overwatch",
        game_identifiers: &[
            "overwatch_2",
            "overwatch",
            "diablo_4",
            "diabloiv",
            "battlenet",
            "blizzard",
            "battle.net",
        ],
        process_names: &[
            "Overwatch.exe",
            "overwatch.exe",
            "Battle.net.exe",
            "battle.net.exe",
            "diablo iv.exe",
            "diabloiv.exe",
            "agent.exe",
        ],
        regions: BLIZZARD_REGIONS,
    },
    GameServerCluster {
        provider_id: "electronic_arts",
        provider_name: "Electronic Arts",
        game_id: "ea_apex",
        game_name: "Apex Legends",
        game_identifiers: &["apex_legends", "apex", "battlefield_2042", "bf2042", "ea", "origin"],
        process_names: &[
            "r5apex.exe",
            "bf2042.exe",
            "eadesktop.exe",
            "ea.exe",
            "origin.exe",
        ],
        regions: EA_REGIONS,
    },
    GameServerCluster {
        provider_id: "epic_games",
        provider_name: "Epic Games",
        game_id: "epic_fortnite",
        game_name: "Fortnite",
        game_identifiers: &["fortnite", "rocket_league", "epic", "epicgames"],
        process_names: &[
            "fortniteclient-win64-shipping.exe",
            "rocketleague.exe",
            "epicgameslauncher.exe",
        ],
        regions: EPIC_REGIONS,
    },
];

// ============================================================================
// CIDR Matching Helpers
// ============================================================================

/// Parses an IPv4 CIDR string (e.g. "104.160.130.0/24") into network address and prefix length.
pub fn parse_cidr_v4(cidr: &str) -> Option<(Ipv4Addr, u8)> {
    let mut parts = cidr.split('/');
    let ip_str = parts.next()?;
    let prefix_str = parts.next()?;
    let ip: Ipv4Addr = ip_str.parse().ok()?;
    let prefix: u8 = prefix_str.parse().ok()?;
    if prefix <= 32 {
        Some((ip, prefix))
    } else {
        None
    }
}

/// Checks whether an IPv4 address belongs to a specified CIDR subnet.
pub fn cidr_contains_v4(network: Ipv4Addr, prefix: u8, target: Ipv4Addr) -> bool {
    if prefix > 32 {
        return false;
    }
    let mask = if prefix == 0 {
        0
    } else if prefix == 32 {
        0xFFFF_FFFF
    } else {
        !((1u32 << (32 - prefix)) - 1)
    };
    (u32::from(target) & mask) == (u32::from(network) & mask)
}

// ============================================================================
// Public Lookup & Resolution API
// ============================================================================

/// Returns reference to all configured game server clusters.
pub fn get_clusters() -> &'static [GameServerCluster] {
    GAME_SERVER_CLUSTERS
}

/// Matches an IP address to a known game server cluster and region using Longest Prefix Match (LPM).
pub fn match_cluster_by_ip(
    ip: IpAddr,
) -> Option<(&'static GameServerCluster, &'static RegionalCluster)> {
    if let IpAddr::V4(v4) = ip {
        let mut best_match: Option<(u8, &'static GameServerCluster, &'static RegionalCluster)> =
            None;

        for cluster in GAME_SERVER_CLUSTERS {
            for region in cluster.regions {
                for cidr in region.cidr_ranges {
                    if let Some((net, prefix)) = parse_cidr_v4(cidr) {
                        if cidr_contains_v4(net, prefix, v4) {
                            if best_match
                                .as_ref()
                                .map_or(true, |(best_len, _, _)| prefix > *best_len)
                            {
                                best_match = Some((prefix, cluster, region));
                            }
                        }
                    }
                }
            }
        }

        best_match.map(|(_, cluster, region)| (cluster, region))
    } else {
        None
    }
}

/// Matches a process name, executable filename, or game identifier to a cluster definition.
pub fn get_cluster_by_process_name(exe_name: &str) -> Option<&'static GameServerCluster> {
    let lower = exe_name.to_lowercase();
    for cluster in GAME_SERVER_CLUSTERS {
        if cluster.game_name.to_lowercase() == lower
            || cluster.game_id.to_lowercase() == lower
            || cluster.provider_id.to_lowercase() == lower
            || cluster.provider_name.to_lowercase() == lower
            || cluster.process_names.iter().any(|p| p.to_lowercase() == lower)
            || cluster.game_identifiers.iter().any(|g| g.to_lowercase() == lower)
        {
            return Some(cluster);
        }
    }
    None
}

/// Resolves the optimal targeted probe destination for a detected game:
/// 1. If live match endpoints are detected, return the first endpoint (or one matching a cluster).
/// 2. If no live endpoints are available, fall back to the primary regional cluster probe target.
/// 3. If the game is unknown, fall back to Anycast DNS (1.1.1.1:53).
pub fn resolve_probe_target_for_game(
    game_name: &str,
    detected_endpoints: &[SocketAddr],
) -> SocketAddr {
    // 1. If any detected endpoints exist, prefer them
    if let Some(&endpoint) = detected_endpoints.first() {
        // If one of the endpoints directly matches a known cluster, prefer that
        for ep in detected_endpoints {
            if match_cluster_by_ip(ep.ip()).is_some() {
                return *ep;
            }
        }
        return endpoint;
    }

    // 2. Fall back to regional cluster target for the specified game
    if let Some(cluster) = get_cluster_by_process_name(game_name) {
        if let Some(region) = cluster.regions.first() {
            return region.ping_target;
        }
    }

    // 3. Fallback to Anycast DNS
    "1.1.1.1:53".parse().unwrap()
}

/// Compatibility wrapper struct providing static query methods.
pub struct GameServerDatabase;

impl GameServerDatabase {
    pub fn get_clusters() -> &'static [GameServerCluster] {
        get_clusters()
    }

    pub fn match_ip(ip: IpAddr) -> Option<(String, String, SocketAddr)> {
        match_cluster_by_ip(ip).map(|(cluster, region)| {
            (
                cluster.game_name.to_string(),
                region.region_name.to_string(),
                region.ping_target,
            )
        })
    }

    pub fn match_cluster_by_ip(
        ip: IpAddr,
    ) -> Option<(&'static GameServerCluster, &'static RegionalCluster)> {
        match_cluster_by_ip(ip)
    }

    pub fn find_by_name(name: &str) -> Option<&'static GameServerCluster> {
        get_cluster_by_process_name(name)
    }

    pub fn find_by_process_name(name: &str) -> Option<&'static GameServerCluster> {
        get_cluster_by_process_name(name)
    }

    pub fn get_cluster_by_process_name(exe_name: &str) -> Option<&'static GameServerCluster> {
        get_cluster_by_process_name(exe_name)
    }

    pub fn resolve_probe_target(
        game_name: &str,
        detected_endpoints: &[SocketAddr],
    ) -> SocketAddr {
        resolve_probe_target_for_game(game_name, detected_endpoints)
    }

    pub fn resolve_probe_target_for_game(
        game_name: &str,
        detected_endpoints: &[SocketAddr],
    ) -> SocketAddr {
        resolve_probe_target_for_game(game_name, detected_endpoints)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cidr_v4_contains() {
        let (net, prefix) = parse_cidr_v4("104.160.130.0/24").unwrap();
        assert_eq!(net, Ipv4Addr::new(104, 160, 130, 0));
        assert_eq!(prefix, 24);

        assert!(cidr_contains_v4(net, prefix, Ipv4Addr::new(104, 160, 130, 1)));
        assert!(cidr_contains_v4(net, prefix, Ipv4Addr::new(104, 160, 130, 45)));
        assert!(cidr_contains_v4(net, prefix, Ipv4Addr::new(104, 160, 130, 254)));
        assert!(!cidr_contains_v4(net, prefix, Ipv4Addr::new(104, 160, 141, 1)));
    }

    #[test]
    fn test_riot_direct_cluster_matching() {
        let ip: IpAddr = "104.160.130.45".parse().unwrap();
        let res = match_cluster_by_ip(ip);
        assert!(res.is_some());
        let (cluster, region) = res.unwrap();
        assert_eq!(cluster.game_name, "VALORANT");
        assert_eq!(region.region_id, "na_west");
    }

    #[test]
    fn test_valve_sdr_cluster_matching() {
        let ip: IpAddr = "155.133.248.12".parse().unwrap();
        let res = match_cluster_by_ip(ip);
        assert!(res.is_some());
        let (cluster, region) = res.unwrap();
        assert_eq!(cluster.game_name, "Counter-Strike 2");
        assert_eq!(region.region_id, "sdr_us_west");
    }

    #[test]
    fn test_blizzard_cluster_matching() {
        let ip: IpAddr = "24.105.30.1".parse().unwrap();
        let res = match_cluster_by_ip(ip);
        assert!(res.is_some());
        let (cluster, region) = res.unwrap();
        assert_eq!(cluster.game_name, "Battle.net / Overwatch");
        assert_eq!(region.region_id, "bnet_us_west");
    }

    #[test]
    fn test_process_name_lookup() {
        let riot = get_cluster_by_process_name("VALORANT-Win64-Shipping.exe");
        assert!(riot.is_some());
        assert_eq!(riot.unwrap().game_id, "riot_valorant");

        let valve = get_cluster_by_process_name("cs2.exe");
        assert!(valve.is_some());
        assert_eq!(valve.unwrap().game_id, "valve_cs2");

        let blizzard = get_cluster_by_process_name("Overwatch.exe");
        assert!(blizzard.is_some());
        assert_eq!(blizzard.unwrap().game_id, "blizzard_bnet");

        let ea = get_cluster_by_process_name("r5apex.exe");
        assert!(ea.is_some());
        assert_eq!(ea.unwrap().game_id, "ea_apex");

        let epic = get_cluster_by_process_name("fortniteclient-win64-shipping.exe");
        assert!(epic.is_some());
        assert_eq!(epic.unwrap().game_id, "epic_fortnite");

        let unknown = get_cluster_by_process_name("notepad.exe");
        assert!(unknown.is_none());
    }

    #[test]
    fn test_resolve_probe_target_hierarchy() {
        // 1. Live socket endpoint takes precedence
        let live_ep: SocketAddr = "104.160.130.45:51234".parse().unwrap();
        let target1 = resolve_probe_target_for_game("VALORANT", &[live_ep]);
        assert_eq!(target1, live_ep);

        // 2. Regional fallback when no endpoints
        let target2 = resolve_probe_target_for_game("VALORANT", &[]);
        assert_eq!(target2, "104.160.130.1:51234".parse().unwrap());

        // 3. Anycast DNS fallback for unknown game
        let target3 = resolve_probe_target_for_game("NonExistentGame", &[]);
        assert_eq!(target3, "1.1.1.1:53".parse().unwrap());
    }

    #[test]
    fn test_game_server_database_compat_methods() {
        let ip: IpAddr = "104.160.130.45".parse().unwrap();
        let (game, reg, target) = GameServerDatabase::match_ip(ip).unwrap();
        assert_eq!(game, "VALORANT");
        assert!(reg.contains("US West"));
        assert_eq!(target, "104.160.130.1:51234".parse().unwrap());
    }
}
