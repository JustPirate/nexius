use nexus_net_lib::commands::routes::{apply_preferred_route, evaluate_optimal_route};
use nexus_net_lib::hal::get_network_manager;

#[tokio::test]
async fn test_live_route_optimizer_on_host() {
    let net_mgr = get_network_manager();
    let adapters = net_mgr.enumerate_adapters().await.expect("Failed to enumerate adapters");
    println!("=== Live Discovered Adapters ===");
    for a in &adapters {
        println!(
            "Adapter: name='{}', ifname='{}', type='{:?}', is_up={}, metric={}, speed={} Mbps, ip={:?}, gateway={:?}",
            a.name, a.id, a.adapter_type, a.is_up, a.current_metric, a.link_speed_mbps, a.ip_address, a.gateway
        );
    }

    println!("\n=== Route Evaluation Across All Goals ===");
    let goals = vec!["latency", "balanced", "throughput", "stability"];
    for goal in goals {
        let res = evaluate_optimal_route(Some(goal.to_string()), None, None)
            .await
            .expect("evaluate_optimal_route failed");
        println!(
            "Goal: {:<12} | Recommended: {:<10} | Confidence: {}% | Switch: {} | Rationale: {}",
            goal, res.recommended_adapter, res.confidence_score, res.should_switch, res.explanation
        );
        for r in &res.rankings {
            println!(
                "   -> Candidate: {:<10} Score: {:>3}/100 (Lat: {:>3}, Stab: {:>3}, TP: {:>3})",
                r.name, r.score, r.latency_score, r.stability_score, r.throughput_score
            );
        }
    }

    if let Some(first) = adapters.first() {
        println!("\n=== Applying Preferred Route for '{}' ===", first.name);
        let apply_res = apply_preferred_route(first.name.clone(), Some(true)).await;
        println!("Apply result: {:?}", apply_res);
        #[cfg(target_os = "linux")]
        if !nexus_net_lib::hal::LinuxNetworkManager::has_net_admin_capability() {
            assert!(apply_res.is_err(), "Unprivileged apply_preferred_route must fail closed");
            return;
        }
        assert!(apply_res.is_ok(), "Applying preferred route failed");
    }
}
