//! The window's size and whether it was maximized, kept between runs.

use std::path::{Path, PathBuf};

/// Size used when nothing was saved: fits a 1080p screen with a panel.
pub const DEFAULT: WindowState = WindowState {
    width: 1200,
    height: 820,
    maximized: false,
};
const MIN: (i32, i32) = (760, 520);
const MAX: i32 = 16384;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowState {
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

/// `$XDG_STATE_HOME/wallpapr/window.json`, or under `~/.local/state`.
pub fn path() -> Option<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = var("XDG_STATE_HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| var("HOME").map(|h| h.join(".local/state")))?;
    Some(base.join("wallpapr/window.json"))
}

/// The saved state, or [`DEFAULT`] when there is none or it is unreadable.
pub fn load(path: &Path) -> WindowState {
    let Ok(text) = std::fs::read_to_string(path) else {
        return DEFAULT;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return DEFAULT;
    };
    let num = |k: &str, d: i32| v.get(k).and_then(|x| x.as_i64()).unwrap_or(d as i64);
    let clamp = |n: i64, lo: i32| n.clamp(lo as i64, MAX as i64) as i32;
    WindowState {
        width: clamp(num("width", DEFAULT.width), MIN.0),
        height: clamp(num("height", DEFAULT.height), MIN.1),
        maximized: v
            .get("maximized")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
    }
}

/// Saves the state, creating the folder; failures only cost the size.
pub fn save(path: &Path, s: WindowState) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let v = serde_json::json!({
        "width": s.width,
        "height": s.height,
        "maximized": s.maximized,
    });
    std::fs::write(path, format!("{v:#}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("wallpapr-winstate-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("wallpapr/window.json")
    }

    #[test]
    fn saved_state_comes_back() {
        let p = tmp("round");
        let s = WindowState {
            width: 1400,
            height: 900,
            maximized: true,
        };
        save(&p, s).unwrap();
        assert_eq!(load(&p), s);
    }

    #[test]
    fn missing_or_broken_files_give_the_default() {
        let p = tmp("broken");
        assert_eq!(load(&p), DEFAULT);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "not json").unwrap();
        assert_eq!(load(&p), DEFAULT);
    }

    #[test]
    fn absurd_sizes_are_clamped() {
        let p = tmp("clamp");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, r#"{"width": 10, "height": -5, "maximized": false}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.width, s.height), MIN);
        std::fs::write(&p, r#"{"width": 99999999, "height": 700}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.width, s.height, s.maximized), (MAX, 700, false));
    }

    // The default fits a 1080p screen with a panel and is tall enough for
    // the details panel; checked when the crate builds.
    const _: () = assert!(DEFAULT.width <= 1920 && DEFAULT.height <= 1080 - 80);
    const _: () = assert!(DEFAULT.height >= 800);
}
