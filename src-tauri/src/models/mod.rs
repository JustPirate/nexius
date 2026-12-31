pub mod adapter;
pub mod config;
pub mod diagnostics;
pub mod firewall;
pub mod game;
pub mod privilege;
pub mod route;
pub mod system;
pub mod telemetry;

pub use adapter::{
    AdapterInfo, AdapterProperty, AdapterTuningConfig, AdapterTuningResult,
    DualStackInterfaceMetrics,
};
pub use config::{
    resolve_config_dir, resolve_config_path, resolve_profiles_dir, AppConfig, SavedProfile,
};
pub use diagnostics::{
    DiagnosticReport, DiagnosticStage, DiagnosticStageResult, NetworkDiagnosticReport,
};
pub use firewall::{EmergencyUnlockResult, LockdownRequest, LockdownResult};
pub use game::{DetectedProcess, GameDetectedEvent, InstalledGame, RunningProcess};
pub use privilege::PrivilegeStatus;
pub use route::{
    ApplicationRoute, ApplicationRouteResult, OptimizationResult, RouteApplyResult,
    RouteAutoSwitchedEvent, RouteGoal, RouteRanking, RouteScore,
};
pub use system::SelectedGame;
pub use telemetry::{TelemetryMetric, TelemetryTickEvent};

