//! Pieces of carrying out the settings that need no desktop: load options
//! per wallpaper, which screens keep a render, saving settings, and the
//! login service file.

use std::path::Path;

use wallpapr_ipc::Settings;
use wallpapr_render::LoadOptions;

use crate::policy::Profile;
use crate::schedule::ScreenView;
use crate::state::WallpaperValues;

/// The load options for one wallpaper: its own particle speed and size
/// over the settings' defaults, clamped like the settings, and the
/// profile's particle cap.
pub fn load_options_for(
    s: &Settings,
    profile: &Profile,
    own: Option<&WallpaperValues>,
) -> LoadOptions {
    let own = own.cloned().unwrap_or_default().clean_particles();
    LoadOptions {
        max_particles: profile.max_particles,
        particle_speed: own.particle_speed.unwrap_or(s.particle_speed),
        particle_size: own.particle_size.unwrap_or(s.particle_size),
        effect_sizes: own.effect_sizes,
        options: own.options,
    }
}

/// The screen views with stopped screens showing nothing, so a render is
/// kept only while some screen runs it.
pub fn running_views(views: Vec<ScreenView>, stopped: &dyn Fn(&str) -> bool) -> Vec<ScreenView> {
    views
        .into_iter()
        .map(|mut v| {
            if stopped(&v.name) {
                v.wallpaper = None;
            }
            v
        })
        .collect()
}

/// Validates and saves settings; returns what was saved. With
/// `keep_old`, the file there (one that failed to load) is first kept as
/// `<name>.bak`, so hand edits are not lost.
pub fn store_settings(path: &Path, asked: Settings, keep_old: bool) -> Result<Settings, String> {
    let s = asked.validated();
    if keep_old && path.is_file() {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".bak");
        std::fs::copy(path, &backup).map_err(|e| format!("keeping the old settings file: {e}"))?;
    }
    crate::config::save(path, &s).map_err(|e| format!("saving {}: {e}", path.display()))?;
    Ok(s)
}

/// The user service that starts `wallpaprd` with the desktop session.
pub fn unit_text(wallpaprd: &Path) -> String {
    format!(
        "[Unit]\n\
         Description=Wallpapr live wallpapers\n\
         PartOf=graphical-session.target\n\
         After=graphical-session.target\n\
         \n\
         [Service]\n\
         ExecStart={}\n\
         Restart=on-failure\n\
         RestartSec=3\n\
         \n\
         [Install]\n\
         WantedBy=graphical-session.target\n",
        wallpaprd.display()
    )
}

