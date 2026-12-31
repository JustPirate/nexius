pub mod diagnostics;
pub mod game_clusters;
pub mod game_detector;
pub mod prober;
pub mod process_watcher;
pub mod route_optimizer;
pub mod socket_inspector;
pub mod stats;
pub mod telemetry;
pub mod watchdog;

pub use diagnostics::{run_diagnostics, DiagnosticsEngine};
pub use game_clusters::{
    get_cluster_by_process_name, get_clusters, match_cluster_by_ip, resolve_probe_target_for_game,
    GameServerCluster, GameServerDatabase, RegionalCluster,
};
pub use game_detector::GameDetectorEngine;
pub use prober::{
    synthesize_dns_query_48_bytes, InterfacePinConfig, ProbeError, ProbeTargetType, UdpProber,
    A2S_PING_PAYLOAD, DEFAULT_DNS_TARGET, SECONDARY_DNS_TARGET,
};
pub use process_watcher::ProcessWatcherEngine;
pub use route_optimizer::{
    generate_candidate_rationale, generate_explanation, score_composite, score_latency,
    score_stability, score_throughput, AutoRoutingDaemon, RouteOptimizerEngine,
};
pub use socket_inspector::{get_process_active_endpoints, SocketInspector, SocketTableEntry};
pub use stats::{calculate_bandwidth_rates, BandwidthSample, RollingBuffer};
pub use telemetry::TelemetryEngine;
pub use watchdog::{WatchdogEngine, WatchdogStateMachine};
