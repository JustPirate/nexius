use std::path::{Path, PathBuf};
use crate::models::SelectedGame;

#[tauri::command(rename_all = "snake_case")]
pub async fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let home = std::env::var("HOME").map_err(|e| e.to_string())?;
        let autostart_dir = PathBuf::from(home).join(".config").join("autostart");
        let desktop_file = autostart_dir.join("nexus-net.desktop");

        if enabled {
            std::fs::create_dir_all(&autostart_dir).map_err(|e| e.to_string())?;
            let current_exe = std::env::current_exe()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| "/usr/bin/nexus-net".to_string());
            let content = format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name=Nexus Net\n\
                 Comment=Nexus Net Route Optimizer & Gaming Lockdown\n\
                 Exec=\"{}\" --minimized\n\
                 Terminal=false\n\
                 Categories=Utility;Network;\n\
                 X-GNOME-Autostart-enabled=true\n",
                current_exe
            );
            std::fs::write(&desktop_file, content).map_err(|e| e.to_string())?;
            log::info!("Autostart enabled: created {:?}", desktop_file);
        } else if desktop_file.exists() {
            let _ = std::fs::remove_file(&desktop_file);
            log::info!("Autostart disabled: removed {:?}", desktop_file);
        }
        Ok(enabled)
    }

    #[cfg(target_os = "windows")]
    {
        let current_exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| "nexus-net.exe".to_string());
        let val = format!("\"{}\" --minimized", current_exe);

        let cmd = if enabled {
            format!(
                "Set-ItemProperty -Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run' -Name 'NexusNet' -Value '{}' -Force",
                val
            )
        } else {
            "Remove-ItemProperty -Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run' -Name 'NexusNet' -ErrorAction SilentlyContinue".to_string()
        };

        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &cmd])
            .output();

        Ok(enabled)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Ok(enabled)
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_autostart_enabled() -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(home) = std::env::var("HOME") {
            let desktop_file = PathBuf::from(home).join(".config").join("autostart").join("nexus-net.desktop");
            return Ok(desktop_file.exists());
        }
        Ok(false)
    }

    #[cfg(target_os = "windows")]
    {
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "(Get-ItemProperty -Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run' -Name 'NexusNet' -ErrorAction SilentlyContinue) -ne $null"])
            .output();
        if let Ok(o) = out {
            let text = String::from_utf8_lossy(&o.stdout).trim().to_lowercase();
            return Ok(text == "true");
        }
        Ok(false)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Ok(false)
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn send_desktop_notification(title: String, body: String) -> Result<(), String> {
    log::info!("Desktop Notification: [{}] {}", title, body);

    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("notify-send")
            .args(["--app-name=Nexus Net", &title, &body])
            .output();
    }

    #[cfg(target_os = "windows")]
    {
        let script = format!(
            "[reflection.assembly]::loadwithpartialname('System.Windows.Forms'); \
             $notify = new-object system.windows.forms.notifyicon; \
             $notify.icon = [system.drawing.systemicons]::information; \
             $notify.visible = $true; \
             $notify.showballoontip(3000, '{}', '{}', [system.windows.forms.tooltipicon]::info)",
            title.replace('\'', "''"),
            body.replace('\'', "''")
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output();
    }

    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pick_game_executable() -> Result<Option<SelectedGame>, String> {
    #[cfg(target_os = "linux")]
    {
        // Check for zenity
        if let Ok(out) = std::process::Command::new("zenity")
            .args(["--file-selection", "--title=Select Game Executable"])
            .output()
        {
            if out.status.success() {
                let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !path_str.is_empty() {
                    return Ok(Some(build_selected_game_from_path(&path_str)));
                }
            }
        }

        // Check for kdialog
        if let Ok(out) = std::process::Command::new("kdialog")
            .args(["--getopenfilename", ".", "*|All Files"])
            .output()
        {
            if out.status.success() {
                let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !path_str.is_empty() {
                    return Ok(Some(build_selected_game_from_path(&path_str)));
                }
            }
        }

        Ok(None)
    }

    #[cfg(target_os = "windows")]
    {
        let script = "[System.Reflection.Assembly]::LoadWithPartialName('System.Windows.Forms') | Out-Null; \
                      $dlg = New-Object System.Windows.Forms.OpenFileDialog; \
                      $dlg.Filter = 'Game Executables (*.exe)|*.exe|All Files (*.*)|*.*'; \
                      $dlg.Title = 'Select Game Executable'; \
                      if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $dlg.FileName }";

        if let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
        {
            if out.status.success() {
                let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !path_str.is_empty() {
                    return Ok(Some(build_selected_game_from_path(&path_str)));
                }
            }
        }

        Ok(None)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Ok(None)
    }
}

fn build_selected_game_from_path(raw_path: &str) -> SelectedGame {
    let path = Path::new(raw_path);
    let file_stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Custom Game");

    // Capitalize first letter of file stem
    let mut chars = file_stem.chars();
    let name = match chars.next() {
        None => "Custom Game".to_string(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    };

    SelectedGame {
        name,
        exe_path: raw_path.to_string(),
        genre: "Custom Executable".to_string(),
    }
}