/// Turns starting at login on (writes the unit for `wallpaprd` and enables
/// it) or off (disables it), running `systemctl --user`.
pub fn set_start_at_login(on: bool, wallpaprd: &Path, config_home: &Path) -> Result<(), String> {
    let run = |args: &[&str]| -> Result<(), String> {
        let out = std::process::Command::new("systemctl")
            .arg("--user")
            .args(args)
            .output()
            .map_err(|e| format!("systemctl: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "systemctl --user {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    };
    set_start_at_login_with(on, wallpaprd, config_home, &run)
}

/// [`set_start_at_login`] with `systemctl` given as `run`. When enabling
/// fails, the unit file written for it is removed again, so it cannot
/// later make the app ask systemd to start a service it does not know.
pub fn set_start_at_login_with(
    on: bool,
    wallpaprd: &Path,
    config_home: &Path,
    run: &dyn Fn(&[&str]) -> Result<(), String>,
) -> Result<(), String> {
    let dir = config_home.join("systemd/user");
    let unit = dir.join("wallpaprd.service");
    if !on {
        return run(&["disable", "wallpaprd.service"]);
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::write(&unit, unit_text(wallpaprd)).map_err(|e| format!("{}: {e}", unit.display()))?;
    let enabled = run(&["daemon-reload"]).and_then(|()| run(&["enable", "wallpaprd.service"]));
    if enabled.is_err() {
        let _ = std::fs::remove_file(&unit);
    }
    enabled
}

/// Fills each library entry's `screens` from `(screen, wallpaper)` pairs.
pub fn mark_screens(
    entries: &mut [wallpapr_ipc::LibraryEntry],
    showing: &[(String, std::path::PathBuf)],
) {
    for e in entries {
        e.screens = showing
            .iter()
            .filter(|(_, w)| *w == e.path)
            .map(|(s, _)| s.clone())
            .collect();
    }
}

/// The screens to treat as stopped. A screen whose rules say stop stops at
/// once; a stopped screen whose rules say run again restarts only after
/// they have said so for `delay` (a placeholder's first overlap reports
/// take a moment, and until they come its windows look gone). `since`
/// keeps when each stopped screen's rules started saying run; an entry
/// stays until the screen leaves `before`, so asking again at the same
/// moment gives the same answer.
pub fn settle_stopped(
    rules: &std::collections::BTreeSet<String>,
    before: &std::collections::BTreeSet<String>,
    since: &mut std::collections::HashMap<String, std::time::Instant>,
    now: std::time::Instant,
    delay: std::time::Duration,
) -> std::collections::BTreeSet<String> {
    since.retain(|n, _| before.contains(n) && !rules.contains(n));
    let mut out = rules.clone();
    for n in before.difference(rules) {
        let t = *since.entry(n.clone()).or_insert(now);
        if now.duration_since(t) < delay {
            out.insert(n.clone());
        }
    }
    out
}

/// Fills each library entry's own values and presets from the saved ones.
pub fn mark_options(
    entries: &mut [wallpapr_ipc::LibraryEntry],
    options: &std::collections::BTreeMap<std::path::PathBuf, WallpaperValues>,
    presets: &std::collections::BTreeMap<std::path::PathBuf, Vec<wallpapr_ipc::Preset>>,
) {
    for e in entries {
        e.own = options.get(&e.path).cloned().unwrap_or_default();
        e.presets = presets.get(&e.path).cloned().unwrap_or_default();
    }
}

/// The longest text an option may hold.
const MAX_TEXT: usize = 1024;

/// One option value checked against its definition: the value to store, or
/// `None` to drop it (a wrong kind, a choice not in the list, or the
/// creator's own value).
fn clean_value(
    def: &wallpapr_formats::PropertyDef,
    v: &serde_json::Value,
) -> Option<serde_json::Value> {
    use crate::library::{color_text, default_json, tidy};
    use serde_json::json;
    use wallpapr_formats::PropertyType as K;
    let value = match def.kind {
        K::Bool => json!(v.as_bool()?),
        K::Slider => {
            let mut x = v.as_f64().filter(|x| x.is_finite())?;
            let lo = def.min.map(f64::from);
            if let Some(hi) = def.max {
                x = x.min(hi as f64);
            }
            if let Some(lo) = lo {
                x = x.max(lo);
            }
            if let Some(step) = def.step.map(f64::from).filter(|s| *s > 0.0) {
                let base = lo.unwrap_or(0.0);
                x = base + ((x - base) / step).round() * step;
            }
            json!(tidy(x, 6))
        }
        K::Color => {
            let parts: Vec<f64> = v
                .as_str()?
                .split_whitespace()
                .map(|p| p.parse::<f64>().ok().filter(|x| x.is_finite()))
                .collect::<Option<_>>()?;
            let [r, g, b] = parts[..] else { return None };
            json!(color_text([r, g, b]))
        }
        K::Combo => {
            let text = match v {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Number(n) => n.to_string(),
                serde_json::Value::Bool(b) => b.to_string(),
                _ => return None,
            };
            def.choices.iter().any(|c| c.value == text).then_some(())?;
            json!(text)
        }
        K::TextInput => {
            let s = v.as_str()?;
            (s.chars().count() <= MAX_TEXT).then_some(())?;
            json!(s)
        }
        _ => return None,
    };
    (value != default_json(&def.kind, &def.default_value)).then_some(value)
}

/// A wallpaper's values checked against its option definitions: unknown
/// keys, values of the wrong kind and values equal to the creator's are
/// dropped, numbers are clamped, and particle values are cleaned.
pub fn clean_values(
    defs: &std::collections::HashMap<String, wallpapr_formats::PropertyDef>,
    v: WallpaperValues,
) -> WallpaperValues {
    let mut v = v.clean_particles();
    v.options = std::mem::take(&mut v.options)
        .into_iter()
        .filter_map(|(k, val)| {
            let clean = clean_value(defs.get(&k)?, &val)?;
            Some((k, clean))
        })
        .collect();
    v
}

/// A wallpaper's load error as `wallpapr status` and the app show it. With
/// no Wallpaper Engine assets folder found, every scene fails on a missing
/// shader, so the real cause comes first.
pub fn explain_failure(err: String, assets_found: bool) -> String {
    if assets_found {
        err
    } else {
        format!(
            "Wallpaper Engine's assets folder was not found: install Wallpaper Engine \
             with Steam, or choose its assets folder in Settings ({err})"
        )
    }
}
