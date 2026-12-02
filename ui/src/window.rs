//! The size of the window, remembered from one run to the next.
//!
//! It has a file of its own: only the window writes it, and often, while the
//! settings are shared with the tray process.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{settings, theme};

pub const MIN_SIZE: [f32; 2] = [theme::PANEL_WIDTH, 320.0];
/// The narrowest the video is allowed to be beside the controls.
const MIN_VIDEO_WIDTH: f32 = 320.0;
const MAX_SIZE: f32 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Geometry {
    pub height: f32,
    /// The width while the video is hidden.
    pub width: f32,
    /// The width while the video is shown.
    pub preview_width: f32,
    /// Whether the video was shown.
    pub preview: bool,
}

impl Default for Geometry {
    fn default() -> Self {
        Self {
            height: 760.0,
            width: theme::PANEL_WIDTH,
            preview_width: theme::PANEL_WIDTH + theme::PREVIEW_WIDTH,
            preview: false,
        }
    }
}

impl Geometry {
    /// The window size for the current state of the preview.
    pub fn size(&self) -> [f32; 2] {
        let width = if self.preview {
            self.preview_width
        } else {
            self.width
        };
        [width, self.height]
    }

    /// Replaces values no window could have, such as those of a damaged file.
    fn checked(self) -> Self {
        let fallback = Self::default();
        let within = |value: f32, min: f32, fallback: f32| {
            if value.is_finite() && (min..=MAX_SIZE).contains(&value) {
                value
            } else {
                fallback
            }
        };
        Self {
            height: within(self.height, MIN_SIZE[1], fallback.height),
            width: within(self.width, MIN_SIZE[0], fallback.width),
            preview_width: within(
                self.preview_width,
                MIN_SIZE[0] + MIN_VIDEO_WIDTH,
                fallback.preview_width,
            ),
            preview: self.preview,
        }
    }
}

fn file() -> PathBuf {
    settings::directory().join("window.json")
}

/// Reads the remembered size; a missing or damaged file gives the defaults.
pub fn load() -> Geometry {
    fs::read_to_string(file())
        .ok()
        .and_then(|text| serde_json::from_str::<Geometry>(&text).ok())
        .unwrap_or_default()
        .checked()
}

pub fn save(geometry: &Geometry) -> Result<(), String> {
    let failed = |error| format!("Cannot remember the window size: {error}");
    fs::create_dir_all(settings::directory()).map_err(failed)?;
    let text = serde_json::to_string_pretty(geometry).map_err(|error| error.to_string())?;
    let temporary = settings::directory().join(".window.tmp");
    fs::write(&temporary, text + "\n").map_err(failed)?;
    fs::rename(&temporary, file()).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_width_for_the_preview() {
        let mut geometry = Geometry {
            height: 700.0,
            width: 500.0,
            preview_width: 1400.0,
            preview: false,
        };
        assert_eq!(geometry.size(), [500.0, 700.0]);
        geometry.preview = true;
        assert_eq!(geometry.size(), [1400.0, 700.0]);
    }

    #[test]
    fn replaces_impossible_sizes() {
        let damaged: Geometry =
            serde_json::from_str(r#"{"height":-5,"width":1e9,"preview_width":100,"preview":true}"#).unwrap();
        let expected = Geometry {
            preview: true,
            ..Geometry::default()
        };
        assert_eq!(damaged.checked(), expected);

        let partial: Geometry = serde_json::from_str(r#"{"height":900}"#).unwrap();
        assert_eq!(partial.checked().height, 900.0);
        assert_eq!(partial.checked().width, theme::PANEL_WIDTH);
    }
}
