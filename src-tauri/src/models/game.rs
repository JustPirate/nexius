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
