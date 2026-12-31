//! Live OS Process Watcher Engine & Game/Helper Allowlist Resolver
//!
//! - Maps known games (`KNOWN_GAME_EXECUTABLES`) and UI allowlist helper categories
//!   to concrete OS executables.
//! - Polls `ProcessWatcher` every 5s when `AppConfig.settings["autoDetect"]` is true,
//!   emitting `game://detected` (`GameDetectedEvent`) for newly detected games.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::Emitter;
use tokio::sync::{broadcast, RwLock};

use crate::hal::get_process_watcher;
use crate::models::{AppConfig, GameDetectedEvent, RunningProcess};

/// Known game titles -> (recommended profile, known executable names).
pub const KNOWN_GAME_EXECUTABLES: &[(&str, &str, &[&str])] = &[
    (
        "VALORANT",
        "Competitive",
        &[
            "VALORANT-Win64-Shipping.exe",
            "RiotClientServices.exe",
            "vgc.exe",
        ],
    ),
    (
        "Counter-Strike 2",
        "Competitive",
        &["cs2.exe", "cs2", "steam"],
    ),
    (
        "Apex Legends",
        "Balanced",
        &["r5apex.exe", "r5apex_dx12.exe", "EasyAntiCheat_EOS.exe"],
    ),
    (
        "Fortnite",
        "Competitive",
        &["FortniteClient-Win64-Shipping.exe", "EpicGamesLauncher.exe"],
    ),
    (
        "Overwatch 2",
        "Balanced",
        &["Overwatch.exe", "Battle.net.exe"],
    ),
];

/// Helper category executables mapped from UI allowlist checkboxes.
pub const HELPER_CATEGORY_EXECUTABLES: &[(&str, &[&str])] = &[
    (
        "Game launcher",
        &[
            "steam",
            "steam.exe",
            "RiotClientServices.exe",
            "EpicGamesLauncher.exe",
            "Battle.net.exe",
        ],
    ),
    (
        "Voice chat",
        &[
            "discord",
            "Discord",
            "Discord.exe",
            "teamspeak3",
            "ts3client_win64.exe",
        ],
    ),
    (
        "Anti-cheat / helper",
        &["vgc.exe", "EasyAntiCheat_EOS.exe", "BEService.exe"],
    ),
    (
        "Game updater",
        &[
            "steam",
            "steam.exe",
            "RiotClientServices.exe",
            "EpicGamesLauncher.exe",
            "Battle.net.exe",
        ],
    ),
    (
        "Platform services",
        &["steamwebhelper", "steamwebhelper.exe"],
    ),
];

fn basename_lower(path_or_name: &str) -> String {
    let trimmed = path_or_name.trim().to_lowercase();
    Path::new(&trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&trimmed)
        .to_string()
}

/// Checks whether a running process matches an executable name or path.
pub fn process_matches_executable(proc: &RunningProcess, target: &str) -> bool {
    let target_lower = target.trim().to_lowercase();
    if target_lower.is_empty() {
        return false;
    }
    let target_base = basename_lower(&target_lower);
    let proc_name_lower = proc.name.trim().to_lowercase();

    if proc_name_lower == target_lower || proc_name_lower == target_base {
        return true;
    }

    let cmd = proc.cmdline.trim();
    if !cmd.is_empty() {
        let cmd_lower = cmd.to_lowercase();
        if cmd_lower == target_lower || basename_lower(&cmd_lower) == target_base {
            return true;
        }
        if let Some(argv0) = cmd.split_whitespace().next() {
            let argv0_lower = argv0.to_lowercase();
            if argv0_lower == target_lower || basename_lower(&argv0_lower) == target_base {
                return true;
            }
        }
    }

    false
}

/// Looks up candidate executable names for a UI allowlist category or known game title.
pub fn category_or_game_executables(label: &str) -> Option<&'static [&'static str]> {
    let trimmed = label.trim();
    for (cat, exes) in HELPER_CATEGORY_EXECUTABLES {
        if cat.eq_ignore_ascii_case(trimmed) {
            return Some(exes);
        }
    }
    for (game, _, exes) in KNOWN_GAME_EXECUTABLES {
        if game.eq_ignore_ascii_case(trimmed) {
            return Some(exes);
        }
    }
    None
}

/// Resolves UI allowlist labels (categories, game names, and concrete executable names/paths)
/// into concrete executable names/paths suitable for firewall rules.
pub fn resolve_allowlist_entries(entries: &[String], running: &[RunningProcess]) -> Vec<String> {
    let mut resolved = Vec::new();
    let mut seen = HashSet::new();

    for entry in entries {
        let trimmed = entry.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("Selected game") {
            continue;
        }

        if let Some(candidates) = category_or_game_executables(trimmed) {
            for proc in running {
                if candidates
                    .iter()
                    .any(|cand| process_matches_executable(proc, cand))
                {
                    let token = if cfg!(target_os = "windows") && !proc.cmdline.trim().is_empty() {
                        proc.cmdline.trim().to_string()
                    } else {
                        proc.name.trim().to_string()
                    };
                    if !token.is_empty() && seen.insert(token.to_lowercase()) {
                        resolved.push(token);
                    }
                }
            }
        } else if seen.insert(trimmed.to_lowercase()) {
            resolved.push(trimmed.to_string());
        }
    }

    resolved
}

/// Counts currently running OS processes that are NOT covered by `resolved_allowed`.
pub fn count_non_allowlisted_processes(
    running: &[RunningProcess],
    resolved_allowed: &[String],
) -> u32 {
    running
        .iter()
        .filter(|proc| {
            !resolved_allowed
                .iter()
                .any(|allowed| process_matches_executable(proc, allowed))
        })
        .count() as u32
}

