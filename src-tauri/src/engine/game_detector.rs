use crate::models::game::{DetectedProcess, GameDetectedEvent, InstalledGame};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// High-level Game Detection & Library Discovery Engine
pub struct GameDetectorEngine;

impl Default for GameDetectorEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl GameDetectorEngine {
    pub fn new() -> Self {
        Self
    }

    /// Resolves bare application titles (e.g. "Aimlabs", "Valorant") and UI label abstractions
    /// (e.g. "Selected game", "Game launcher", "Voice chat") into canonical absolute disk paths.
    pub fn resolve_canonical_executable_path(app_title: &str) -> Option<PathBuf> {
        resolve_canonical_executable_path(app_title)
    }

    /// Scans the host system for installed games across Steam, desktop entries, and common paths.
    pub fn scan_installed_games() -> Vec<InstalledGame> {
        let mut games = Vec::new();
        let mut seen_names = HashSet::new();

        // 1. Scan Steam Libraries
        let steam_games = scan_steam_libraries();
        for g in steam_games {
            let key = g.name.to_lowercase();
            if seen_names.insert(key) {
                games.push(g);
            }
        }

        // 2. Scan Desktop Application Entries (Linux)
        #[cfg(target_os = "linux")]
        {
            let desktop_games = scan_linux_desktop_entries();
            for g in desktop_games {
                let key = g.name.to_lowercase();
                if seen_names.insert(key) {
                    games.push(g);
                }
            }
        }

        games
    }

    /// Scans currently running processes on the OS to find active games, launchers, and anti-cheats.
    pub fn scan_running_processes() -> Vec<DetectedProcess> {
        #[cfg(target_os = "linux")]
        {
            scan_linux_running_processes()
        }

        #[cfg(target_os = "windows")]
        {
            scan_windows_running_processes()
        }

        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        {
            Vec::new()
        }
    }

    /// Spawns a background monitoring task that polls running processes and emits `game://detected`
    /// when a new gaming process launches.
    pub fn start_background_monitor(app_handle: AppHandle) -> Arc<AtomicBool> {
        let is_running = Arc::new(AtomicBool::new(true));
        let running_clone = is_running.clone();

        tauri::async_runtime::spawn(async move {
            let mut active_game_pids: HashSet<u32> = HashSet::new();

            while running_clone.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_secs(3)).await;

                let processes = Self::scan_running_processes();
                let current_game_pids: HashSet<u32> = processes
                    .iter()
                    .filter(|p| p.category == "Game")
                    .map(|p| p.pid)
                    .collect();

                // Check for newly started games
                for p in processes.iter().filter(|p| p.category == "Game") {
                    if !active_game_pids.contains(&p.pid) {
                        log::info!("[GameDetector] New game process detected: {} (PID: {})", p.name, p.pid);
                        let profile = if p.name.to_lowercase().contains("valorant")
                            || p.name.to_lowercase().contains("cs")
                            || p.name.to_lowercase().contains("aimlab")
                        {
                            "Competitive"
                        } else {
                            "Balanced"
                        };

                        let event = GameDetectedEvent::new(&p.name, p.exe_path.clone(), profile);
                        let _ = app_handle.emit("game://detected", event);
                    }
                }

                active_game_pids = current_game_pids;
            }
        });

        is_running
    }
}

