pub mod adapter;
pub mod diagnostics;
pub mod firewall;
pub mod game;
pub mod privilege;
pub mod route;
pub mod system;
pub mod telemetry;

pub use adapter::{AdapterInfo, AdapterTuningConfig, AdapterTuningResult, DualStackInterfaceMetrics};
pub use diagnostics::{DiagnosticReport, DiagnosticStageResult};
pub use firewall::{EmergencyUnlockResult, LockdownRequest, LockdownResult};
pub use game::{DetectedProcess, GameDetectedEvent, InstalledGame};
pub use privilege::PrivilegeStatus;
pub use route::{
    ApplicationRoute, ApplicationRouteResult, OptimizationResult, RouteApplyResult,
    RouteAutoSwitchedEvent, RouteGoal, RouteRanking, RouteScore,
};
pub use system::SelectedGame;
pub use telemetry::{TelemetryMetric, TelemetryTickEvent};

