//! Pieces of carrying out the settings that need no desktop: load options
//! per wallpaper, which screens keep a render, saving settings, and the
//! login service file.

use std::path::Path;

use wallpapr_ipc::Settings;
use wallpapr_render::LoadOptions;

use crate::policy::Profile;
use crate::schedule::ScreenView;
use crate::state::WallpaperOptions;

/// The load options for one wallpaper: its own particle speed and size
/// over the settings' defaults, clamped like the settings, and the
/// profile's particle cap.
pub fn load_options_for(
    s: &Settings,
    profile: &Profile,
    own: Option<&WallpaperOptions>,
) -> LoadOptions {
    let own = clean_options(own.copied().unwrap_or_default());
    LoadOptions {
        max_particles: profile.max_particles,
        particle_speed: own.particle_speed.unwrap_or(s.particle_speed),
        particle_size: own.particle_size.unwrap_or(s.particle_size),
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

/// Clamps a wallpaper's own values like the settings; a value that is not
/// a number is dropped (the default applies).
pub fn clean_options(o: WallpaperOptions) -> WallpaperOptions {
    let f = |v: Option<f32>, lo: f32, hi: f32| v.filter(|x| x.is_finite()).map(|x| x.clamp(lo, hi));
    WallpaperOptions {
        particle_speed: f(o.particle_speed, 0.05, 4.0),
        particle_size: f(o.particle_size, 0.1, 4.0),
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

/// Fills each library entry's own particle speed and size from the saved
/// per-wallpaper options.
pub fn mark_options(
    entries: &mut [wallpapr_ipc::LibraryEntry],
    options: &std::collections::BTreeMap<std::path::PathBuf, WallpaperOptions>,
) {
    for e in entries {
        let o = options.get(&e.path).copied().unwrap_or_default();
        e.particle_speed = o.particle_speed;
        e.particle_size = o.particle_size;
    }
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
