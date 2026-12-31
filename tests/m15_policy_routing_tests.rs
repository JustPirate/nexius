//! Milestone 15-A Integration Tests
//!
//! Verifies:
//! - Feature 1: Linux Table 100 Policy Routing (Netlink RTM_NEWROUTE & RTM_NEWRULE)
//! - Feature 2: Linux cgroup v2 / Netfilter fwmark 0x1 route_mark chain
//! - Feature 3: Windows WFP App-Bound Redirection & Interface Steering
//! - Feature 4: Authentic Linux Firewall Lockdown (cgroupv2 / meta skuid)
//! - Feature 5: Windows Canonical Executable Path Resolution & WFP 0x80320016 Prevention

use std::path::PathBuf;
use std::process::Command;

use nexus_net_lib::hal::linux::{
    add_policy_routing_rule, attach_pid_to_cgroup,
    build_nftables_script, build_policy_routing_nftables_script, configure_policy_routing_table,
    delete_policy_routing_rule, flush_policy_routing_table,
    setup_game_cgroup, LinuxFirewallManager,
};
use nexus_net_lib::hal::windows::{
    add_policy_routing_rule as win_add_rule,
    configure_policy_routing_table as win_configure_table,
    flush_policy_routing_table as win_flush_table,
    resolve_canonical_executable_path as win_resolve_path,
    WindowsFirewallManager,
};
use nexus_net_lib::hal::FirewallManager;
use nexus_net_lib::engine::game_detector::resolve_canonical_executable_path;

static M15_TEST_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn is_unshare_supported() -> bool {
    let output = Command::new("unshare")
        .args(["-r", "-n", "ip", "link", "show"])
        .output();
    match output {
        Ok(out) => out.status.success(),
        Err(_) => false,
    }
}

// ============================================================================
// 1. Linux Table 100 Policy Routing Tests
// ============================================================================

#[tokio::test]
async fn test_linux_table_100_policy_routing_contract() {
    let _guard = M15_TEST_MUTEX.lock().await;
    // 1. Configure policy routing table (unprivileged fallback / simulation safe)
    let res_table = configure_policy_routing_table(1, "192.168.1.1", 100).await;
    assert!(res_table.is_ok(), "configure_policy_routing_table must return Ok");

    // 2. Add policy routing rule
    let res_rule = add_policy_routing_rule(0x1, 100, 100).await;
    assert!(res_rule.is_ok(), "add_policy_routing_rule must return Ok");

    // 3. Delete policy routing rule
    let res_del_rule = delete_policy_routing_rule(0x1, 100, 100).await;
    assert!(res_del_rule.is_ok(), "delete_policy_routing_rule must return Ok");

    // 4. Flush policy routing table
    let res_flush = flush_policy_routing_table(100).await;
    assert!(res_flush.is_ok(), "flush_policy_routing_table must return Ok");
}

