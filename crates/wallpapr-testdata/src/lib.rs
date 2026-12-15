//! Test data helpers for Wallpapr's tests. Paths come from environment
//! variables set in the gitignored `.cargo/config.toml`; tests skip when they
//! are unset.

use std::path::PathBuf;

/// The five scenes phase 1 must render.
pub const PHASE1: [&str; 5] = ["gtr", "itachi_old", "beach", "deep_space", "eagleflag"];

/// The eight scenes phase 2 adds: everything anima draws.
pub const PHASE2: [&str; 8] = [
    "itachi_fuji",
    "dino_run",
    "razer_bedroom",
    "razer_vortex",
    "shimmering_particles",
    "retro",
    "demon_core",
    "neon_sunset",
];

/// The six full 3D scenes left for phase 5.
pub const PHASE5: [&str; 6] = [
    "arsenal",
    "dna_fragment",
    "fantasticcar",
    "ricepod",
    "audiophile",
    "techno",
];

fn from_env(var: &str) -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os(var)?);
    p.exists().then_some(p)
}

/// The Wallpaper Engine assets folder (`WALLPAPR_ASSETS`), if it exists.
pub fn assets() -> Option<PathBuf> {
    from_env("WALLPAPR_ASSETS")
}

/// A test wallpaper folder by short name under `WALLPAPR_TESTDATA`.
pub fn wallpaper(name: &str) -> Option<PathBuf> {
    let p = from_env("WALLPAPR_TESTDATA")?.join(name);
    p.exists().then_some(p)
}

/// The reference render folder (`WALLPAPR_REFS`), if it exists.
pub fn refs() -> Option<PathBuf> {
    from_env("WALLPAPR_REFS")
}

/// Unwraps an `Option`, or prints `skipped: <expr> not available` and
/// returns from the calling test.
#[macro_export]
macro_rules! require {
    ($e:expr) => {
        match $e {
            Some(v) => v,
            None => {
                println!("skipped: {} not available", stringify!($e));
                return;
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wallpaper_lookup() {
        if std::env::var_os("WALLPAPR_TESTDATA").is_none() {
            println!("skipped: WALLPAPR_TESTDATA not set");
            return;
        }
        assert!(wallpaper("gtr").unwrap().join("project.json").is_file());
        assert!(wallpaper("no_such_name").is_none());
    }
}
