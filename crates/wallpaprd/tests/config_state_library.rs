use std::fs;
use std::path::{Path, PathBuf};

use wallpapr_testdata::{require, wallpaper};
use wallpaprd::config::{Config, GpuChoice, resolve_assets};
use wallpaprd::library::{resolve, scan};
use wallpaprd::state::State;

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn defaults_when_missing() {
    let dir = tempfile::tempdir().unwrap();
    let (cfg, err) = Config::load(&dir.path().join("none.toml"), dir.path());
    assert_eq!(err, None);
    assert_eq!(cfg.fps, 30);
    assert_eq!(cfg.gpu, GpuChoice::Auto);
    assert!(cfg.pause.covered);
    assert_eq!(cfg.pause.covered_fraction, 0.95);
    assert_eq!(cfg.pause.battery_below, 0);
    assert_eq!(cfg.battery.fps, 15);
    assert_eq!(cfg.battery.render_scale, 0.75);
    assert_eq!(cfg.battery.max_particles, 1000);
    assert!(cfg.library.is_empty());
    assert_eq!(cfg.assets, None);
}

#[test]
fn typo_is_reported_and_defaults_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    write(&path, "fsp = 12\n");
    let (cfg, err) = Config::load(&path, dir.path());
    let err = err.expect("a typo is an error");
    assert!(err.contains("fsp"), "{err}");
    assert_eq!(cfg.fps, 30);
}

#[test]
fn values_clamped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    write(
        &path,
        "fps = 1000\ngpu = \"nvidia\"\n[pause]\ncovered_fraction = 0.1\nbattery_below = 250\n[battery]\nrender_scale = 3.0\nfps = 0\n",
    );
    let (cfg, err) = Config::load(&path, dir.path());
    assert_eq!(err, None);
    assert_eq!(cfg.fps, 144);
    assert_eq!(cfg.gpu, GpuChoice::Nvidia);
    assert_eq!(cfg.pause.covered_fraction, 0.5);
    assert_eq!(cfg.pause.battery_below, 100);
    assert_eq!(cfg.battery.render_scale, 1.0);
    assert_eq!(cfg.battery.fps, 1);
}

#[test]
fn tilde_expands() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    write(
        &path,
        "assets = \"~/we/assets\"\nlibrary = [\"~/walls\", \"/abs/walls\"]\n",
    );
    let (cfg, err) = Config::load(&path, Path::new("/home/someone"));
    assert_eq!(err, None);
    assert_eq!(cfg.assets, Some(PathBuf::from("/home/someone/we/assets")));
    assert_eq!(
        cfg.library,
        vec![
            PathBuf::from("/home/someone/walls"),
            PathBuf::from("/abs/walls")
        ]
    );
}

#[test]
fn assets_fallback_order() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let (mut cfg, _) = Config::load(&h.join("none.toml"), h);
    assert_eq!(resolve_assets(&cfg, h), None);
    let flatpak = h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/wallpaper_engine/assets");
    fs::create_dir_all(&flatpak).unwrap();
    assert_eq!(resolve_assets(&cfg, h), Some(flatpak.clone()));
    let local = h.join(".local/share/Steam/steamapps/common/wallpaper_engine/assets");
    fs::create_dir_all(&local).unwrap();
    assert_eq!(resolve_assets(&cfg, h), Some(local.clone()));
    let steam = h.join(".steam/steam/steamapps/common/wallpaper_engine/assets");
    fs::create_dir_all(&steam).unwrap();
    assert_eq!(resolve_assets(&cfg, h), Some(steam.clone()));
    let mine = h.join("mine");
    fs::create_dir_all(&mine).unwrap();
    cfg.assets = Some(mine.clone());
    assert_eq!(resolve_assets(&cfg, h), Some(mine));
    cfg.assets = Some(h.join("gone"));
    assert_eq!(resolve_assets(&cfg, h), Some(steam));
}

#[test]
fn state_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state/wallpapr/state.json");
    let mut s = State::default();
    s.set(Some("eDP-1"), PathBuf::from("/w/a"));
    s.set(Some("HDMI-A-2"), PathBuf::from("/w/b"));
    s.paused = true;
    s.save(&path).unwrap();
    assert_eq!(State::load(&path), s);
}

