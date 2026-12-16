//! What the service remembers between runs:
//! `~/.local/state/wallpapr/state.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One wallpaper's own particle speed and size; `None` uses the defaults.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperOptions {
    pub particle_speed: Option<f32>,
    pub particle_size: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Wallpapers set for one screen, by screen name; `None` means the
    /// screen was cleared and shows no wallpaper. Entries stay while a
    /// screen is unplugged so it gets its wallpaper back.
    pub screens: BTreeMap<String, Option<PathBuf>>,
    /// The wallpaper for every screen without its own entry.
    pub default: Option<PathBuf>,
    pub paused: bool,
    /// Per-wallpaper options, by wallpaper folder.
    pub options: BTreeMap<PathBuf, WallpaperOptions>,
}

impl State {
    /// Reads the state; a missing or broken file gives an empty state.
    pub fn load(path: &Path) -> State {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                tracing::warn!("{}: {e}; starting with no saved wallpapers", path.display());
                State::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::default(),
            Err(e) => {
                tracing::warn!("{}: {e}; starting with no saved wallpapers", path.display());
                State::default()
            }
        }
    }

    /// Writes the state through a temporary file and a rename.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    pub fn wallpaper_for(&self, screen: &str) -> Option<&Path> {
        match self.screens.get(screen) {
            Some(own) => own.as_deref(),
            None => self.default.as_deref(),
        }
    }

    /// Sets one screen's wallpaper, or with `None` every screen's.
    pub fn set(&mut self, screen: Option<&str>, wallpaper: PathBuf) {
        match screen {
            Some(s) => {
                self.screens.insert(s.to_string(), Some(wallpaper));
            }
            None => {
                self.screens.clear();
                self.default = Some(wallpaper);
            }
        }
    }

    /// Clears one screen, which then shows no wallpaper until it is set
    /// again, or with `None` every screen.
    pub fn clear(&mut self, screen: Option<&str>) {
        match screen {
            Some(s) => {
                self.screens.insert(s.to_string(), None);
            }
            None => {
                self.screens.clear();
                self.default = None;
            }
        }
    }
}
