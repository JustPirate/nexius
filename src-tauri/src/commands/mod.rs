pub mod adapters;
pub mod diagnostics;
pub mod firewall;
pub mod games;
pub mod routes;
pub mod telemetry;

pub use adapters::{
    get_adapter_properties, get_network_adapters, refresh_network_adapters,
    reset_adapter_properties, set_adapter_property,
};
pub use diagnostics::run_diagnostics;
pub use firewall::{emergency_unlock, get_lockdown_status, pulse_heartbeat, set_gaming_lockdown};
pub use games::{
    delete_saved_profile, import_profile_json, list_saved_profiles, load_app_config,
    save_app_config, scan_running_processes,
};
pub use routes::{apply_preferred_route, evaluate_optimal_route, set_auto_routing};
pub use telemetry::get_live_metrics;