#[test]
fn set_all_clears_screens() {
    let mut s = State::default();
    s.set(Some("eDP-1"), PathBuf::from("/w/a"));
    s.set(None, PathBuf::from("/w/all"));
    assert!(s.screens.is_empty());
    assert_eq!(s.wallpaper_for("eDP-1"), Some(Path::new("/w/all")));
    assert_eq!(s.wallpaper_for("DP-9"), Some(Path::new("/w/all")));
    s.set(Some("eDP-1"), PathBuf::from("/w/a"));
    assert_eq!(s.wallpaper_for("eDP-1"), Some(Path::new("/w/a")));
    s.clear(Some("eDP-1"));
    assert_eq!(
        s.wallpaper_for("eDP-1"),
        None,
        "a cleared screen shows nothing"
    );
    assert_eq!(s.wallpaper_for("DP-9"), Some(Path::new("/w/all")));
    s.clear(None);
    assert_eq!(s.wallpaper_for("eDP-1"), None);
    assert!(s.screens.is_empty());
}

#[test]
fn absent_screen_keeps_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let mut s = State::default();
    s.set(Some("HDMI-A-2"), PathBuf::from("/w/b"));
    s.save(&path).unwrap();
    // The screen was unplugged and the daemon restarted: the entry stays.
    let back = State::load(&path);
    assert_eq!(back.wallpaper_for("HDMI-A-2"), Some(Path::new("/w/b")));
}

#[test]
fn corrupt_state_starts_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    write(&path, "{ not json");
    assert_eq!(State::load(&path), State::default());
    assert_eq!(
        State::load(&dir.path().join("missing.json")),
        State::default()
    );
}

fn project(dir: &Path, json: &str) {
    write(&dir.join("project.json"), json);
}

#[test]
fn scan_marks_kinds() {
    let lib = tempfile::tempdir().unwrap();
    let l = lib.path();
    project(
        &l.join("vid"),
        r#"{"title":"A Video","type":"video","file":"a.mp4"}"#,
    );
    project(
        &l.join("app"),
        r#"{"title":"Sheep","type":"application","file":"sheep.exe"}"#,
    );
    project(
        &l.join("web"),
        r#"{"title":"Page","type":"web","file":"index.html"}"#,
    );
    project(
        &l.join("old"),
        r#"{"title":"Old Scene","file":"scene.json"}"#,
    );
    project(
        &l.join("odd"),
        r#"{"title":"Odd","type":"preset","file":"x.bin"}"#,
    );
    fs::create_dir_all(l.join("empty")).unwrap();
    let entries = scan(&[l.to_path_buf()]);
    let get = |n: &str| entries.iter().find(|e| e.name == n).unwrap().clone();
    assert_eq!(entries.len(), 5, "{entries:?}");
    let old = get("old");
    assert!(old.playable && old.kind == "scene" && old.title == "Old Scene");
    assert_eq!(
        get("vid").reason.as_deref(),
        Some("video wallpapers come in phase 3")
    );
    assert_eq!(
        get("web").reason.as_deref(),
        Some("web wallpapers come in phase 6")
    );
    assert_eq!(
        get("app").reason.as_deref(),
        Some("application wallpapers are Windows programs and cannot play")
    );
    assert_eq!(
        get("odd").reason.as_deref(),
        Some("unknown wallpaper type: preset")
    );
    assert!(!get("vid").playable);
}

#[test]
fn resolve_by_name_title_path() {
    let gtr = require!(wallpaper("gtr"));
    let lib = gtr.parent().unwrap().to_path_buf();
    let entries = scan(&[lib]);
    assert_eq!(resolve("gtr", &entries).unwrap(), gtr);
    assert_eq!(resolve("nissan gt-r35", &entries).unwrap(), gtr);
    assert_eq!(resolve("GT-R35", &entries).unwrap(), gtr);
    assert_eq!(resolve(gtr.to_str().unwrap(), &entries).unwrap(), gtr);
    assert!(resolve("no such wallpaper here", &entries).is_err());
}