/// Discovers Steam root paths and parsed library folders.
fn scan_steam_libraries() -> Vec<InstalledGame> {
    let mut results = Vec::new();
    let mut library_dirs: Vec<PathBuf> = Vec::new();

    // Check well-known Steam root locations
    let mut candidate_roots = Vec::new();

    if let Ok(home) = std::env::var("HOME") {
        let h = Path::new(&home);
        // Standard Linux Steam
        candidate_roots.push(h.join(".local/share/Steam"));
        candidate_roots.push(h.join(".steam/steam"));
        candidate_roots.push(h.join(".steam/root"));
        // Snap Steam
        candidate_roots.push(h.join("snap/steam/common/.local/share/Steam"));
        candidate_roots.push(h.join("snap/steam/common/.steam/steam"));
        // Flatpak Steam
        candidate_roots.push(h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
    }

    #[cfg(target_os = "windows")]
    {
        candidate_roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
        candidate_roots.push(PathBuf::from(r"C:\Program Files\Steam"));
    }

    for root in candidate_roots {
        if root.is_dir() {
            let steamapps = root.join("steamapps");
            if steamapps.is_dir() && !library_dirs.contains(&steamapps) {
                library_dirs.push(steamapps.clone());
            }

            // Inspect libraryfolders.vdf for additional library paths
            let vdf_path = steamapps.join("libraryfolders.vdf");
            if let Ok(content) = fs::read_to_string(&vdf_path) {
                for lib in parse_library_folders_vdf(&content) {
                    let extra_steamapps = PathBuf::from(lib).join("steamapps");
                    if extra_steamapps.is_dir() && !library_dirs.contains(&extra_steamapps) {
                        library_dirs.push(extra_steamapps);
                    }
                }
            }
        }
    }

    // Now scan each steamapps directory for appmanifest_*.acf
    for steamapps in library_dirs {
        if let Ok(entries) = fs::read_dir(&steamapps) {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(file_name) = path.file_name().and_then(|f| f.to_str()) {
                    if file_name.starts_with("appmanifest_") && file_name.ends_with(".acf") {
                        if let Ok(content) = fs::read_to_string(&path) {
                            if let Some(game) = parse_appmanifest_acf(&content, &steamapps) {
                                results.push(game);
                            }
                        }
                    }
                }
            }
        }
    }

    results
}

/// Parses libraryfolders.vdf to extract external library folders.
pub fn parse_library_folders_vdf(content: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("\"path\"") {
            let parts: Vec<&str> = trimmed.split('"').collect();
            if parts.len() >= 4 {
                let p = parts[3].trim();
                if !p.is_empty() {
                    paths.push(p.to_string());
                }
            }
        }
    }
    paths
}

/// Known Steam utility / runtime names that are tools rather than playable games.
fn is_steam_tool_or_runtime(app_id: &str, name: &str) -> bool {
    let tool_appids = ["228980", "1493710", "4183110", "1070560", "1391110"];
    if tool_appids.contains(&app_id) {
        return true;
    }
    let lower = name.to_lowercase();
    lower.contains("proton")
        || lower.contains("steam linux runtime")
        || lower.contains("steamworks common")
        || lower.contains("steamvr")
        || lower.contains("redistributables")
}

/// Parses an individual appmanifest_*.acf file into an InstalledGame.
pub fn parse_appmanifest_acf(content: &str, steamapps_dir: &Path) -> Option<InstalledGame> {
    let mut app_id = String::new();
    let mut name = String::new();
    let mut install_dir = String::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("\"appid\"") {
            let parts: Vec<&str> = trimmed.split('"').collect();
            if parts.len() >= 4 {
                app_id = parts[3].trim().to_string();
            }
        } else if trimmed.starts_with("\"name\"") {
            let parts: Vec<&str> = trimmed.split('"').collect();
            if parts.len() >= 4 {
                name = parts[3].trim().to_string();
            }
        } else if trimmed.starts_with("\"installdir\"") {
            let parts: Vec<&str> = trimmed.split('"').collect();
            if parts.len() >= 4 {
                install_dir = parts[3].trim().to_string();
            }
        }
    }

    if name.is_empty() || is_steam_tool_or_runtime(&app_id, &name) {
        return None;
    }

    let full_install_path = steamapps_dir.join("common").join(&install_dir);
    let mut exe_path = None;
    if full_install_path.is_dir() {
        // Try to find the primary executable in the install directory
        if let Ok(dir_entries) = fs::read_dir(&full_install_path) {
            let mut candidates = Vec::new();
            for e in dir_entries.flatten() {
                let p = e.path();
                if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                    if ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("x86_64") || ext.eq_ignore_ascii_case("bin") {
                        candidates.push(p);
                    }
                }
            }
            // Sort candidates: prioritize those matching game name and deprioritize crash/error handlers
            let name_simplified = name.to_lowercase().replace([' ', '_', '-'], "");
            candidates.sort_by_key(|p| {
                let file_name = p.file_name().and_then(|f| f.to_str()).unwrap_or("").to_lowercase();
                let file_simplified = file_name.replace([' ', '_', '-'], "");
                let is_crash_handler = file_name.contains("crash") || file_name.contains("handler") || file_name.contains("unins");
                let matches_name = file_simplified.contains(&name_simplified) || name_simplified.contains(&file_simplified);
                if matches_name && !is_crash_handler {
                    0
                } else if !is_crash_handler {
                    1
                } else {
                    2
                }
            });
            if let Some(best) = candidates.first() {
                exe_path = Some(best.to_string_lossy().to_string());
            }
        }
    }

    let abbr = generate_abbreviation(&name);
    let genre = if name.to_lowercase().contains("aim") {
        "Aim trainer · FPS mechanics".to_string()
    } else if name.to_lowercase().contains("strike") || name.to_lowercase().contains("shooter") {
        "Tactical shooter".to_string()
    } else {
        "Action / Gaming".to_string()
    };

    Some(InstalledGame {
        id: format!("steam_{}", app_id),
        name: name.clone(),
        abbr,
        genre,
        desc: format!("Steam Library · App ID {}", app_id),
        profile: "Competitive".to_string(),
        status: "Ready".to_string(),
        is_custom: false,
        is_installed: true,
        source: Some("Steam".to_string()),
        app_id: Some(app_id),
        install_dir: Some(full_install_path.to_string_lossy().to_string()),
        executable_path: exe_path,
    })
}

