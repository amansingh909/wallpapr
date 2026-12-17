//! Named presets of each wallpaper's values:
//! `~/.local/share/wallpapr/presets.json`, keyed by wallpaper folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wallpapr_ipc::Preset;

/// The longest preset name, in characters.
const MAX_NAME: usize = 64;
/// The most presets one wallpaper keeps.
const MAX_PRESETS: usize = 100;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Presets {
    pub by_wallpaper: BTreeMap<PathBuf, Vec<Preset>>,
}

/// A preset name trimmed, or why it cannot be used.
fn clean_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a preset needs a name".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!(
            "a preset name can be at most {MAX_NAME} characters"
        ));
    }
    Ok(name.to_string())
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.trim().to_lowercase()
}

impl Presets {
    /// Reads the presets. A missing file gives none. A file that cannot be
    /// read is moved to `presets.json.bak`, and the problem is returned so
    /// `status` can say so.
    pub fn load(path: &Path) -> (Presets, Option<String>) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (Presets::default(), None);
            }
            Err(e) => return (Presets::default(), Some(set_aside(path, &e.to_string()))),
        };
        match serde_json::from_str(&text) {
            Ok(p) => (p, None),
            Err(e) => (Presets::default(), Some(set_aside(path, &e.to_string()))),
        }
    }

    /// Writes the presets through a temporary file and a rename.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    /// Saves a preset under its trimmed name, replacing (in its place) one
    /// whose name matches without regard to letter case.
    pub fn save_preset(&mut self, wallpaper: &Path, mut preset: Preset) -> Result<(), String> {
        preset.name = clean_name(&preset.name)?;
        let list = self
            .by_wallpaper
            .entry(wallpaper.to_path_buf())
            .or_default();
        match list.iter().position(|p| same(&p.name, &preset.name)) {
            Some(i) => list[i] = preset,
            None if list.len() >= MAX_PRESETS => {
                return Err(format!(
                    "a wallpaper can keep at most {MAX_PRESETS} presets"
                ));
            }
            None => list.push(preset),
        }
        Ok(())
    }

    pub fn delete(&mut self, wallpaper: &Path, name: &str) -> Result<(), String> {
        let list = self
            .by_wallpaper
            .get_mut(wallpaper)
            .ok_or_else(|| no_preset(name))?;
        let i = list
            .iter()
            .position(|p| same(&p.name, name))
            .ok_or_else(|| no_preset(name))?;
        list.remove(i);
        if list.is_empty() {
            self.by_wallpaper.remove(wallpaper);
        }
        Ok(())
    }

    /// Renames a preset; refused when another preset already has the name.
    pub fn rename(&mut self, wallpaper: &Path, from: &str, to: &str) -> Result<(), String> {
        let to = clean_name(to)?;
        let list = self
            .by_wallpaper
            .get_mut(wallpaper)
            .ok_or_else(|| no_preset(from))?;
        let i = list
            .iter()
            .position(|p| same(&p.name, from))
            .ok_or_else(|| no_preset(from))?;
        if list
            .iter()
            .enumerate()
            .any(|(j, p)| j != i && same(&p.name, &to))
        {
            return Err(format!("there is already a preset named {to}"));
        }
        list[i].name = to;
        Ok(())
    }
}

fn no_preset(name: &str) -> String {
    format!("there is no preset named {}", name.trim())
}

/// Moves a presets file that cannot be read out of the way; the message
/// says where it went.
fn set_aside(path: &Path, why: &str) -> String {
    let bak = path.with_extension("json.bak");
    let kept = match std::fs::rename(path, &bak) {
        Ok(()) => format!("it was kept as {}", bak.display()),
        Err(e) => format!("it could not be moved to {}: {e}", bak.display()),
    };
    let msg = format!(
        "{} could not be read ({why}), so no presets were loaded; {kept}",
        path.display()
    );
    tracing::warn!("{msg}");
    msg
}
