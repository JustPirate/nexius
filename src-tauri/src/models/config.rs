use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedProfile {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub name: String,
    pub version: String,
    pub game: String,
    #[serde(default)]
    pub target_executables: Vec<String>,
    pub recommended_objective: String,
    #[serde(default)]
    pub suggested_allowlist: Vec<String>,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    pub profile: String,
    pub optimizer_goal: String,
    pub auto_route: bool,
    pub preferred_network: String,
    pub timeout_minutes: u32,
    #[serde(default)]
    pub custom_games: Vec<String>,
    #[serde(default)]
    pub allowed_apps: Vec<String>,
    #[serde(default)]
    pub settings: HashMap<String, bool>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut settings = HashMap::new();
        settings.insert("autoDetect".to_string(), true);
        settings.insert("adaptiveProbes".to_string(), true);
        settings.insert("notifications".to_string(), true);

        Self {
            profile: "Competitive".to_string(),
            optimizer_goal: "latency".to_string(),
            auto_route: true,
            preferred_network: String::new(),
            timeout_minutes: 15,
            custom_games: Vec::new(),
            allowed_apps: vec![
                "Selected game".to_string(),
                "Game launcher".to_string(),
                "Voice chat".to_string(),
            ],
            settings,
        }
    }
}

/// Resolves the Nexus Net configuration directory:
/// `NEXUS_NET_CONFIG_DIR` -> `XDG_CONFIG_HOME/nexus-net` -> `$HOME/.config/nexus-net` (Linux)
/// or `%APPDATA%\nexus-net` (Windows).
pub fn resolve_config_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("NEXUS_NET_CONFIG_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let trimmed = appdata.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("nexus-net");
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let trimmed = profile.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join(".config").join("nexus-net");
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("nexus-net");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            let trimmed = home.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join(".config").join("nexus-net");
            }
        }
    }

    std::env::temp_dir().join("nexus-net")
}

pub fn resolve_config_path() -> PathBuf {
    resolve_config_dir().join("config.json")
}

pub fn resolve_profiles_dir() -> PathBuf {
    resolve_config_dir().join("profiles")
}

fn sanitize_profile_filename(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Profile name must not be empty".to_string());
    }
    let slug: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let slug = slug.trim_matches('_');
    if slug.is_empty() {
        return Err("Profile name contains no valid characters".to_string());
    }
    Ok(format!("{}.json", slug.to_lowercase()))
}

impl AppConfig {
    pub fn load_from_disk() -> Result<Self, String> {
        let path = resolve_config_path();
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read config '{}': {}", path.display(), e))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("Failed to parse config '{}': {}", path.display(), e))
    }

    pub fn save_to_disk(&self) -> Result<(), String> {
        let path = resolve_config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Failed to create config directory '{}': {}",
                    parent.display(),
                    e
                )
            })?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize AppConfig: {}", e))?;
        fs::write(&path, json)
            .map_err(|e| format!("Failed to write config '{}': {}", path.display(), e))
    }
}

impl SavedProfile {
    pub fn list_from_disk() -> Result<Vec<Self>, String> {
        let dir = resolve_profiles_dir();
        Self::list_from_disk_in_dir(&dir)
    }

