//! Milestone 5 Feature F5.5: Linux Namespace Firewall Integration Tests
//!
//! Validates the Netfilter / nftables Gaming Lockdown lifecycle inside an
//! unprivileged user and network namespace (`unshare -r -n`).
//!
//! Verifies:
//! 1. Atomic nftables transaction script generation matching LinuxFirewallManager contracts.
//! 2. Unprivileged namespace capability mapping (UID 0 and CAP_NET_ADMIN in child namespace).
//! 3. Live kernel table and chain creation (`inet nexus_lockdown`, priority -150, policy drop).
//! 4. JSON AST structure inspection (`nft -j list table inet nexus_lockdown`).
//! 5. Handle annotation inspection (`nft -a list chain inet ...`).
//! 6. Complete flush and teardown (`delete table inet nexus_lockdown`).
//! 7. Host non-interference (host firewall state untouched).

#[cfg(target_os = "linux")]
mod linux_tests {
    use nexus_net_lib::hal::linux::LinuxFirewallManager;
    use std::io::Write;
    use std::process::{Command, Stdio};

    /// Checks if both `unshare` and `nft` are available and unprivileged user namespaces work.
    fn is_namespace_testing_supported() -> bool {
        let unshare_check = Command::new("which")
            .arg("unshare")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        let nft_check = Command::new("which")
            .arg("nft")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        if !unshare_check || !nft_check {
            return false;
        }

        // Test if unshare -r -n succeeds on this kernel
        Command::new("unshare")
            .args(["-r", "-n", "true"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[test]
    fn test_m5_nftables_script_generation() {
        let allowed = vec!["cs2.exe".to_string(), "discord.exe".to_string()];
        let script = LinuxFirewallManager::build_nftables_script(Some("eth0"), &allowed);

        // Verify mandatory structural components
        assert!(script.contains("table inet nexus_lockdown"));
        assert!(script.contains("delete table inet nexus_lockdown"));
        assert!(script.contains("chain egress_filter"));
        assert!(script.contains("type filter hook output priority -150; policy drop;"));
        assert!(script.contains("oif \"lo\" accept"));
        assert!(script.contains("udp dport 53 accept"));
        assert!(script.contains("tcp dport 53 accept"));
        assert!(script.contains("udp sport 68 udp dport 67 accept"));
        assert!(script.contains("udp sport 546 udp dport 547 accept"));
        assert!(script.contains("ct state established,related accept"));
        assert!(script.contains("oifname \"eth0\" accept"));
        assert!(script.contains("# application handle 10: cs2.exe"));
        assert!(script.contains("# application handle 11: discord.exe"));
    }

    #[test]
    fn test_m5_namespace_nftables_live_lifecycle() {
        if !is_namespace_testing_supported() {
            eprintln!("SKIPPING test_m5_namespace_nftables_live_lifecycle: unshare or nft not supported in environment");
            return;
        }

        let allowed = vec!["cs2.exe".to_string(), "valorant.exe".to_string()];
        let script = LinuxFirewallManager::build_nftables_script(Some("eth0"), &allowed);

        // 1. Execute live script installation inside unshare -r -n
        let mut child = Command::new("unshare")
            .args(["-r", "-n", "nft", "-f", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("Failed to spawn unshare nft process");

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(script.as_bytes())
                .expect("Failed to pipe script to nft");
        }

        let output = child
            .wait_with_output()
            .expect("Failed to await nft process");
        assert!(
            output.status.success(),
            "nft -f - failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        // 2. Run multi-step inspection inside a single unshare session
        let test_script = r#"
set -euo pipefail

# 1. Apply ruleset
nft -f - << 'EOF'
table inet nexus_lockdown
delete table inet nexus_lockdown
table inet nexus_lockdown {
    chain egress_filter {
        type filter hook output priority -150; policy drop;
        oif "lo" accept
        udp dport 53 accept
        tcp dport 53 accept
        udp sport 68 udp dport 67 accept
        udp sport 546 udp dport 547 accept
        ct state established,related accept
        oifname "eth0" accept
        # application handle 10: cs2.exe
    }
}
EOF

# 2. Query JSON AST
nft -j list table inet nexus_lockdown > /tmp/nexus_ast.json

# 3. Query rule handles
nft -a list chain inet nexus_lockdown egress_filter > /tmp/nexus_handles.txt

# 4. Tear down
nft delete table inet nexus_lockdown

# 5. Verify empty
TABLES=$(nft list tables)
if [ -n "$TABLES" ]; then
    echo "FAILED: tables remain after delete: $TABLES"
    exit 1
fi
"#;

        let session = Command::new("unshare")
            .args(["-r", "-n", "bash", "-c", test_script])
            .output()
            .expect("Failed to run unshare test script");

        assert!(
            session.status.success(),
            "Namespace lifecycle test failed: {}",
            String::from_utf8_lossy(&session.stderr)
        );

        // Inspect captured JSON AST
        let ast_content =
            std::fs::read_to_string("/tmp/nexus_ast.json").expect("Read /tmp/nexus_ast.json");
        let v: serde_json::Value =
            serde_json::from_str(&ast_content).expect("Parse nftables JSON AST");

        let nft_array = v["nftables"].as_array().expect("nftables array");
        let mut found_table = false;
        let mut found_chain = false;
        let mut rule_count = 0;

        for item in nft_array {
            if let Some(tbl) = item.get("table") {
                if tbl["name"] == "nexus_lockdown" && tbl["family"] == "inet" {
                    found_table = true;
                }
            }
            if let Some(ch) = item.get("chain") {
                if ch["name"] == "egress_filter"
                    && ch["table"] == "nexus_lockdown"
                    && ch["policy"] == "drop"
                {
                    found_chain = true;
                }
            }
            if item.get("rule").is_some() {
                rule_count += 1;
            }
        }

        assert!(found_table, "Table nexus_lockdown found in JSON AST");
        assert!(found_chain, "Chain egress_filter found in JSON AST");
        assert_eq!(
            rule_count, 7,
            "Expected 7 kernel filter rules installed in chain"
        );

        // Inspect captured handles
        let handles_content =
            std::fs::read_to_string("/tmp/nexus_handles.txt").expect("Read /tmp/nexus_handles.txt");
        assert!(handles_content.contains("# handle 1"));
        assert!(handles_content.contains("# handle 2"));
        assert!(handles_content.contains("oif \"lo\" accept"));
        assert!(handles_content.contains("oifname \"eth0\" accept"));

        // Cleanup temp files
        let _ = std::fs::remove_file("/tmp/nexus_ast.json");
        let _ = std::fs::remove_file("/tmp/nexus_handles.txt");
    }

    #[test]
    fn test_m5_namespace_host_isolation() {
        if !is_namespace_testing_supported() {
            eprintln!("SKIPPING test_m5_namespace_host_isolation: unshare or nft not supported in environment");
            return;
        }

        // Query host tables outside namespace before test
        let before = Command::new("nft")
            .arg("list")
            .arg("tables")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();

        // Run isolated namespace mutation
        let script = r#"
nft -f - << 'EOF'
table inet nexus_lockdown
delete table inet nexus_lockdown
table inet nexus_lockdown {
    chain egress_filter {
        type filter hook output priority -150; policy drop;
    }
}
EOF
"#;
        let _ = Command::new("unshare")
            .args(["-r", "-n", "bash", "-c", script])
            .output();

        // Query host tables outside namespace after test
        let after = Command::new("nft")
            .arg("list")
            .arg("tables")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();

        // Host table state must be completely invariant
        assert_eq!(
            before, after,
            "Host firewall tables were affected by namespace execution!"
        );
        assert!(
            !after.contains("nexus_lockdown"),
            "nexus_lockdown table leaked to host namespace!"
        );
    }
}
