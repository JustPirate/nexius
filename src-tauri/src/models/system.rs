use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectedGame {
    pub name: String,
    pub exe_path: String,
    pub genre: String,
}
