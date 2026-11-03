pub mod prober;
pub mod route_optimizer;
pub mod stats;
pub mod telemetry;
pub mod watchdog;

pub use prober::{synthesize_dns_query_48_bytes, InterfacePinConfig, ProbeError, UdpProber};
pub use route_optimizer::{
    generate_candidate_rationale, generate_explanation, score_composite, score_latency,
    score_stability, score_throughput, AutoRoutingDaemon, RouteOptimizerEngine,
};
pub use stats::{calculate_bandwidth_rates, BandwidthSample, RollingBuffer};
pub use telemetry::TelemetryEngine;
pub use watchdog::{WatchdogEngine, WatchdogStateMachine};
