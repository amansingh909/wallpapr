//! `~/.config/wallpapr/config.toml`: the [`Settings`] the app shows, as TOML.

use std::path::{Path, PathBuf};

use wallpapr_ipc::Settings;

/// `~` and `~/x` become the home folder and paths under it.
pub fn expand_home(s: &str, home: &Path) -> PathBuf {
    if s == "~" {
        home.to_path_buf()
    } else if let Some(rest) = s.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(s)
    }
}

fn expand(p: &Path, home: &Path) -> PathBuf {
    match p.to_str() {
        Some(s) => expand_home(s, home),
        None => p.to_path_buf(),
    }
}

/// Reads the settings. A missing file gives the defaults; a file that
/// cannot be read or parsed gives the defaults and the error. Values are
/// clamped, and `~` in paths is expanded.
pub fn load(path: &Path, home: &Path) -> (Settings, Option<String>) {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Settings::default(), None),
        Err(e) => {
            return (
                Settings::default(),
                Some(format!("{}: {e}", path.display())),
            );
        }
    };
    match toml::from_str::<Settings>(&text) {
        Ok(mut s) => {
            s.assets = s.assets.map(|a| expand(&a, home));
            s.library = s.library.iter().map(|l| expand(l, home)).collect();
            (s.validated(), None)
        }
        Err(e) => (
            Settings::default(),
            Some(format!("{}: {}", path.display(), e.to_string().trim_end())),
        ),
    }
}

/// Writes the settings through a temporary file and a rename.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = toml::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// The assets folder: the configured one if it exists, else the first
/// Steam install of Wallpaper Engine found.
pub fn resolve_assets(settings: &Settings, home: &Path) -> Option<PathBuf> {
    if let Some(a) = &settings.assets
        && a.is_dir()
    {
        return Some(a.clone());
    }
    const STEAM: [&str; 3] = [
        ".steam/steam/steamapps/common/wallpaper_engine/assets",
        ".local/share/Steam/steamapps/common/wallpaper_engine/assets",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/wallpaper_engine/assets",
    ];
    STEAM.iter().map(|p| home.join(p)).find(|p| p.is_dir())
}
