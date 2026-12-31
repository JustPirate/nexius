use serde::{Deserialize, Serialize};

/// Push event payload for `game://detected` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameDetectedEvent {
    pub game_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable_path: Option<String>,
    #[serde(default, alias = "profile")]
    pub profile_applied: String,
}

impl GameDetectedEvent {
    pub fn new(
        game_title: impl Into<String>,
        executable_path: Option<String>,
        profile_applied: impl Into<String>,
    ) -> Self {
        Self {
            game_title: game_title.into(),
            executable_path,
            profile_applied: profile_applied.into(),
        }
    }
}

/// Snapshot of a running OS process observed by `ProcessWatcher`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningProcess {
    pub pid: u32,
    pub name: String,
    pub cmdline: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_game: Option<String>,
}

/// Discovered game installed on the host system or configured manually.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledGame {
    pub id: String,
    pub name: String,
    pub abbr: String,
    pub genre: String,
    pub desc: String,
    pub profile: String,
    pub status: String,
    pub is_custom: bool,
    pub is_installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable_path: Option<String>,
}

/// A running gaming or launcher process detected on the operating system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedProcess {
    pub pid: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe_path: Option<String>,
    pub category: String, // "Game", "Launcher", "Anti-cheat", "Runtime"
    pub status: String,   // "ACTIVE", "KNOWN", "REVIEW"
}
