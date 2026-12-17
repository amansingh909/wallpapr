use std::fs;
use std::path::{Path, PathBuf};

use wallpapr_ipc::{Action, BatteryAction, Gpu, Settings};
use wallpapr_testdata::{require, wallpaper};
use wallpaprd::config::{load as load_config, resolve_assets, save as save_config};
use wallpaprd::library::{resolve, scan};
use wallpaprd::state::State;

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn defaults_match_the_design() {
    let dir = tempfile::tempdir().unwrap();
    let (cfg, err) = load_config(&dir.path().join("none.toml"), dir.path());
    assert_eq!(err, None);
    assert_eq!(cfg, Settings::default());
    assert_eq!(cfg.fps, 30);
    assert_eq!(cfg.render_scale, 1.0);
    assert!(cfg.particles);
    assert_eq!((cfg.particle_speed, cfg.particle_size), (1.0, 1.0));
    assert_eq!(cfg.gpu, Gpu::Integrated);
    assert_eq!(cfg.fullscreen, Action::Pause);
    assert_eq!(cfg.maximized, Action::Pause);
    assert_eq!(cfg.covered, Action::Pause);
    assert_eq!(cfg.covered_fraction, 0.95);
    assert_eq!(cfg.focused, Action::Run);
    assert_eq!(cfg.unused_screen, Action::Run);
    assert_eq!(cfg.on_battery, BatteryAction::Saver);
    assert_eq!(cfg.battery_below, 20);
    assert_eq!(
        (
            cfg.saver.fps,
            cfg.saver.render_scale,
            cfg.saver.max_particles
        ),
        (15, 0.75, 1000)
    );
    assert!(!cfg.start_at_login);
    assert!(cfg.library.is_empty());
    assert_eq!(cfg.assets, None);
}

#[test]
fn settings_round_trip_toml() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wallpapr/config.toml");
    let s = Settings {
        fps: 60,
        particle_speed: 0.2,
        fullscreen: Action::Stop,
        on_battery: BatteryAction::Pause,
        library: vec![PathBuf::from("/w/one")],
        ..Settings::default()
    };
    save_config(&path, &s).unwrap();
    let (back, err) = load_config(&path, dir.path());
    assert_eq!(err, None);
    assert_eq!(back, s);
}

#[test]
fn typo_is_reported_and_defaults_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    write(&path, "fsp = 12\n");
    let (cfg, err) = load_config(&path, dir.path());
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
        "fps = 1000\ngpu = \"nvidia\"\ncovered_fraction = 0.1\nbattery_below = 250\n[saver]\nrender_scale = 3.0\nfps = 0\n",
    );
    let (cfg, err) = load_config(&path, dir.path());
    assert_eq!(err, None);
    assert_eq!(cfg.fps, 144);
    assert_eq!(cfg.gpu, Gpu::Nvidia);
    assert_eq!(cfg.covered_fraction, 0.5);
    assert_eq!(cfg.battery_below, 100);
    assert_eq!(cfg.saver.render_scale, 1.0);
    assert_eq!(cfg.saver.fps, 1);
}

#[test]
fn tilde_expands() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    write(
        &path,
        "assets = \"~/we/assets\"\nlibrary = [\"~/walls\", \"/abs/walls\"]\n",
    );
    let (cfg, err) = load_config(&path, Path::new("/home/someone"));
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
    let (mut cfg, _) = load_config(&h.join("none.toml"), h);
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
        Some("video wallpapers are not supported yet")
    );
    assert_eq!(
        get("web").reason.as_deref(),
        Some("web wallpapers are not supported yet")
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
    let (cfg, _) = load_config(&dir.path().join("none.toml"), dir.path());
    assert_eq!(cfg.particle_speed, 1.0);
    let path = dir.path().join("config.toml");
    write(&path, "particle_speed = 0.2\n");
    assert_eq!(load_config(&path, dir.path()).0.particle_speed, 0.2);
    write(&path, "particle_speed = 0\n");
    assert_eq!(load_config(&path, dir.path()).0.particle_speed, 0.05);
    write(&path, "particle_speed = 100\n");
    assert_eq!(load_config(&path, dir.path()).0.particle_speed, 4.0);
}

#[test]
fn particle_size_setting() {
    let dir = tempfile::tempdir().unwrap();
    let (cfg, _) = load_config(&dir.path().join("none.toml"), dir.path());
    assert_eq!(cfg.particle_size, 1.0);
    let path = dir.path().join("config.toml");
    write(&path, "particle_size = 0.6\n");
    assert_eq!(load_config(&path, dir.path()).0.particle_size, 0.6);
    write(&path, "particle_size = 0\n");
    assert_eq!(load_config(&path, dir.path()).0.particle_size, 0.1);
    write(&path, "particle_size = 9\n");
    assert_eq!(load_config(&path, dir.path()).0.particle_size, 4.0);
}