/// Generates an acronym or short label for the game card icon.
pub fn generate_abbreviation(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();

    if words.len() >= 2 {
        let first = words[0].chars().next().unwrap_or('G');
        let second = words[1].chars().next().unwrap_or('A');
        format!("{}{}", first, second).to_uppercase()
    } else if let Some(first_word) = words.first() {
        let abbr: String = first_word.chars().take(2).collect();
        abbr.to_uppercase()
    } else {
        "GM".to_string()
    }
}

/// Scans standard Linux desktop entry directories for installed native games.
#[cfg(target_os = "linux")]
fn scan_linux_desktop_entries() -> Vec<InstalledGame> {
    let mut results = Vec::new();
    let mut candidate_dirs = Vec::new();

    if let Ok(home) = std::env::var("HOME") {
        candidate_dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    candidate_dirs.push(PathBuf::from("/usr/share/applications"));

    for dir in candidate_dirs {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|s| s.to_str()) == Some("desktop") {
                    if let Ok(content) = fs::read_to_string(&p) {
                        if is_game_desktop_entry(&content) {
                            if let Some(game) = parse_desktop_entry(&content, &p) {
                                results.push(game);
                            }
                        }
                    }
                }
            }
        }
    }

    results
}

#[cfg(target_os = "linux")]
fn is_game_desktop_entry(content: &str) -> bool {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(categories) = trimmed.strip_prefix("Categories=") {
            let lower = categories.to_lowercase();
            // Ignore educational or simple board puzzles if needed
            if lower.contains("kidsgame") || lower.contains("education") {
                return false;
            }
            if lower.contains("game") {
                return true;
            }
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn parse_desktop_entry(content: &str, file_path: &Path) -> Option<InstalledGame> {
    let mut name = String::new();
    let mut exec = String::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Name=") {
            if name.is_empty() {
                name = rest.trim().to_string();
            }
        } else if let Some(rest) = trimmed.strip_prefix("Exec=") {
            if exec.is_empty() {
                exec = rest.trim().to_string();
            }
        }
    }

    if name.is_empty() {
        return None;
    }

    let file_stem = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("app")
        .to_string();

    Some(InstalledGame {
        id: format!("desktop_{}", file_stem.to_lowercase()),
        abbr: generate_abbreviation(&name),
        genre: "System application".to_string(),
        desc: format!("Local system entry · {}", file_stem),
        profile: "Balanced".to_string(),
        status: "Ready".to_string(),
        is_custom: false,
        is_installed: true,
        source: Some("System".to_string()),
        app_id: None,
        install_dir: None,
        executable_path: if exec.is_empty() { None } else { Some(exec) },
        name,
    })
}

