//! `~/.config/wallpapr/config.toml`.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Which GPU drivers EGL may load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuChoice {
    /// Mesa only: the GPU the compositor uses (Intel on the owner's laptop).
    Auto,
    /// Let the NVIDIA driver load too.
    Nvidia,
}

/// When a screen stops rendering.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PauseRules {
    /// Pause a screen that windows hide.
    pub covered: bool,
    /// How much of a screen must be hidden to count as covered.
    pub covered_fraction: f32,
    /// Pause on battery below this percent; 0 never pauses.
    pub battery_below: u8,
}

impl Default for PauseRules {
    fn default() -> PauseRules {
        PauseRules {
            covered: true,
            covered_fraction: 0.95,
            battery_below: 0,
        }
    }
}

/// How wallpapers run on battery.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BatteryProfile {
    pub fps: u32,
    pub render_scale: f32,
    pub max_particles: u32,
}

impl Default for BatteryProfile {
    fn default() -> BatteryProfile {
        BatteryProfile {
            fps: 15,
            render_scale: 0.75,
            max_particles: 1000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawConfig {
    assets: Option<String>,
    library: Vec<String>,
    fps: u32,
    gpu: GpuChoice,
    particle_speed: f32,
    particle_size: f32,
    pause: PauseRules,
    battery: BatteryProfile,
}

impl Default for RawConfig {
    fn default() -> RawConfig {
        RawConfig {
            assets: None,
            library: Vec::new(),
            fps: 30,
            gpu: GpuChoice::Auto,
            particle_speed: 1.0,
            particle_size: 1.0,
            pause: PauseRules::default(),
            battery: BatteryProfile::default(),
        }
    }
}

/// The service's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Wallpaper Engine's assets folder.
    pub assets: Option<PathBuf>,
    /// Folders of wallpapers, besides the data folder's own library.
    pub library: Vec<PathBuf>,
    pub fps: u32,
    pub gpu: GpuChoice,
    /// How fast particles move: 1.0 is each scene's own speed.
    pub particle_speed: f32,
    /// How big particles are drawn: 1.0 is each scene's own size.
    pub particle_size: f32,
    pub pause: PauseRules,
    pub battery: BatteryProfile,
}

impl Default for Config {
    fn default() -> Config {
        Config::from_raw(RawConfig::default(), Path::new("/"))
    }
}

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

impl Config {
    fn from_raw(raw: RawConfig, home: &Path) -> Config {
        // TOML accepts nan and inf; clamp would keep nan, so fall back first.
        let fin = |v: f32, default: f32| if v.is_finite() { v } else { default };
        let mut pause = raw.pause;
        pause.covered_fraction = fin(pause.covered_fraction, 0.95).clamp(0.5, 1.0);
        pause.battery_below = pause.battery_below.min(100);
        let mut battery = raw.battery;
        battery.fps = battery.fps.clamp(1, 144);
        battery.render_scale = fin(battery.render_scale, 0.75).clamp(0.25, 1.0);
        Config {
            assets: raw.assets.map(|a| expand_home(&a, home)),
            library: raw.library.iter().map(|l| expand_home(l, home)).collect(),
            fps: raw.fps.clamp(1, 144),
            gpu: raw.gpu,
            particle_speed: fin(raw.particle_speed, 1.0).clamp(0.05, 4.0),
            particle_size: fin(raw.particle_size, 1.0).clamp(0.1, 4.0),
            pause,
            battery,
        }
    }

    /// Reads the config. A missing file gives the defaults; a file that
    /// cannot be read or parsed gives the defaults and the error.
    pub fn load(path: &Path, home: &Path) -> (Config, Option<String>) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (Config::from_raw(RawConfig::default(), home), None);
            }
            Err(e) => {
                return (
                    Config::from_raw(RawConfig::default(), home),
                    Some(format!("{}: {e}", path.display())),
                );
            }
        };
        match toml::from_str::<RawConfig>(&text) {
            Ok(raw) => (Config::from_raw(raw, home), None),
            Err(e) => (
                Config::from_raw(RawConfig::default(), home),
                Some(format!("{}: {}", path.display(), e.to_string().trim_end())),
            ),
        }
    }
}

/// The assets folder: the configured one if it exists, else the first
/// Steam install of Wallpaper Engine found.
pub fn resolve_assets(cfg: &Config, home: &Path) -> Option<PathBuf> {
    if let Some(a) = &cfg.assets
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