static GLOBAL_PROCESS_WATCHER_ENGINE: OnceLock<Arc<ProcessWatcherEngine>> = OnceLock::new();

pub struct ProcessWatcherEngine {
    app_handle: RwLock<Option<tauri::AppHandle>>,
    seen_games: RwLock<HashSet<String>>,
    shutdown_tx: broadcast::Sender<()>,
}

impl ProcessWatcherEngine {
    pub fn get_or_init() -> Arc<Self> {
        GLOBAL_PROCESS_WATCHER_ENGINE
            .get_or_init(|| {
                let (shutdown_tx, _) = broadcast::channel(1);
                Arc::new(Self {
                    app_handle: RwLock::new(None),
                    seen_games: RwLock::new(HashSet::new()),
                    shutdown_tx,
                })
            })
            .clone()
    }

    pub fn global() -> Option<Arc<Self>> {
        GLOBAL_PROCESS_WATCHER_ENGINE.get().cloned()
    }

    pub async fn set_app_handle(&self, handle: tauri::AppHandle) {
        let mut guard = self.app_handle.write().await;
        *guard = Some(handle);
    }

    /// Scans all running OS processes and annotates known or custom game matches.
    pub async fn scan_running_processes(&self) -> Result<Vec<RunningProcess>, String> {
        let config = AppConfig::load_from_disk().unwrap_or_default();
        let watcher = get_process_watcher();
        let mut processes = watcher.list_running_processes().await?;

        for proc in &mut processes {
            if let Some((game_title, _, _)) = KNOWN_GAME_EXECUTABLES
                .iter()
                .find(|(_, _, exes)| exes.iter().any(|exe| process_matches_executable(proc, exe)))
            {
                proc.matched_game = Some((*game_title).to_string());
                continue;
            }

            if let Some(custom_game) = config
                .custom_games
                .iter()
                .find(|cg| process_matches_executable(proc, cg))
            {
                proc.matched_game = Some(custom_game.clone());
            }
        }

        processes.sort_by(|a, b| {
            b.matched_game
                .is_some()
                .cmp(&a.matched_game.is_some())
                .then_with(|| a.pid.cmp(&b.pid))
        });

        Ok(processes)
    }

    /// Performs one auto-detection pass, emitting `game://detected` for newly launched games.
    pub async fn poll_and_emit_detections(&self) {
        let config = AppConfig::load_from_disk().unwrap_or_default();
        let auto_detect = config.settings.get("autoDetect").copied().unwrap_or(true);
        if !auto_detect {
            return;
        }

        let Ok(processes) = self.scan_running_processes().await else {
            return;
        };

        let mut active_games: HashSet<String> = HashSet::new();
        let mut newly_detected: Vec<GameDetectedEvent> = Vec::new();

        {
            let mut seen = self.seen_games.write().await;
            for proc in &processes {
                if let Some(ref game_title) = proc.matched_game {
                    if active_games.insert(game_title.clone()) && !seen.contains(game_title) {
                        let profile = KNOWN_GAME_EXECUTABLES
                            .iter()
                            .find(|(g, _, _)| *g == game_title)
                            .map(|(_, p, _)| (*p).to_string())
                            .unwrap_or_else(|| config.profile.clone());
                        let exe_path = if !proc.cmdline.trim().is_empty() {
                            Some(proc.cmdline.clone())
                        } else {
                            Some(proc.name.clone())
                        };
                        newly_detected.push(GameDetectedEvent::new(
                            game_title.clone(),
                            exe_path,
                            profile,
                        ));
                    }
                }
            }
            *seen = active_games;
        }

        if !newly_detected.is_empty() {
            if let Some(handle) = self.app_handle.read().await.as_ref() {
                for ev in newly_detected {
                    if let Err(e) = handle.emit("game://detected", &ev) {
                        log::debug!("Emit game://detected without listeners: {e}");
                    }
                }
            }
        }
    }

    /// Starts the 5-second background game detection loop.
    pub fn start_background_loop(engine: Arc<Self>) -> tokio::task::JoinHandle<()> {
        let mut shutdown_rx = engine.shutdown_tx.subscribe();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(5));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

            loop {
                tokio::select! {
                    _ = shutdown_rx.recv() => {
                        log::info!("ProcessWatcherEngine background loop received shutdown signal");
                        break;
                    }
                    _ = ticker.tick() => {
                        engine.poll_and_emit_detections().await;
                    }
                }
            }
        })
    }

    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_allowlist_entries_categories_and_explicit() {
        let running = vec![
            RunningProcess {
                pid: 100,
                name: "discord".to_string(),
                cmdline: "/usr/bin/discord".to_string(),
                matched_game: None,
            },
            RunningProcess {
                pid: 200,
                name: "firefox".to_string(),
                cmdline: "/usr/bin/firefox".to_string(),
                matched_game: None,
            },
        ];

        let entries = vec![
            "Selected game".to_string(),
            "Voice chat".to_string(),
            "Game launcher".to_string(),
            "cs2.exe".to_string(),
        ];

        let resolved = resolve_allowlist_entries(&entries, &running);
        assert!(resolved.iter().any(|x| x.contains("discord")));
        assert!(resolved.iter().any(|x| x == "cs2.exe"));
        assert!(!resolved.iter().any(|x| x == "Selected game"));
        assert!(!resolved.iter().any(|x| x == "Game launcher"));

        let blocked = count_non_allowlisted_processes(&running, &resolved);
        assert_eq!(blocked, 1);
    }
}
