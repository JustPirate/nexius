//! 4-Stage Real Network Diagnostics Engine
//!
//! Executes live OS & socket diagnostics for a target physical network adapter:
//! 1. Adapter & physical link status (carrier, IPv4 address, link speed)
//! 2. Default route & gateway presence
//! 3. Real pinned UDP DNS probe burst (5 probes measuring RTT, jitter, loss, RTT spread)
//! 4. OS privilege & firewall readiness (CAP_NET_ADMIN + nft on Linux, Admin/WFP on Windows)

use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::prober::{create_pinned_udp_socket, InterfacePinConfig, UdpProber};
use super::route_optimizer::RouteOptimizerEngine;
use crate::hal::get_network_manager;
use crate::models::{AdapterInfo, DiagnosticReport, DiagnosticStage};

const DIAGNOSTIC_PROBE_COUNT: usize = 5;

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

fn round1(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

fn select_target_adapter<'a>(
    adapters: &'a [AdapterInfo],
    requested: Option<&str>,
    active_from_optimizer: Option<&str>,
) -> Result<&'a AdapterInfo, String> {
    if let Some(req) = requested.map(str::trim).filter(|s| !s.is_empty()) {
        return adapters
            .iter()
            .find(|a| a.name == req || a.id == req)
            .ok_or_else(|| format!("Unknown network adapter '{}'", req));
    }

    if let Some(active) = active_from_optimizer
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(found) = adapters.iter().find(|a| a.name == active || a.id == active) {
            return Ok(found);
        }
    }

    if let Some(def) = adapters.iter().find(|a| a.is_default.unwrap_or(false)) {
        return Ok(def);
    }

    if let Some(up) = adapters.iter().find(|a| a.is_up) {
        return Ok(up);
    }

    adapters
        .first()
        .ok_or_else(|| "No physical network adapters detected".to_string())
}

fn check_privilege_and_firewall_stage() -> DiagnosticStage {
    #[cfg(target_os = "linux")]
    {
        let has_cap = crate::hal::linux::LinuxNetworkManager::has_net_admin_capability();
        let has_nft = std::process::Command::new("nft")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        let (status, detail) = match (has_cap, has_nft) {
            (true, true) => (
                "passed".to_string(),
                "CAP_NET_ADMIN privilege active and nftables (nft) binary is available."
                    .to_string(),
            ),
            (false, true) => (
                "warn".to_string(),
                "CAP_NET_ADMIN/root privilege is absent: route metric changes and nftables lockdown require elevated privileges; UDP probing works unprivileged.".to_string(),
            ),
            (true, false) => (
                "warn".to_string(),
                "CAP_NET_ADMIN is active, but the 'nft' binary was not found in PATH."
                    .to_string(),
            ),
            (false, false) => (
                "warn".to_string(),
                "Neither CAP_NET_ADMIN nor 'nft' is available; Gaming Lockdown and route metric updates require root/CAP_NET_ADMIN and nftables.".to_string(),
            ),
        };

        DiagnosticStage {
            name: "Privilege & firewall readiness".to_string(),
            description: "CAP_NET_ADMIN capability and nftables availability".to_string(),
            status,
            detail,
        }
    }

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::NetworkManagement::WindowsFilteringPlatform::{
            FwpmEngineClose0, FwpmEngineOpen0,
        };
        use windows::Win32::System::Rpc::RPC_C_AUTHN_DEFAULT;

        let mut handle = HANDLE::default();
        let err =
            unsafe { FwpmEngineOpen0(None, RPC_C_AUTHN_DEFAULT as u32, None, None, &mut handle) };
        let (status, detail) = if err == 0 {
            unsafe {
                let _ = FwpmEngineClose0(handle);
            }
            (
                "passed".to_string(),
                "Administrator / Windows Filtering Platform (WFP) session access verified."
                    .to_string(),
            )
        } else {
            (
                "warn".to_string(),
                format!(
                    "WFP engine access returned 0x{:08X}: Administrator privileges are required for WFP lockdown and IP Helper metric updates.",
                    err
                ),
            )
        };

        DiagnosticStage {
            name: "Privilege & firewall readiness".to_string(),
            description: "Administrator privilege and Windows Filtering Platform readiness"
                .to_string(),
            status,
            detail,
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        DiagnosticStage {
            name: "Privilege & firewall readiness".to_string(),
            description: "Platform privilege and firewall check".to_string(),
            status: "warn".to_string(),
            detail: "Unsupported operating system for firewall lockdown.".to_string(),
        }
    }
}