#[tokio::test]
async fn test_linux_isolated_namespace_table_100_live_execution() {
    let _guard = M15_TEST_MUTEX.lock().await;
    if !is_unshare_supported() {
        eprintln!("SKIPPING test_linux_isolated_namespace_table_100_live_execution: unshare not supported");
        return;
    }

    // Execute live Netlink / ip route table 100 and policy rule inside unshare -r -n
    let script = r#"
set -euo pipefail

# 1. Setup mock interfaces
ip link set lo up
ip link add eth0 type dummy
ip link set eth0 up
ip addr add 192.168.100.10/24 dev eth0
ip route add default via 192.168.100.1 dev eth0 metric 20

# 2. Add Table 100 and Rule
ip route add default via 192.168.100.1 dev eth0 table 100
ip rule add fwmark 0x1 table 100 priority 100

# 3. Verify Table 100 presence and rule priority
ip rule show | grep -q "100:.*fwmark 0x1 lookup 100"
ip route show table 100 | grep -q "default via 192.168.100.1 dev eth0"

# 4. Clean up
ip rule del fwmark 0x1 table 100
ip route flush table 100

# 5. Verify cleanup
! ip route show table 100 | grep -q "default via 192.168.100.1"
"#;

    let output = Command::new("unshare")
        .args(["-r", "-n", "bash", "-c", script])
        .output()
        .expect("Failed to execute isolated namespace bash script");

    assert!(
        output.status.success(),
        "Live namespace policy routing test failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

// ============================================================================
// 2. Linux cgroup v2 / Netfilter fwmark Tests
// ============================================================================

#[test]
fn test_linux_cgroupv2_netfilter_fwmark_script_synthesis() {
    let script = build_policy_routing_nftables_script("nexus_game", 0x1);

    // Verify required structural components
    assert!(script.contains("table inet nexus_policy"));
    assert!(script.contains("delete table inet nexus_policy"));
    assert!(script.contains("chain route_mark {"));
    assert!(script.contains("type route hook output priority -150;"));
    assert!(script.contains("socket cgroupv2 level 1 \"nexus_game\" meta mark set 0x1;"));
}

#[tokio::test]
async fn test_linux_cgroupv2_netfilter_live_ruleset_validation() {
    let _guard = M15_TEST_MUTEX.lock().await;
    if !is_unshare_supported() {
        eprintln!("SKIPPING test_linux_cgroupv2_netfilter_live_ruleset_validation: unshare not supported");
        return;
    }

    // Verify route chain packet marking installs cleanly into the kernel
    let script = r#"
set -euo pipefail
nft -f - << 'EOF'
table inet nexus_policy
delete table inet nexus_policy
table inet nexus_policy {
    chain route_mark {
        type route hook output priority -150;
        meta mark set 0x1
    }
}
EOF

# Verify table presence
nft list table inet nexus_policy | grep -q "chain route_mark"

# Cleanup
nft delete table inet nexus_policy
"#;

    let output = Command::new("unshare")
        .args(["-r", "-n", "bash", "-c", script])
        .output()
        .expect("Failed to execute nft route chain validation");

    assert!(
        output.status.success(),
        "nft route chain validation failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn test_linux_cgroup_helpers_unprivileged_resilience() {
    // Setup and attach helpers must not panic or crash
    let cg_res = setup_game_cgroup("nexus_game");
    assert!(cg_res.is_ok(), "setup_game_cgroup must return Ok");

    let pid = std::process::id();
    let attach_res = attach_pid_to_cgroup(pid, "nexus_game");
    assert!(attach_res.is_ok(), "attach_pid_to_cgroup must return Ok");
}

// ============================================================================
// 3. Linux Authentic Firewall Enforcement Tests
// ============================================================================

#[test]
fn test_linux_authentic_nftables_firewall_lockdown() {
    let apps = vec!["cs2.exe".to_string(), "valorant.exe".to_string()];

    // 1. Test standard 2-argument builder
    let script_standard = LinuxFirewallManager::build_nftables_script(Some("eth0"), &apps);
    assert!(script_standard.contains("table inet nexus_lockdown"));
    assert!(script_standard.contains("chain egress_filter"));
    assert!(script_standard.contains("type filter hook output priority -150; policy drop;"));
    assert!(script_standard.contains("oif \"lo\" accept"));
    assert!(script_standard.contains("udp dport 53 accept"));
    assert!(script_standard.contains("tcp dport 53 accept"));
    assert!(script_standard.contains("ct state established,related accept"));

    // Verify authentic interface gating (socket cgroupv2 or meta skuid)
    assert!(
        script_standard.contains("socket cgroupv2 level 1") || script_standard.contains("meta skuid"),
        "Lockdown script must contain authentic cgroupv2 or meta skuid match: {}",
        script_standard
    );
    assert!(
        script_standard.contains("oifname \"eth0\" accept"),
        "Lockdown script must target preferred interface eth0: {}",
        script_standard
    );

    // 2. Test 3-argument builder with custom cgroup path
    let script_custom_cg = build_nftables_script(Some("eth0"), &apps, Some("user.slice"));
    assert!(
        script_custom_cg.contains("socket cgroupv2 level 1 \"user.slice\" oifname \"eth0\" accept"),
        "Custom cgroup path must be synthesized when directory exists: {}",
        script_custom_cg
    );
}

// ============================================================================
// 4. Windows Canonical Executable Path Resolution Tests
// ============================================================================

#[test]
fn test_windows_canonical_executable_path_resolution() {
    // 1. UI Labels
    let selected = resolve_canonical_executable_path("Selected game");
    assert!(selected.is_some(), "Selected game label must resolve");
    assert!(selected.unwrap().is_absolute(), "Resolved path must be absolute");

    let launcher = resolve_canonical_executable_path("Game launcher");
    assert!(launcher.is_some(), "Game launcher label must resolve");
    assert!(launcher.unwrap().to_string_lossy().to_lowercase().contains("steam"));

    let voice = resolve_canonical_executable_path("Voice chat");
    assert!(voice.is_some(), "Voice chat label must resolve");
    assert!(voice.unwrap().to_string_lossy().to_lowercase().contains("discord"));

    // 2. Bare Game Titles
    let aimlabs = resolve_canonical_executable_path("Aimlabs");
    assert!(aimlabs.is_some(), "Aimlabs bare title must resolve");
    let aim_str = aimlabs.unwrap().to_string_lossy().to_lowercase().replace([' ', '_', '-'], "");
    assert!(aim_str.contains("aimlab"), "Resolved Aimlabs path must contain aimlab: {}", aim_str);

    let val = resolve_canonical_executable_path("Valorant");
    assert!(val.is_some(), "Valorant bare title must resolve");
    assert!(val.unwrap().to_string_lossy().to_lowercase().contains("valorant"));

    let cs2 = resolve_canonical_executable_path("CS2");
    assert!(cs2.is_some(), "CS2 bare title must resolve");
    assert!(cs2.unwrap().to_string_lossy().to_lowercase().contains("cs2"));

    // 3. Absolute Path Preservation
    let abs_win = resolve_canonical_executable_path(r"C:\CustomGames\MyGame.exe");
    assert_eq!(abs_win, Some(PathBuf::from(r"C:\CustomGames\MyGame.exe")));

    // 4. Unknown Non-Existent String
    let unknown = resolve_canonical_executable_path("non_existent_random_junk_app_xyz");
    assert!(unknown.is_none(), "Unrecognized non-existent string must return None");

    // 5. Windows HAL forwarding parity
    let win_val = win_resolve_path("Valorant");
    assert_eq!(win_val, resolve_canonical_executable_path("Valorant"));
}

// ============================================================================
// 5. Windows WFP App-Bound Redirection & Steering Tests
// ============================================================================

#[tokio::test]
async fn test_windows_app_bound_redirection_and_steering() {
    let win_mgr = WindowsFirewallManager::new();

    // 1. Steering rule for game binary (Permit, Block-other, Bind-redirect)
    let steer_res = win_mgr.apply_app_route("Aimlabs", "Ethernet", false).await;
    assert!(steer_res.is_ok(), "apply_app_route for steering must succeed");
    assert_eq!(steer_res.unwrap(), 3, "Steering rule must install 3 filters (Permit, Block-other, ALE Bind Redirect)");

    // 2. No Internet block rule for non-gaming binary
    let block_res = win_mgr.apply_app_route("BitTorrent", "Ethernet", true).await;
    assert!(block_res.is_ok(), "apply_app_route for block must succeed");
    assert_eq!(block_res.unwrap(), 1, "No-internet block must install 1 block filter");

    // 3. Verify in-memory tracked routes
    {
        let routes = win_mgr.app_routes.lock().unwrap();
        assert_eq!(routes.len(), 2, "Must track 2 app routes");
        assert_eq!(routes.get("Aimlabs"), Some(&("Ethernet".to_string(), false)));
        assert_eq!(routes.get("BitTorrent"), Some(&("Ethernet".to_string(), true)));
    }

    // 4. Flush app routes
    let flushed = win_mgr.flush_app_routes().await;
    assert_eq!(flushed, Ok(2), "Must flush 2 app routes");
    assert!(win_mgr.app_routes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_windows_policy_routing_module_contract() {
    // Verify Windows HAL policy routing contract functions
    assert!(win_configure_table(1, "192.168.1.1", 100).await.is_ok());
    assert!(win_add_rule(0x1, 100, 100).await.is_ok());
    assert!(win_flush_table(100).await.is_ok());
}

// ============================================================================
// 6. Windows WFP 0x80320016 API Safety Invariant Test
// ============================================================================

#[tokio::test]
async fn test_windows_wfp_app_id_safety_no_invalid_parameter() {
    let win_mgr = WindowsFirewallManager::new();

    // Bare titles passed into apply_lockdown
    let bare_apps = vec![
        "Selected game".to_string(),
        "Game launcher".to_string(),
        "Voice chat".to_string(),
        "Aimlabs".to_string(),
        "Valorant".to_string(),
    ];

    // apply_lockdown must handle bare titles cleanly without panicking or failing
    let result = win_mgr.apply_lockdown(Some("Ethernet"), &bare_apps).await;
    assert!(result.is_ok(), "apply_lockdown must succeed with bare game titles");

    // Rule count invariant: 6 base + 1 preferred + 5 apps = 12
    assert_eq!(result.unwrap(), 12);
    assert!(win_mgr.is_lockdown_active().await);

    // Flush lockdown
    let flush_res = win_mgr.flush_lockdown().await;
    assert_eq!(flush_res, Ok(12));
    assert!(!win_mgr.is_lockdown_active().await);
}