#[test]
fn resolve_ambiguous_lists_matches() {
    let lib = tempfile::tempdir().unwrap();
    let l = lib.path();
    project(
        &l.join("one"),
        r#"{"title":"Night City","type":"scene","file":"scene.json"}"#,
    );
    project(
        &l.join("two"),
        r#"{"title":"Night Forest","type":"scene","file":"scene.json"}"#,
    );
    let entries = scan(&[l.to_path_buf()]);
    let err = resolve("night", &entries).unwrap_err();
    assert!(
        err.contains("Night City") && err.contains("Night Forest"),
        "{err}"
    );
    assert_eq!(resolve("night city", &entries).unwrap(), l.join("one"));
}

#[test]
fn resolve_rejects_unsupported() {
    let lib = tempfile::tempdir().unwrap();
    let l = lib.path();
    project(
        &l.join("sheep"),
        r#"{"title":"Sheep","type":"application","file":"sheep.exe"}"#,
    );
    let entries = scan(&[l.to_path_buf()]);
    let err = resolve("sheep", &entries).unwrap_err();
    assert!(err.contains("Windows programs"), "{err}");
    let err = resolve(l.join("sheep").to_str().unwrap(), &entries).unwrap_err();
    assert!(err.contains("Windows programs"), "{err}");
    let err = resolve(l.join("deleted").to_str().unwrap(), &entries).unwrap_err();
    assert!(err.contains("deleted"), "{err}");
}

#[test]
fn clear_one_screen_after_set_all() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let mut s = State::default();
    s.set(None, PathBuf::from("/w/gtr"));
    s.clear(Some("HDMI-A-2"));
    assert_eq!(s.wallpaper_for("HDMI-A-2"), None);
    assert_eq!(s.wallpaper_for("eDP-1"), Some(Path::new("/w/gtr")));
    s.save(&path).unwrap();
    assert_eq!(State::load(&path).wallpaper_for("HDMI-A-2"), None);
    // Setting every screen again brings the cleared screen back.
    s.set(None, PathBuf::from("/w/beach"));
    assert_eq!(s.wallpaper_for("HDMI-A-2"), Some(Path::new("/w/beach")));
}

#[test]
fn particle_speed_setting() {
    let dir = tempfile::tempdir().unwrap();
    let (cfg, _) = Config::load(&dir.path().join("none.toml"), dir.path());
    assert_eq!(cfg.particle_speed, 1.0);
    let path = dir.path().join("config.toml");
    write(&path, "particle_speed = 0.2\n");
    assert_eq!(Config::load(&path, dir.path()).0.particle_speed, 0.2);
    write(&path, "particle_speed = 0\n");
    assert_eq!(Config::load(&path, dir.path()).0.particle_speed, 0.05);
    write(&path, "particle_speed = 100\n");
    assert_eq!(Config::load(&path, dir.path()).0.particle_speed, 4.0);
}

#[test]
fn particle_size_setting() {
    let dir = tempfile::tempdir().unwrap();
    let (cfg, _) = Config::load(&dir.path().join("none.toml"), dir.path());
    assert_eq!(cfg.particle_size, 1.0);
    let path = dir.path().join("config.toml");
    write(&path, "particle_size = 0.6\n");
    assert_eq!(Config::load(&path, dir.path()).0.particle_size, 0.6);
    write(&path, "particle_size = 0\n");
    assert_eq!(Config::load(&path, dir.path()).0.particle_size, 0.1);
    write(&path, "particle_size = 9\n");
    assert_eq!(Config::load(&path, dir.path()).0.particle_size, 4.0);
}

#[test]
fn nan_settings_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    write(
        &path,
        "particle_speed = nan\nparticle_size = nan\n[pause]\ncovered_fraction = nan\n[battery]\nrender_scale = nan\n",
    );
    let (cfg, err) = Config::load(&path, dir.path());
    assert_eq!(err, None);
    assert_eq!(cfg.particle_speed, 1.0);
    assert_eq!(cfg.particle_size, 1.0);
    assert_eq!(cfg.pause.covered_fraction, 0.95);
    assert_eq!(cfg.battery.render_scale, 0.75);
}
