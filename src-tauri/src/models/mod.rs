pub mod adapter;
pub mod config;
pub mod diagnostics;
pub mod firewall;
pub mod game;
pub mod route;
pub mod telemetry;

pub use adapter::{AdapterInfo, AdapterProperty};
pub use config::{
    resolve_config_dir, resolve_config_path, resolve_profiles_dir, AppConfig, SavedProfile,
};
pub use diagnostics::{DiagnosticReport, DiagnosticStage};
pub use firewall::{EmergencyUnlockResult, LockdownRequest, LockdownResult};
pub use game::{GameDetectedEvent, RunningProcess};
pub use route::{
    OptimizationResult, RouteApplyResult, RouteAutoSwitchedEvent, RouteGoal, RouteRanking,
    RouteScore,
};
pub use telemetry::{TelemetryMetric, TelemetryTickEvent};
