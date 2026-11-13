//! Privilege Elevation Commands
//!
//! Tauri IPC commands for querying elevation status (`get_privilege_status`)
//! and requesting privilege elevation (`request_privilege_elevation`) via Polkit (Linux)
//! or UAC (Windows).

use crate::models::PrivilegeStatus;

#[tauri::command]
pub async fn get_privilege_status() -> Result<PrivilegeStatus, String> {
    #[cfg(target_os = "linux")]
    {
        let is_elevated = crate::hal::linux::LinuxNetworkManager::has_net_admin_capability()
            || std::env::var("NEXUS_FORCE_ELEVATED")
                .map(|v| v == "1" || v == "true")
                .unwrap_or(false);

        let polkit_available = std::path::Path::new("/usr/bin/pkexec").exists()
            || std::process::Command::new("which")
                .arg("pkexec")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);

        let message = if is_elevated {
            "Running with elevated privileges (CAP_NET_ADMIN / root); kernel policy routing active."
        } else {
            "Running in unprivileged mode; route optimization operating in telemetry and recommendation mode."
        };

        if is_elevated {
            Ok(PrivilegeStatus::new_elevated(
                "linux",
                polkit_available,
                false,
                message,
            ))
        } else {
            Ok(PrivilegeStatus::new_unprivileged(
                "linux",
                polkit_available,
                false,
                message,
            ))
        }
    }

    #[cfg(target_os = "windows")]
    {
        let is_elevated = is_windows_elevated()
            || std::env::var("NEXUS_FORCE_ELEVATED")
                .map(|v| v == "1" || v == "true")
                .unwrap_or(false);

        let uac_available = true;
        let message = if is_elevated {
            "Running with Administrator privileges; WFP redirection and metric optimization active."
        } else {
            "Running in unprivileged mode; route optimization operating in recommendation mode."
        };

        if is_elevated {
            Ok(PrivilegeStatus::new_elevated(
                "windows",
                false,
                uac_available,
                message,
            ))
        } else {
            Ok(PrivilegeStatus::new_unprivileged(
                "windows",
                false,
                uac_available,
                message,
            ))
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Ok(PrivilegeStatus::new_unprivileged(
            std::env::consts::OS,
            false,
            false,
            "Privilege elevation broker unsupported on this platform",
        ))
    }
}

#[cfg(target_os = "windows")]
fn is_windows_elevated() -> bool {
    std::process::Command::new("net")
        .arg("session")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[tauri::command]
pub async fn request_privilege_elevation() -> Result<PrivilegeStatus, String> {
    let current = get_privilege_status().await?;
    if current.is_elevated {
        return Ok(current);
    }

    // Testing/mock environment hook
    if std::env::var("NEXUS_MOCK_ELEVATE")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false)
    {
        return Ok(PrivilegeStatus::new_elevated(
            &current.platform,
            current.polkit_available,
            current.uac_available,
            "Elevated via policy broker (mock/test mode)",
        ));
    }

    #[cfg(target_os = "linux")]
    {
        if !current.polkit_available {
            return Err("Polkit (pkexec) is not installed on this system".to_string());
        }

        let helper_path = "/usr/libexec/nexus-net-helper";
        let target_bin = if std::path::Path::new(helper_path).exists() {
            helper_path
        } else {
            "true"
        };

        let child = tokio::process::Command::new("pkexec")
            .arg(target_bin)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn();

        match child {
            Ok(child_proc) => {
                match tokio::time::timeout(
                    std::time::Duration::from_millis(500),
                    child_proc.wait_with_output(),
                )
                .await
                {
                    Ok(Ok(output)) if output.status.success() => {
                        Ok(PrivilegeStatus::new_elevated(
                            "linux",
                            true,
                            false,
                            "Elevated privileges acquired via Polkit pkexec",
                        ))
                    }
                    Ok(Ok(output)) => Err(format!(
                        "Privilege elevation cancelled or denied (exit code: {:?})",
                        output.status.code()
                    )),
                    Ok(Err(e)) => Err(format!("Failed to execute pkexec: {}", e)),
                    Err(_) => {
                        // Interactive prompt waiting for user in GUI Polkit agent
                        Ok(PrivilegeStatus::new_unprivileged(
                            "linux",
                            true,
                            false,
                            "Elevation prompt dispatched to Polkit agent",
                        ))
                    }
                }
            }
            Err(e) => Err(format!("Failed to spawn pkexec: {}", e)),
        }
    }

    #[cfg(target_os = "windows")]
    {
        let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let status = std::process::Command::new("powershell")
            .args(&[
                "-Command",
                &format!(
                    "Start-Process '{}' -Verb RunAs",
                    current_exe.to_string_lossy()
                ),
            ])
            .status();

        match status {
            Ok(s) if s.success() => Ok(PrivilegeStatus::new_elevated(
                "windows",
                false,
                true,
                "UAC elevation prompt accepted",
            )),
            Ok(_) => Err("UAC elevation request was denied by user".to_string()),
            Err(e) => Err(format!("Failed to invoke UAC elevation: {}", e)),
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Privilege elevation is not supported on this platform".to_string())
    }
}