    fn list_from_disk_in_dir(dir: &std::path::Path) -> Result<Vec<Self>, String> {
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let entries = fs::read_dir(dir).map_err(|e| {
            format!(
                "Failed to read profiles directory '{}': {}",
                dir.display(),
                e
            )
        })?;
        let mut profiles = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let raw = fs::read_to_string(&path)
                .map_err(|e| format!("Failed to read profile '{}': {}", path.display(), e))?;
            let profile: SavedProfile = serde_json::from_str(&raw)
                .map_err(|e| format!("Failed to parse profile '{}': {}", path.display(), e))?;
            profiles.push(profile);
        }
        profiles.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(profiles)
    }

    pub fn import_json(json_content: &str) -> Result<Self, String> {
        let dir = resolve_profiles_dir();
        Self::import_json_in_dir(&dir, json_content)
    }

    fn import_json_in_dir(dir: &std::path::Path, json_content: &str) -> Result<Self, String> {
        let profile: SavedProfile = serde_json::from_str(json_content)
            .map_err(|e| format!("Invalid profile JSON: {}", e))?;
        if profile.name.trim().is_empty() {
            return Err("Profile JSON must contain a non-empty 'name' field".to_string());
        }
        if profile.game.trim().is_empty() {
            return Err("Profile JSON must contain a non-empty 'game' field".to_string());
        }
        fs::create_dir_all(dir).map_err(|e| {
            format!(
                "Failed to create profiles directory '{}': {}",
                dir.display(),
                e
            )
        })?;

        let base_filename = sanitize_profile_filename(&profile.name)?;
        let direct_path = dir.join(&base_filename);

        // First check if an existing file already owns this exact profile.name
        let mut target_path: Option<PathBuf> = None;
        if direct_path.exists() {
            if let Ok(raw) = fs::read_to_string(&direct_path) {
                if let Ok(parsed) = serde_json::from_str::<SavedProfile>(&raw) {
                    if parsed.name == profile.name {
                        target_path = Some(direct_path.clone());
                    }
                }
            }
        }
        if target_path.is_none() {
            if let Ok(entries) = fs::read_dir(dir) {
                let mut json_paths: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
                    .collect();
                json_paths.sort();
                for existing in json_paths {
                    if let Ok(raw) = fs::read_to_string(&existing) {
                        if let Ok(parsed) = serde_json::from_str::<SavedProfile>(&raw) {
                            if parsed.name == profile.name {
                                target_path = Some(existing);
                                break;
                            }
                        }
                    }
                }
            }
        }

        // Otherwise pick the first non-colliding filename (<stem>.json, <stem>_2.json, ...)
        let path = match target_path {
            Some(existing) => existing,
            None => {
                if !direct_path.exists() {
                    direct_path
                } else {
                    let stem = base_filename
                        .strip_suffix(".json")
                        .unwrap_or(&base_filename);
                    let mut suffix = 2u32;
                    loop {
                        let candidate = dir.join(format!("{}_{}.json", stem, suffix));
                        if !candidate.exists() {
                            break candidate;
                        }
                        suffix = suffix.checked_add(1).ok_or_else(|| {
                            format!(
                                "Exhausted disambiguated filenames for profile '{}'",
                                profile.name
                            )
                        })?;
                    }
                }
            }
        };

        let serialized = serde_json::to_string_pretty(&profile)
            .map_err(|e| format!("Failed to serialize profile: {}", e))?;
        fs::write(&path, serialized)
            .map_err(|e| format!("Failed to write profile '{}': {}", path.display(), e))?;
        Ok(profile)
    }

    pub fn delete_by_name(name: &str) -> Result<(), String> {
        let dir = resolve_profiles_dir();
        Self::delete_by_name_in_dir(&dir, name)
    }

    fn delete_by_name_in_dir(dir: &std::path::Path, name: &str) -> Result<(), String> {
        if !dir.exists() {
            return Err(format!("Profile '{}' not found", name));
        }
        let expected_file = sanitize_profile_filename(name)?;
        let direct_path = dir.join(&expected_file);
        if direct_path.exists() {
            if let Ok(raw) = fs::read_to_string(&direct_path) {
                if let Ok(parsed) = serde_json::from_str::<SavedProfile>(&raw) {
                    if parsed.name == name {
                        fs::remove_file(&direct_path)
                            .map_err(|e| format!("Failed to delete profile '{}': {}", name, e))?;
                        return Ok(());
                    }
                }
            }
        }

        // Fallback: scan directory to match by profile.name
        let entries =
            fs::read_dir(dir).map_err(|e| format!("Failed to scan profiles directory: {}", e))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(parsed) = serde_json::from_str::<SavedProfile>(&raw) {
                    if parsed.name == name {
                        fs::remove_file(&path)
                            .map_err(|e| format!("Failed to delete profile '{}': {}", name, e))?;
                        return Ok(());
                    }
                }
            }
        }
        Err(format!("Profile '{}' not found", name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_config_default_profile_is_competitive() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.profile, "Competitive");
    }

    #[test]
    fn test_saved_profile_delete_by_name_checks_parsed_name_on_collision() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "nexius_cfg_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let profiles_dir = tmp_dir.join("profiles");
        fs::create_dir_all(&profiles_dir).unwrap();

        let p1 = SavedProfile {
            schema: None,
            name: "Foo".to_string(),
            version: "1.0.0".to_string(),
            game: "Game A".to_string(),
            target_executables: vec!["a.exe".to_string()],
            recommended_objective: "latency".to_string(),
            suggested_allowlist: Vec::new(),
            author: "tester".to_string(),
            verified: false,
        };
        let p2 = SavedProfile {
            schema: None,
            name: "Foo!".to_string(),
            version: "1.0.0".to_string(),
            game: "Game B".to_string(),
            target_executables: vec!["b.exe".to_string()],
            recommended_objective: "latency".to_string(),
            suggested_allowlist: Vec::new(),
            author: "tester".to_string(),
            verified: false,
        };

        // Write Foo to foo.json and Foo! to foo_alt.json to simulate a sanitized filename collision
        let foo_path = profiles_dir.join("foo.json");
        let alt_path = profiles_dir.join("foo_alt.json");
        fs::write(&foo_path, serde_json::to_string_pretty(&p1).unwrap()).unwrap();
        fs::write(&alt_path, serde_json::to_string_pretty(&p2).unwrap()).unwrap();

        // Deleting "Foo!" must NOT delete foo.json (which holds "Foo"), and must delete foo_alt.json
        let res = SavedProfile::delete_by_name_in_dir(&profiles_dir, "Foo!");
        assert!(res.is_ok());
        assert!(foo_path.exists(), "Foo's file must remain intact");
        assert!(!alt_path.exists(), "Foo!'s file must be deleted");

        // Deleting "Foo?" (non-existent, collides on sanitized "foo.json") must fail, leaving foo.json intact
        let res_missing = SavedProfile::delete_by_name_in_dir(&profiles_dir, "Foo?");
        assert!(res_missing.is_err());
        assert!(foo_path.exists());

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_saved_profile_import_json_disambiguates_colliding_names_and_updates_self() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "nexius_cfg_import_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let profiles_dir = tmp_dir.join("profiles");

        let p_foo = SavedProfile {
            schema: None,
            name: "Foo".to_string(),
            version: "1.0.0".to_string(),
            game: "Game A".to_string(),
            target_executables: vec!["a.exe".to_string()],
            recommended_objective: "latency".to_string(),
            suggested_allowlist: Vec::new(),
            author: "tester".to_string(),
            verified: false,
        };
        let p_foo_bang = SavedProfile {
            schema: None,
            name: "Foo!".to_string(),
            version: "1.0.0".to_string(),
            game: "Game B".to_string(),
            target_executables: vec!["b.exe".to_string()],
            recommended_objective: "stability".to_string(),
            suggested_allowlist: Vec::new(),
            author: "tester".to_string(),
            verified: true,
        };

        SavedProfile::import_json_in_dir(&profiles_dir, &serde_json::to_string(&p_foo).unwrap())
            .unwrap();
        SavedProfile::import_json_in_dir(
            &profiles_dir,
            &serde_json::to_string(&p_foo_bang).unwrap(),
        )
        .unwrap();

        let listed = SavedProfile::list_from_disk_in_dir(&profiles_dir).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().any(|p| p.name == "Foo" && p.game == "Game A"));
        assert!(listed
            .iter()
            .any(|p| p.name == "Foo!" && p.game == "Game B"));
        assert!(profiles_dir.join("foo.json").exists());
        assert!(profiles_dir.join("foo_2.json").exists());

        // Re-importing "Foo!" with updated version must update its own file (foo_2.json) without touching "Foo"
        let mut p_foo_bang_v2 = p_foo_bang.clone();
        p_foo_bang_v2.version = "2.0.0".to_string();
        SavedProfile::import_json_in_dir(
            &profiles_dir,
            &serde_json::to_string(&p_foo_bang_v2).unwrap(),
        )
        .unwrap();

        let listed_after_update = SavedProfile::list_from_disk_in_dir(&profiles_dir).unwrap();
        assert_eq!(listed_after_update.len(), 2);
        assert!(listed_after_update
            .iter()
            .any(|p| p.name == "Foo" && p.version == "1.0.0"));
        assert!(listed_after_update
            .iter()
            .any(|p| p.name == "Foo!" && p.version == "2.0.0"));

        // Delete "Foo" only — "Foo!" must remain intact
        SavedProfile::delete_by_name_in_dir(&profiles_dir, "Foo").unwrap();
        let after_delete_foo = SavedProfile::list_from_disk_in_dir(&profiles_dir).unwrap();
        assert_eq!(after_delete_foo.len(), 1);
        assert_eq!(after_delete_foo[0].name, "Foo!");

        // Re-importing "Foo!" after "Foo" was deleted still updates foo_2.json cleanly (no duplicate)
        let mut p_foo_bang_v3 = p_foo_bang_v2;
        p_foo_bang_v3.version = "3.0.0".to_string();
        SavedProfile::import_json_in_dir(
            &profiles_dir,
            &serde_json::to_string(&p_foo_bang_v3).unwrap(),
        )
        .unwrap();
        let after_reimport = SavedProfile::list_from_disk_in_dir(&profiles_dir).unwrap();
        assert_eq!(after_reimport.len(), 1);
        assert_eq!(after_reimport[0].version, "3.0.0");

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
