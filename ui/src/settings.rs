//! Preferences shared by the window and the tray process, in one JSON file.

use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    /// Closing the window leaves the tray icon running.
    pub close_to_tray: bool,
    /// Apply the profile in use again when the camera is connected.
    pub auto_restore: bool,
    /// The profile last applied or saved.
    pub active_profile: Option<String>,
    /// Start at login as granted by the desktop. Used only inside Flatpak,
    /// where the autostart entry is out of reach; elsewhere the entry tells.
    pub start_at_login: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            close_to_tray: true,
            auto_restore: true,
            active_profile: None,
            start_at_login: false,
        }
    }
}

/// `$XDG_CONFIG_HOME`, falling back to `~/.config`.
fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Where this application keeps its files.
pub fn directory() -> PathBuf {
    config_home().join("anker-c200")
}

fn file() -> PathBuf {
    directory().join("settings.json")
}

/// Reads the settings; a missing or damaged file gives the defaults.
pub fn load() -> Settings {
    fs::read_to_string(file())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let failed = |error| format!("Cannot save the settings: {error}");
    fs::create_dir_all(directory()).map_err(failed)?;
    let text = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
    let temporary = directory().join(".settings.tmp");
    fs::write(&temporary, text + "\n").map_err(failed)?;
    fs::rename(&temporary, file()).map_err(failed)
}

/// When the file was last written, to notice changes made by the other process.
pub fn modified() -> Option<SystemTime> {
    fs::metadata(file()).and_then(|metadata| metadata.modified()).ok()
}

fn autostart_file() -> PathBuf {
    config_home().join("autostart").join("anker-c200-ui.desktop")
}

pub fn starts_at_login() -> bool {
    if crate::flatpak::app_id().is_some() {
        return load().start_at_login;
    }
    autostart_file().is_file()
}

/// Adds or removes the desktop entry that starts the tray icon at login.
/// Not for Flatpak: there `flatpak::request_autostart` asks the desktop.
pub fn set_start_at_login(enabled: bool) -> Result<(), String> {
    let path = autostart_file();
    let failed = |error| format!("Cannot change the login setting: {error}");
    if !enabled {
        return match fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(failed(error)),
            _ => Ok(()),
        };
    }

    // Inside an AppImage the running program is a temporary mount; the
    // file to start is the AppImage itself.
    let program = match std::env::var_os("APPIMAGE") {
        Some(appimage) => PathBuf::from(appimage),
        None => std::env::current_exe().map_err(failed)?,
    };
    let entry = autostart_entry(&program.to_string_lossy());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    fs::write(&path, entry).map_err(failed)
}

fn autostart_entry(program: &str) -> String {
    // Quoted as the desktop entry specification asks for paths with spaces.
    let quoted = program.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Anker PowerConf C200\n\
         Comment=Camera controls in the system tray\n\
         Exec=\"{quoted}\" --hidden\n\
         Icon=camera-web\n\
         Terminal=false\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_their_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(settings.theme, Theme::Dark);
        assert!(settings.close_to_tray && settings.auto_restore);
        assert_eq!(settings.active_profile, None);
    }

    #[test]
    fn survives_a_round_trip() {
        let settings = Settings {
            theme: Theme::Light,
            close_to_tray: false,
            auto_restore: false,
            active_profile: Some("Desk".into()),
            start_at_login: true,
        };
        let text = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn autostart_entry_starts_hidden() {
        let entry = autostart_entry("/opt/my apps/anker-c200-ui");
        assert!(entry.contains("Exec=\"/opt/my apps/anker-c200-ui\" --hidden\n"));
    }
}