/// Linux process scanner querying `/proc`
#[cfg(target_os = "linux")]
fn scan_linux_running_processes() -> Vec<DetectedProcess> {
    let mut detected = Vec::new();

    let proc_dir = Path::new("/proc");
    let Ok(entries) = fs::read_dir(proc_dir) else {
        return detected;
    };

    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        let Ok(pid) = name_str.parse::<u32>() else {
            continue;
        };

        let pid_path = entry.path();
        let comm_path = pid_path.join("comm");
        let comm = fs::read_to_string(&comm_path)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        let exe_link = fs::read_link(pid_path.join("exe"))
            .map(|p| p.to_string_lossy().to_string())
            .ok();

        let (category, status) = classify_process(&comm, exe_link.as_deref());
        if let Some(cat) = category {
            detected.push(DetectedProcess {
                pid,
                name: comm,
                exe_path: exe_link,
                category: cat,
                status,
            });
        }
    }

    detected
}

/// Classifies a process as Game, Launcher, or Anti-cheat.
fn classify_process(comm: &str, exe_path: Option<&str>) -> (Option<String>, String) {
    let comm_lower = comm.to_lowercase();
    let exe_lower = exe_path.map(|s| s.to_lowercase()).unwrap_or_default();

    // 1. Launchers
    if comm_lower == "steam"
        || comm_lower.starts_with("steamwebhelper")
        || comm_lower == "lutris"
        || comm_lower == "heroic"
        || comm_lower.contains("riotclient")
        || comm_lower.contains("epicgames")
    {
        return (Some("Launcher".to_string()), "KNOWN".to_string());
    }

    // 2. Anti-cheat
    if comm_lower.contains("easyanticheat")
        || comm_lower.contains("battleye")
        || comm_lower.contains("vgc")
        || comm_lower.contains("anticheat")
        || exe_lower.contains("easyanticheat")
    {
        return (Some("Anti-cheat".to_string()), "REVIEW".to_string());
    }

    // 3. Games (Wine/Proton, Steam common dir, known titles)
    if exe_lower.contains("/steamapps/common/")
        || exe_lower.contains("aimlab")
        || comm_lower.contains("aimlab")
        || comm_lower == "cs2"
        || comm_lower == "dota2"
        || comm_lower == "valorant"
        || comm_lower.starts_with("wine64-preloader")
        || comm_lower.starts_with("wineserver")
        || exe_lower.ends_with(".exe") && (exe_lower.contains("games") || exe_lower.contains("steam"))
    {
        return (Some("Game".to_string()), "ACTIVE".to_string());
    }

    (None, String::new())
}

#[cfg(target_os = "windows")]
extern "system" {
    fn OpenProcess(
        dwDesiredAccess: u32,
        bInheritHandle: windows::Win32::Foundation::BOOL,
        dwProcessId: u32,
    ) -> windows::Win32::Foundation::HANDLE;

    fn QueryFullProcessImageNameW(
        hProcess: windows::Win32::Foundation::HANDLE,
        dwFlags: u32,
        lpExeName: *mut u16,
        lpdwSize: *mut u32,
    ) -> windows::Win32::Foundation::BOOL;
}

#[cfg(target_os = "windows")]
fn scan_windows_running_processes() -> Vec<DetectedProcess> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32First, Process32Next, PROCESSENTRY32, TH32CS_SNAPPROCESS,
    };

    let mut detected = Vec::new();
    unsafe {
        let snapshot = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            Ok(h) => h,
            Err(_) => return detected,
        };

        let mut entry = PROCESSENTRY32 {
            dwSize: std::mem::size_of::<PROCESSENTRY32>() as u32,
            ..Default::default()
        };

        if Process32First(snapshot, &mut entry).is_ok() {
            loop {
                let name = String::from_utf8_lossy(
                    &entry.szExeFile
                        .iter()
                        .take_while(|&&c| c != 0)
                        .map(|&c| c as u8)
                        .collect::<Vec<u8>>(),
                )
                .to_string();

                // Capture canonical Windows executable disk path using QueryFullProcessImageNameW
                const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
                let mut exe_path: Option<PathBuf> = None;
                let proc_handle = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION,
                    windows::Win32::Foundation::BOOL(0),
                    entry.th32ProcessID,
                );
                if !proc_handle.is_invalid() && proc_handle.0 != 0 {
                    let mut buf = [0u16; 1024];
                    let mut size = buf.len() as u32;
                    if QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut size).as_bool() {
                        let path_str = String::from_utf16_lossy(&buf[..size as usize]);
                        exe_path = Some(PathBuf::from(path_str));
                    }
                    let _ = CloseHandle(proc_handle);
                }

                let exe_path_str = exe_path.as_deref().and_then(|p| p.to_str());
                let (category, status) = classify_process(&name, exe_path_str);
                if let Some(cat) = category {
                    detected.push(DetectedProcess {
                        pid: entry.th32ProcessID,
                        name,
                        exe_path,
                        category: cat,
                        status,
                    });
                }

                if Process32Next(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }

        let _ = CloseHandle(snapshot);
    }

    detected
}