#[test]
fn nan_settings_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    write(
        &path,
        "particle_speed = nan\nparticle_size = nan\ncovered_fraction = nan\nrender_scale = nan\n[saver]\nrender_scale = nan\n",
    );
    let (cfg, err) = load_config(&path, dir.path());
    assert_eq!(err, None);
    assert_eq!(cfg.particle_speed, 1.0);
    assert_eq!(cfg.particle_size, 1.0);
    assert_eq!(cfg.covered_fraction, 0.95);
    assert_eq!(cfg.render_scale, 1.0);
    assert_eq!(cfg.saver.render_scale, 0.75);
}

#[test]
fn steam_workshop_and_samples_are_found_once() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let steam = home.join(".local/share/Steam/steamapps");
    let workshop = steam.join("workshop/content/431960");
    let assets = steam.join("common/wallpaper_engine/assets");
    let samples = steam.join("common/wallpaper_engine/projects/defaultprojects");
    for d in [&workshop, &assets, &samples] {
        std::fs::create_dir_all(d).unwrap();
    }
    // Steam's usual ~/.steam/steam link to the same install.
    std::fs::create_dir_all(home.join(".steam")).unwrap();
    std::os::unix::fs::symlink(home.join(".local/share/Steam"), home.join(".steam/steam")).unwrap();
    let found = wallpaprd::library::steam_folders(home, Some(&assets));
    assert_eq!(
        found,
        vec![
            workshop.canonicalize().unwrap(),
            samples.canonicalize().unwrap()
        ]
    );
    assert!(wallpaprd::library::steam_folders(&home.join("nobody"), None).is_empty());
}

#[test]
fn found_folders_join_the_library_once() {
    let data = Path::new("/d");
    let a = PathBuf::from("/a");
    let b = PathBuf::from("/b");
    assert_eq!(
        wallpaprd::library::library_folders(
            std::slice::from_ref(&a),
            data,
            &[],
            &[a.clone(), b.clone()]
        ),
        vec![
            a,
            data.join("wallpapr/library"),
            data.join("wallpapr/scenes"),
            b
        ]
    );
}

#[test]
fn data_dir_scenes_come_after_the_users_own() {
    let data = Path::new("/home/me/.local/share");
    let dirs = [
        PathBuf::from("/usr/local/share"),
        PathBuf::from("/usr/share"),
        data.to_path_buf(),
    ];
    let mine = PathBuf::from("/pics");
    assert_eq!(
        wallpaprd::library::library_folders(std::slice::from_ref(&mine), data, &dirs, &[]),
        vec![
            mine,
            data.join("wallpapr/library"),
            data.join("wallpapr/scenes"),
            PathBuf::from("/usr/local/share/wallpapr/scenes"),
            PathBuf::from("/usr/share/wallpapr/scenes"),
        ],
        "the data home appears once, first"
    );
}

#[test]
fn previews_stay_inside_the_wallpaper() {
    let lib = tempfile::tempdir().unwrap();
    std::fs::write(lib.path().join("secret.png"), b"x").unwrap();
    let make = |name: &str, preview: &str| {
        let d = lib.path().join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("preview.jpg"), b"x").unwrap();
        std::fs::write(
            d.join("project.json"),
            format!(
                r#"{{"title":"{name}","type":"scene","file":"scene.json","preview":"{preview}"}}"#
            ),
        )
        .unwrap();
        d
    };
    let good = make("good", "preview.jpg");
    make("up", "../secret.png");
    make(
        "absolute",
        &lib.path().join("secret.png").display().to_string(),
    );
    let linked = make("linked", "link.png");
    std::os::unix::fs::symlink(lib.path().join("secret.png"), linked.join("link.png")).unwrap();
    let entries = scan(&[lib.path().to_path_buf()]);
    let preview = |n: &str| {
        entries
            .iter()
            .find(|e| e.name == n)
            .unwrap()
            .preview
            .clone()
    };
    assert_eq!(preview("good"), Some(good.join("preview.jpg")));
    assert_eq!(preview("up"), None);
    assert_eq!(preview("absolute"), None);
    assert_eq!(preview("linked"), None);
}

#[test]
fn a_folder_added_through_a_link_is_not_listed_twice() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("Steam/steamapps/workshop/content/431960");
    std::fs::create_dir_all(&real).unwrap();
    std::os::unix::fs::symlink(dir.path().join("Steam"), dir.path().join("steam-link")).unwrap();
    let configured = dir
        .path()
        .join("steam-link/steamapps/workshop/content/431960");
    let data = dir.path().join("data");
    let folders = wallpaprd::library::library_folders(
        std::slice::from_ref(&configured),
        &data,
        &[],
        &[real.canonicalize().unwrap()],
    );
    assert_eq!(
        folders,
        vec![
            configured,
            data.join("wallpapr/library"),
            data.join("wallpapr/scenes")
        ]
    );
}
