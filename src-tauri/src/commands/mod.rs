pub mod adapters;
pub mod diagnostics;
pub mod firewall;
pub mod games;
pub mod privilege;
pub mod routes;
pub mod system;
pub mod telemetry;

pub use adapters::{
    get_adapter_properties, get_network_adapters, refresh_network_adapters,
    reset_adapter_properties, set_adapter_hardware_config, set_adapter_property,
};
pub use diagnostics::{run_diagnostics, run_network_diagnostics};
pub use firewall::{emergency_unlock, get_lockdown_status, pulse_heartbeat, set_gaming_lockdown};
pub use games::{
    delete_saved_profile, get_installed_games, get_running_games, import_profile_json,
    list_saved_profiles, load_app_config, save_app_config, scan_running_processes,
};
pub use privilege::{get_privilege_status, request_privilege_elevation};
pub use routes::{
    apply_preferred_route, evaluate_optimal_route, get_application_routes, set_application_route,
    set_auto_routing,
};
pub use system::{
    get_autostart_enabled, pick_game_executable, send_desktop_notification, set_autostart_enabled,
};
pub use telemetry::get_live_metrics;