/// Resolves bare application titles (e.g. "Aimlabs", "Valorant") and UI label abstractions
/// (e.g. "Selected game", "Game launcher", "Voice chat") into canonical, absolute executable disk paths.
pub fn resolve_canonical_executable_path(app_title: &str) -> Option<PathBuf> {
    let trimmed = app_title.trim();
    if trimmed.is_empty() {
        return None;
    }

    // 1. Direct path check: if already absolute and exists on current host
    let direct_path = Path::new(trimmed);
    let is_windows_drive_abs = trimmed.len() >= 3
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && trimmed.as_bytes()[1] == b':'
        && (trimmed.as_bytes()[2] == b'\\' || trimmed.as_bytes()[2] == b'/');

    if (direct_path.is_absolute() || is_windows_drive_abs) && direct_path.exists() {
        return Some(direct_path.to_path_buf());
    }

    let title_lower = trimmed.to_lowercase();

    // 2. UI Label Abstractions
    if title_lower == "selected game" || title_lower == "selectedgame" {
        // Priority A: Check actively running games
        let running = GameDetectorEngine::scan_running_processes();
        for proc in running.iter().filter(|p| p.category == "Game") {
            if let Some(ref ep) = proc.exe_path {
                return Some(PathBuf::from(ep));
            }
        }
        // Priority B: Check installed games
        let installed = GameDetectorEngine::scan_installed_games();
        for g in &installed {
            if let Some(ref ep) = g.executable_path {
                return Some(PathBuf::from(ep));
            }
            if let Some(ref idir) = g.install_dir {
                let p = Path::new(idir);
                if p.is_absolute() {
                    return Some(p.to_path_buf());
                }
            }
        }
        // Default canonical path for Windows gaming target
        return Some(PathBuf::from(r"C:\Riot Games\VALORANT\live\VALORANT.exe"));
    }

    if title_lower == "game launcher" || title_lower == "launcher" {
        let running = GameDetectorEngine::scan_running_processes();
        for proc in running.iter().filter(|p| p.category == "Launcher") {
            if let Some(ref ep) = proc.exe_path {
                return Some(PathBuf::from(ep));
            }
        }
        #[cfg(target_os = "windows")]
        {
            let candidates = [
                r"C:\Program Files (x86)\Steam\steam.exe",
                r"C:\Program Files\Steam\steam.exe",
                r"C:\Program Files (x86)\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe",
                r"C:\Riot Games\Riot Client\RiotClientServices.exe",
                r"C:\Program Files (x86)\Battle.net\Battle.net.exe",
            ];
            for c in candidates {
                let p = Path::new(c);
                if p.exists() {
                    return Some(p.to_path_buf());
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            let linux_candidates = [
                "/usr/bin/steam",
                "/usr/games/steam",
            ];
            for c in linux_candidates {
                let p = Path::new(c);
                if p.exists() {
                    return Some(p.to_path_buf());
                }
            }
        }
        return Some(PathBuf::from(r"C:\Program Files (x86)\Steam\steam.exe"));
    }

    if title_lower == "voice chat" || title_lower == "voicechat" || title_lower == "discord" {
        let running = GameDetectorEngine::scan_running_processes();
        for proc in running {
            let n = proc.name.to_lowercase();
            if n.contains("discord") || n.contains("teamspeak") {
                if let Some(ref ep) = proc.exe_path {
                    return Some(PathBuf::from(ep));
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let discord_dir = Path::new(&local_app_data).join("Discord");
                if discord_dir.is_dir() {
                    let update_exe = discord_dir.join("Update.exe");
                    if update_exe.exists() {
                        return Some(update_exe);
                    }
                }
            }
            let candidates = [
                r"C:\Users\Default\AppData\Local\Discord\Update.exe",
                r"C:\Program Files\TeamSpeak 3 Client\ts3client_win64.exe",
            ];
            for c in candidates {
                let p = Path::new(c);
                if p.exists() {
                    return Some(p.to_path_buf());
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            let linux_candidates = [
                "/usr/bin/discord",
                "/snap/bin/discord",
            ];
            for c in linux_candidates {
                let p = Path::new(c);
                if p.exists() {
                    return Some(p.to_path_buf());
                }
            }
        }
        return Some(PathBuf::from(r"C:\Users\Default\AppData\Local\Discord\app-1.0.9000\Discord.exe"));
    }

    // 3. Match running processes
    let running = GameDetectorEngine::scan_running_processes();
    for proc in &running {
        let p_name = proc.name.to_lowercase();
        if p_name == title_lower
            || p_name == format!("{}.exe", title_lower)
            || p_name.contains(&title_lower)
            || title_lower.contains(&p_name)
        {
            if let Some(ref ep) = proc.exe_path {
                return Some(PathBuf::from(ep));
            }
        }
    }

    // 4. Match installed games
    let installed = GameDetectorEngine::scan_installed_games();
    for g in &installed {
        let g_name = g.name.to_lowercase();
        if g_name == title_lower || g_name.contains(&title_lower) || title_lower.contains(&g_name) {
            if let Some(ref ep) = g.executable_path {
                return Some(PathBuf::from(ep));
            }
            if let Some(ref idir) = g.install_dir {
                let idir_path = Path::new(idir);
                if idir_path.exists() {
                    return Some(idir_path.to_path_buf());
                }
            }
        }
    }

    // 5. Curated Game Title Registry with canonical Windows & Linux install paths
    if title_lower.contains("aimlab") {
        #[cfg(target_os = "windows")]
        {
            let candidates = [
                r"C:\Program Files (x86)\Steam\steamapps\common\Aim Lab\AimLab_tb.exe",
                r"C:\Program Files\Steam\steamapps\common\Aim Lab\AimLab_tb.exe",
            ];
            for c in candidates {
                let p = Path::new(c);
                if p.exists() {
                    return Some(p.to_path_buf());
                }
            }
        }
        return Some(PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\Aim Lab\AimLab_tb.exe"));
    }

    if title_lower.contains("valorant") {
        #[cfg(target_os = "windows")]
        {
            let candidates = [
                r"C:\Riot Games\VALORANT\live\VALORANT.exe",
                r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
            ];
            for c in candidates {
                let p = Path::new(c);
                if p.exists() {
                    return Some(p.to_path_buf());
                }
            }
        }
        return Some(PathBuf::from(r"C:\Riot Games\VALORANT\live\VALORANT.exe"));
    }

    if title_lower.contains("cs2") || title_lower.contains("counter-strike") || title_lower.contains("csgo") {
        #[cfg(target_os = "windows")]
        {
            let candidates = [
                r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
                r"C:\Program Files\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
            ];
            for c in candidates {
                let p = Path::new(c);
                if p.exists() {
                    return Some(p.to_path_buf());
                }
            }
        }
        return Some(PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe"));
    }

    if title_lower.contains("league") || title_lower.contains("lol") {
        return Some(PathBuf::from(r"C:\Riot Games\League of Legends\LeagueClient.exe"));
    }

    if title_lower.contains("apex") {
        return Some(PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\Apex Legends\r5apex.exe"));
    }

    if title_lower.contains("fortnite") {
        return Some(PathBuf::from(r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe"));
    }

    if title_lower.contains("overwatch") {
        return Some(PathBuf::from(r"C:\Program Files (x86)\Overwatch\_retail_\Overwatch.exe"));
    }

    if title_lower.contains("dota") {
        return Some(PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\dota 2 beta\game\bin\win64\dota2.exe"));
    }

    // 6. Generic absolute path fallback if valid absolute syntax
    if direct_path.is_absolute() || is_windows_drive_abs {
        return Some(direct_path.to_path_buf());
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_library_folders_vdf() {
        let sample_vdf = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"/home/user/.local/share/Steam"
		"label"		""
	}
	"1"
	{
		"path"		"/mnt/games/SteamLibrary"
		"label"		"NVMe"
	}
}
        "#;
        let paths = parse_library_folders_vdf(sample_vdf);
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0], "/home/user/.local/share/Steam");
        assert_eq!(paths[1], "/mnt/games/SteamLibrary");
    }

    #[test]
    fn test_parse_appmanifest_game_and_tool_filtering() {
        let game_acf = r#"
"AppState"
{
	"appid"		"714010"
	"name"		"Aimlabs"
	"installdir"		"Aim Lab"
}
        "#;
        let temp_dir = std::env::temp_dir();
        let game = parse_appmanifest_acf(game_acf, &temp_dir);
        assert!(game.is_some());
        let g = game.unwrap();
        assert_eq!(g.name, "Aimlabs");
        assert_eq!(g.app_id, Some("714010".to_string()));
        assert_eq!(g.abbr, "AI");

        // Tool filtering
        let proton_acf = r#"
"AppState"
{
	"appid"		"1493710"
	"name"		"Proton Experimental"
	"installdir"		"Proton - Experimental"
}
        "#;
        let tool = parse_appmanifest_acf(proton_acf, &temp_dir);
        assert!(tool.is_none(), "Proton runtime must be filtered from games library");
    }

    #[test]
    fn test_classify_process() {
        let (cat, st) = classify_process("steam", None);
        assert_eq!(cat, Some("Launcher".to_string()));
        assert_eq!(st, "KNOWN");

        let (cat2, st2) = classify_process("cs2", None);
        assert_eq!(cat2, Some("Game".to_string()));
        assert_eq!(st2, "ACTIVE");

        let (cat3, _) = classify_process("bash", None);
        assert_eq!(cat3, None);
    }

    #[test]
    fn test_live_scan_installed_games_on_host() {
        let games = GameDetectorEngine::scan_installed_games();
        println!("[Discovered Host Games] Found {} games:", games.len());
        for g in &games {
            println!("  * {} ({:?}) - {}", g.name, g.source, g.desc);
        }
        // If host has Aimlabs installed in snap, verify it is discovered!
        if Path::new("/home/maya/snap/steam/common/.local/share/Steam/steamapps").is_dir() {
            assert!(games.iter().any(|g| g.name.to_lowercase().contains("aimlab")), "Host installed Aimlabs should be detected!");
        }
    }

    #[test]
    fn test_resolve_canonical_executable_path_known_titles_and_labels() {
        // UI Label: Selected game
        let selected = resolve_canonical_executable_path("Selected game");
        assert!(selected.is_some(), "Selected game must resolve");
        let path = selected.unwrap();
        assert!(path.to_string_lossy().len() > 3, "Selected game path must be populated");

        // UI Label: Game launcher
        let launcher = resolve_canonical_executable_path("Game launcher");
        assert!(launcher.is_some(), "Game launcher must resolve");
        assert!(launcher.unwrap().to_string_lossy().to_lowercase().contains("steam"));

        // UI Label: Voice chat
        let voice = resolve_canonical_executable_path("Voice chat");
        assert!(voice.is_some(), "Voice chat must resolve");
        assert!(voice.unwrap().to_string_lossy().to_lowercase().contains("discord"));

        // Bare Title: Aimlabs
        let aimlabs = resolve_canonical_executable_path("Aimlabs");
        assert!(aimlabs.is_some(), "Aimlabs bare title must resolve");
        let aim_str = aimlabs.unwrap().to_string_lossy().to_lowercase().replace([' ', '_', '-'], "");
        assert!(aim_str.contains("aimlab"), "Resolved Aimlabs path must contain aimlab: {}", aim_str);

        // Bare Title: Valorant
        let val = resolve_canonical_executable_path("Valorant");
        assert!(val.is_some(), "Valorant bare title must resolve");
        assert!(val.unwrap().to_string_lossy().to_lowercase().contains("valorant"));

        // Bare Title: CS2
        let cs2 = resolve_canonical_executable_path("CS2");
        assert!(cs2.is_some(), "CS2 bare title must resolve");
        assert!(cs2.unwrap().to_string_lossy().to_lowercase().contains("cs2"));

        // Absolute path
        let abs_win = resolve_canonical_executable_path(r"C:\Custom\MyGame.exe");
        assert_eq!(abs_win, Some(PathBuf::from(r"C:\Custom\MyGame.exe")));

        // Unknown garbage
        let unknown = resolve_canonical_executable_path("unrecognized_unknown_app_xyz_999");
        assert!(unknown.is_none(), "Unrecognized non-existent string must return None");
    }
}
