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
    path_from(var("XDG_STATE_HOME"), var("HOME"))
}

/// [`path`] from the two variables; a relative state folder is ignored,
/// as the XDG rules say.
pub fn path_from(state_home: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    let base = state_home
        .filter(|p| p.is_absolute())
        .or_else(|| home.map(|h| h.join(".local/state")))?;
    Some(base.join("wallpapr/window.json"))
}

/// Shrinks a saved size to fit the largest screen (`(width, height)` in
/// logical pixels), so a size saved on a big monitor still fits a laptop
/// screen on its own. With no screens known the size is kept.
pub fn fit(s: WindowState, screens: &[(i32, i32)]) -> WindowState {
    let Some(&(w, h)) = screens
        .iter()
        .max_by_key(|(w, h)| i64::from(*w) * i64::from(*h))
    else {
        return s;
    };
    WindowState {
        width: s.width.min(w),
        height: s.height.min(h),
        ..s
    }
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

    #[test]
    fn relative_state_home_is_ignored() {
        let home = Some(PathBuf::from("/home/u"));
        assert_eq!(
            path_from(Some("rel/state".into()), home.clone()),
            Some(PathBuf::from("/home/u/.local/state/wallpapr/window.json"))
        );
        assert_eq!(
            path_from(Some("/s".into()), home),
            Some(PathBuf::from("/s/wallpapr/window.json"))
        );
        assert_eq!(path_from(None, None), None);
    }

    #[test]
    fn saved_size_fits_the_largest_screen() {
        let big = WindowState {
            width: 2400,
            height: 1350,
            maximized: false,
        };
        let fitted = fit(big, &[(1920, 1080)]);
        assert_eq!((fitted.width, fitted.height), (1920, 1080));
        // With the big monitor back, the size is not shrunk.
        assert_eq!(fit(big, &[(1920, 1080), (2560, 1440)]), big);
        assert_eq!(fit(big, &[]), big);
    }
}
