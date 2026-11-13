pub mod adapters;
pub mod diagnostics;
pub mod firewall;
pub mod games;
pub mod privilege;
pub mod routes;
pub mod system;
pub mod telemetry;

pub use adapters::{get_network_adapters, set_adapter_hardware_config};
pub use diagnostics::run_network_diagnostics;
pub use firewall::{emergency_unlock, pulse_heartbeat, set_gaming_lockdown};
pub use games::{get_installed_games, get_running_games};
pub use privilege::{get_privilege_status, request_privilege_elevation};
pub use routes::{
    apply_preferred_route, evaluate_optimal_route, get_application_routes, set_application_route,
};
pub use system::{get_autostart_enabled, pick_game_executable, send_desktop_notification, set_autostart_enabled};
pub use telemetry::get_live_metrics;