fn resolve_ifindex(adapter: &AdapterInfo) -> u32 {
    #[cfg(target_os = "linux")]
    {
        let idx_path = format!("/sys/class/net/{}/ifindex", adapter.id);
        std::fs::read_to_string(idx_path)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0)
    }

    #[cfg(target_os = "windows")]
    {
        super::telemetry::query_windows_if_stats(adapter).0
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = adapter;
        0
    }
}

/// Runs the 4-stage diagnostics pipeline against the requested or active adapter.
pub async fn run_diagnostics(adapter_name: Option<String>) -> Result<DiagnosticReport, String> {
    run_diagnostics_with_target(adapter_name, None).await
}

/// Internal diagnostic runner supporting an explicit UDP probe endpoint (used by tests).
pub async fn run_diagnostics_with_target(
    adapter_name: Option<String>,
    probe_target: Option<SocketAddr>,
) -> Result<DiagnosticReport, String> {
    let net_mgr = get_network_manager();
    let adapters = net_mgr.enumerate_adapters().await?;
    if adapters.is_empty() {
        return Err("No physical network adapters detected".to_string());
    }

    let active_opt = if let Some(opt) = RouteOptimizerEngine::global() {
        Some(opt.get_active_adapter().await)
    } else {
        None
    };

    let adapter = select_target_adapter(&adapters, adapter_name.as_deref(), active_opt.as_deref())?;

    // Stage 1: Adapter & physical link status
    let stage1 = if !adapter.is_up {
        DiagnosticStage {
            name: "Adapter & physical link".to_string(),
            description: "Physical carrier, IPv4 address, and link speed".to_string(),
            status: "failed".to_string(),
            detail: format!(
                "Adapter '{}' ({}) is down or has no physical carrier.",
                adapter.name, adapter.id
            ),
        }
    } else if adapter.ip_addresses.is_empty() {
        DiagnosticStage {
            name: "Adapter & physical link".to_string(),
            description: "Physical carrier, IPv4 address, and link speed".to_string(),
            status: "warn".to_string(),
            detail: format!(
                "Adapter '{}' ({}) is up ({} Mbps), but has no assigned IPv4 address.",
                adapter.name, adapter.id, adapter.link_speed_mbps
            ),
        }
    } else {
        DiagnosticStage {
            name: "Adapter & physical link".to_string(),
            description: "Physical carrier, IPv4 address, and link speed".to_string(),
            status: "passed".to_string(),
            detail: format!(
                "Adapter '{}' ({}) is up at {} Mbps (IPv4: {}).",
                adapter.name,
                adapter.id,
                adapter.link_speed_mbps,
                adapter.ip_addresses.join(", ")
            ),
        }
    };

    // Stage 2: Default route & gateway presence
    let stage2 = match &adapter.gateway {
        Some(gw) => {
            let def_label = if adapter.is_default.unwrap_or(false) {
                " (active default route)"
            } else {
                ""
            };
            DiagnosticStage {
                name: "Default route & gateway".to_string(),
                description: "IPv4 default gateway and routing metric".to_string(),
                status: "passed".to_string(),
                detail: format!(
                    "Gateway {} present with route metric {}{}.",
                    gw, adapter.current_metric, def_label
                ),
            }
        }
        None => DiagnosticStage {
            name: "Default route & gateway".to_string(),
            description: "IPv4 default gateway and routing metric".to_string(),
            status: "failed".to_string(),
            detail: format!(
                "No IPv4 default gateway configured on '{}' ({}).",
                adapter.name, adapter.id
            ),
        },
    };

    // Stage 3: Pinned UDP DNS probe burst (5 probes)
    let mut measured_latency_ms = 0.0;
    let mut measured_jitter_ms = 0.0;
    let mut measured_loss_pct = 100.0;
    let mut bufferbloat_delta_ms: Option<f64> = None;

    let stage3 = if !adapter.is_up || (adapter.gateway.is_none() && probe_target.is_none()) {
        DiagnosticStage {
            name: "UDP DNS probe burst".to_string(),
            description: "Pinned 5-probe UDP DNS RTT, jitter, loss, and spread".to_string(),
            status: "failed".to_string(),
            detail: "Skipped probe burst: adapter is down or lacks a default gateway.".to_string(),
        }
    } else {
        let ifindex = if probe_target.is_some() {
            0
        } else {
            resolve_ifindex(adapter)
        };
        let local_ip = if probe_target.is_some() {
            None
        } else {
            adapter
                .ip_addresses
                .first()
                .and_then(|ip| ip.parse::<IpAddr>().ok())
        };
        let pin_config = InterfacePinConfig {
            ifindex,
            adapter_name: adapter.id.clone(),
            local_ip,
        };

        match create_pinned_udp_socket(&pin_config) {
            Ok(socket) => {
                let prober = UdpProber::new(socket, probe_target);
                let mut rtts = Vec::with_capacity(DIAGNOSTIC_PROBE_COUNT);
                for idx in 0..DIAGNOSTIC_PROBE_COUNT {
                    if let Ok(rtt) = prober.execute_probe().await {
                        rtts.push(rtt.as_secs_f64() * 1000.0);
                    }
                    if idx + 1 < DIAGNOSTIC_PROBE_COUNT {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                }

                let successes = rtts.len();
                let failures = DIAGNOSTIC_PROBE_COUNT - successes;
                measured_loss_pct =
                    round1((failures as f64 / DIAGNOSTIC_PROBE_COUNT as f64) * 100.0);

                if successes == 0 {
                    measured_latency_ms = 999.0;
                    measured_jitter_ms = 0.0;
                    DiagnosticStage {
                        name: "UDP DNS probe burst".to_string(),
                        description: "Pinned 5-probe UDP DNS RTT, jitter, loss, and spread"
                            .to_string(),
                        status: "failed".to_string(),
                        detail: format!(
                            "0/{} UDP DNS probes succeeded (100.0% packet loss).",
                            DIAGNOSTIC_PROBE_COUNT
                        ),
                    }
                } else {
                    let sum: f64 = rtts.iter().sum();
                    let mean = sum / successes as f64;
                    measured_latency_ms = round2(mean);

                    if successes >= 2 {
                        let variance: f64 =
                            rtts.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / successes as f64;
                        measured_jitter_ms = round2(variance.sqrt());

                        let min_rtt = rtts.iter().copied().fold(f64::INFINITY, f64::min);
                        let max_rtt = rtts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                        bufferbloat_delta_ms = Some(round2((max_rtt - min_rtt).max(0.0)));
                    }

                    let status = if measured_loss_pct > 0.0
                        || measured_jitter_ms > 15.0
                        || measured_latency_ms > 100.0
                    {
                        "warn"
                    } else {
                        "passed"
                    };

                    let spread_text = match bufferbloat_delta_ms {
                        Some(delta) => format!(", spread {:.2} ms", delta),
                        None => String::new(),
                    };

                    DiagnosticStage {
                        name: "UDP DNS probe burst".to_string(),
                        description: "Pinned 5-probe UDP DNS RTT, jitter, loss, and spread"
                            .to_string(),
                        status: status.to_string(),
                        detail: format!(
                            "{}/{} probes succeeded: mean {:.2} ms, jitter {:.2} ms{}, {:.1}% loss.",
                            successes,
                            DIAGNOSTIC_PROBE_COUNT,
                            measured_latency_ms,
                            measured_jitter_ms,
                            spread_text,
                            measured_loss_pct
                        ),
                    }
                }
            }
            Err(e) => DiagnosticStage {
                name: "UDP DNS probe burst".to_string(),
                description: "Pinned 5-probe UDP DNS RTT, jitter, loss, and spread".to_string(),
                status: "failed".to_string(),
                detail: format!("Failed to create pinned UDP socket: {}", e),
            },
        }
    };

    // Stage 4: OS privilege & firewall readiness
    let stage4 = check_privilege_and_firewall_stage();

    // Summarize overall status and bottleneck
    let (interface_status, bottleneck_summary) = if stage1.status == "failed" {
        ("Down".to_string(), stage1.detail.clone())
    } else if stage2.status == "failed" {
        ("No Gateway".to_string(), stage2.detail.clone())
    } else if stage3.status == "failed" {
        ("Unreachable".to_string(), stage3.detail.clone())
    } else if stage1.status == "warn" || stage3.status == "warn" {
        let detail = if stage3.status == "warn" {
            stage3.detail.clone()
        } else {
            stage1.detail.clone()
        };
        ("Degraded".to_string(), detail)
    } else if stage4.status == "warn" {
        (
            "Ready (Unprivileged)".to_string(),
            format!(
                "Network path on {} is healthy ({:.2} ms RTT, {:.1}% loss). {}",
                adapter.name, measured_latency_ms, measured_loss_pct, stage4.detail
            ),
        )
    } else {
        (
            "Optimal".to_string(),
            format!(
                "All 4 diagnostic stages passed on {} ({:.2} ms RTT, {:.2} ms jitter, {:.1}% loss).",
                adapter.name, measured_latency_ms, measured_jitter_ms, measured_loss_pct
            ),
        )
    };

    let timestamp_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    Ok(DiagnosticReport {
        adapter: adapter.name.clone(),
        measured_latency_ms,
        measured_jitter_ms,
        measured_loss_pct,
        measured_throughput_mbps: adapter.link_speed_mbps,
        bufferbloat_delta_ms,
        interface_status,
        bottleneck_summary,
        stages: vec![stage1, stage2, stage3, stage4],
        timestamp_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UdpSocket;

    #[tokio::test]
    async fn test_diagnostics_4_stage_with_loopback_target() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = server.local_addr().unwrap();

        let responder = tokio::spawn(async move {
            let mut buf = [0u8; 512];
            for _ in 0..DIAGNOSTIC_PROBE_COUNT {
                if let Ok((len, peer)) = server.recv_from(&mut buf).await {
                    let mut resp = buf;
                    resp[2] |= 0x80;
                    let _ = server.send_to(&resp[..len], peer).await;
                }
            }
        });

        let adapters = get_network_manager().enumerate_adapters().await.unwrap();
        if adapters.is_empty() {
            let err = run_diagnostics_with_target(None, Some(addr))
                .await
                .unwrap_err();
            assert!(err.contains("No physical network adapters detected"));
            return;
        }

        let target_adapter = adapters
            .iter()
            .find(|a| a.is_up)
            .unwrap_or(&adapters[0])
            .clone();

        let report = run_diagnostics_with_target(Some(target_adapter.name.clone()), Some(addr))
            .await
            .expect("Diagnostics should return report when adapter exists");

        assert_eq!(report.stages.len(), 4);
        assert_eq!(report.adapter, target_adapter.name);
        if target_adapter.is_up {
            assert_eq!(report.measured_loss_pct, 0.0);
            assert!(report.bufferbloat_delta_ms.is_some());
        }
        responder.abort();
        let _ = responder.await;
    }
}
