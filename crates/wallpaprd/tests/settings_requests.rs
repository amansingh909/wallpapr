//! The service's settings, options, stop and login pieces, without a desktop.

use std::path::{Path, PathBuf};

use wallpapr_ipc::{Action, Request, Settings, parse_request};
use wallpapr_render::LoadOptions;
use wallpaprd::policy::Profile;
use wallpaprd::rules::{load_options_for, running_views, store_settings, unit_text};
use wallpaprd::schedule::{ScreenView, group};
use wallpaprd::state::{State, WallpaperValues};

#[test]
fn set_settings_rejects_unknown() {
    let bad = r#"{"cmd":"set_settings","settings":{"fsp":12}}"#;
    assert!(parse_request(bad).is_err());
    let good = serde_json::to_string(&Request::SetSettings {
        settings: Settings::default(),
    })
    .unwrap();
    assert!(parse_request(&good).is_ok());
}

#[test]
fn set_settings_saves_and_applies() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wallpapr/config.toml");
    let asked = Settings {
        fps: 500,
        fullscreen: Action::Stop,
        particle_speed: f32::NAN,
        ..Settings::default()
    };
    let stored = store_settings(&path, asked, false).unwrap();
    assert_eq!(stored.fps, 144, "clamped before saving");
    assert_eq!(stored.particle_speed, 1.0);
    assert_eq!(stored.fullscreen, Action::Stop);
    let (back, err) = wallpaprd::config::load(&path, dir.path());
    assert_eq!(err, None);
    assert_eq!(back, stored);
}

#[test]
fn options_override_defaults() {
    let s = Settings {
        particle_speed: 0.2,
        particle_size: 0.6,
        ..Settings::default()
    };
    let profile = Profile {
        fps: 30,
        render_scale: 1.0,
        max_particles: None,
    };
    let base = load_options_for(&s, &profile, None);
    assert_eq!(
        base,
        LoadOptions {
            max_particles: None,
            particle_speed: 0.2,
            particle_size: 0.6,
            ..LoadOptions::default()
        }
    );
    let own = WallpaperValues {
        particle_speed: Some(1.5),
        particle_size: None,
        ..Default::default()
    };
    let o = load_options_for(&s, &profile, Some(&own));
    assert_eq!((o.particle_speed, o.particle_size), (1.5, 0.6));
    let wild = WallpaperValues {
        particle_speed: Some(f32::NAN),
        particle_size: Some(99.0),
        ..Default::default()
    };
    let o = load_options_for(&s, &profile, Some(&wild));
    assert_eq!((o.particle_speed, o.particle_size), (0.2, 4.0));
}

fn view(name: &str, wallpaper: &str) -> ScreenView {
    ScreenView {
        name: name.into(),
        size: (1920, 1080),
        wallpaper: Some(PathBuf::from(wallpaper)),
    }
}

#[test]
fn stop_keeps_shared_render() {
    let views = vec![view("DP-1", "/w/gtr"), view("DP-2", "/w/gtr")];
    // DP-1 stops: the render stays for DP-2 alone.
    let g = group(&running_views(views.clone(), &|s| s == "DP-1"));
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].screens, vec!["DP-2".to_string()]);
    // Both stop: nothing is loaded.
    assert!(group(&running_views(views, &|_| true)).is_empty());
}

#[test]
fn state_keeps_options() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let mut s = State::default();
    s.options.insert(
        PathBuf::from("/w/gtr"),
        WallpaperValues {
            particle_speed: Some(0.2),
            particle_size: None,
            ..Default::default()
        },
    );
    s.save(&path).unwrap();
    assert_eq!(State::load(&path), s);
}

#[test]
fn unit_file_points_at_wallpaprd() {
    let text = unit_text(Path::new("/opt/wallpapr/bin/wallpaprd"));
    assert!(
        text.contains("ExecStart=/opt/wallpapr/bin/wallpaprd\n"),
        "{text}"
    );
    assert!(text.contains("WantedBy=graphical-session.target"), "{text}");
    assert!(text.contains("PartOf=graphical-session.target"), "{text}");
}

#[test]
fn list_has_previews_and_screens() {
    let lib = tempfile::tempdir().unwrap();
    let d = lib.path().join("one");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("project.json"),
        r#"{"title":"One","type":"scene","file":"scene.json","preview":"preview.jpg"}"#,
    )
    .unwrap();
    std::fs::write(d.join("preview.jpg"), b"x").unwrap();
    let mut entries = wallpaprd::library::scan(&[lib.path().to_path_buf()]);
    let e = &entries[0];
    assert_eq!(e.preview.as_deref(), Some(d.join("preview.jpg").as_path()));
    assert!(e.screens.is_empty());
    let showing = vec![
        ("HDMI-A-2".to_string(), d.clone()),
        ("eDP-1".to_string(), PathBuf::from("/elsewhere")),
    ];
    wallpaprd::rules::mark_screens(&mut entries, &showing);
    assert_eq!(entries[0].screens, vec!["HDMI-A-2".to_string()]);
    assert_eq!(entries[0].own.particle_speed, None);
    let mut options = std::collections::BTreeMap::new();
    options.insert(
        d.clone(),
        WallpaperValues {
            particle_speed: Some(0.2),
            particle_size: None,
            ..Default::default()
        },
    );
    wallpaprd::rules::mark_options(&mut entries, &options, &Default::default());
    assert_eq!(entries[0].own.particle_speed, Some(0.2));
    assert_eq!(entries[0].own.particle_size, None);
}

#[test]
fn stopped_screen_restarts_after_settling() {
    use std::collections::{BTreeSet, HashMap};
    use std::time::{Duration, Instant};
    use wallpaprd::rules::settle_stopped;
    let delay = Duration::from_millis(1500);
    let set = |v: &[&str]| {
        v.iter()
            .map(|s| s.to_string())
            .collect::<BTreeSet<String>>()
    };
    let t0 = Instant::now();
    let mut since = HashMap::new();
    // A screen that starts stopping stops at once.
    assert_eq!(
        settle_stopped(&set(&["A"]), &set(&[]), &mut since, t0, delay),
        set(&["A"])
    );
    // Its rules say run: it stays stopped until they have said so for the delay.
    let before = set(&["A"]);
    assert_eq!(
        settle_stopped(&set(&[]), &before, &mut since, t0, delay),
        set(&["A"])
    );
    let mid = t0 + Duration::from_millis(700);
    assert_eq!(
        settle_stopped(&set(&[]), &before, &mut since, mid, delay),
        set(&["A"])
    );
    // Stop again in between: the wait starts over.
    assert_eq!(
        settle_stopped(&set(&["A"]), &before, &mut since, mid, delay),
        set(&["A"])
    );
    let later = mid + Duration::from_millis(1000);
    assert_eq!(
        settle_stopped(&set(&[]), &before, &mut since, later, delay),
        set(&["A"])
    );
    let done = later + delay;
    assert_eq!(
        settle_stopped(&set(&[]), &before, &mut since, done, delay),
        set(&[])
    );
}

#[test]
fn example_config_is_the_defaults() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/config.example.toml");
    let dir = tempfile::tempdir().unwrap();
    let (s, err) = wallpaprd::config::load(&example, dir.path());
    assert_eq!(err, None);
    assert_eq!(s, Settings::default());
}

#[test]
fn settle_gives_the_same_answer_twice() {
    use std::collections::{BTreeSet, HashMap};
    use std::time::{Duration, Instant};
    use wallpaprd::rules::settle_stopped;
    let delay = Duration::from_millis(1500);
    let set = |v: &[&str]| {
        v.iter()
            .map(|s| s.to_string())
            .collect::<BTreeSet<String>>()
    };
    let t0 = Instant::now();
    let mut since = HashMap::new();
    let before = set(&["A"]);
    assert_eq!(
        settle_stopped(&set(&[]), &before, &mut since, t0, delay),
        set(&["A"])
    );
    // The service asks twice at one instant (once to decide to regroup, once
    // inside the regroup): both answers must agree.
    let done = t0 + delay;
    let first = settle_stopped(&set(&[]), &before, &mut since, done, delay);
    let second = settle_stopped(&set(&[]), &before, &mut since, done, delay);
    assert_eq!(first, set(&[]));
    assert_eq!(second, set(&[]));
}

#[test]
fn saving_over_a_broken_file_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "fps = \"fast\"\n# my notes\n").unwrap();
    let stored = wallpaprd::rules::store_settings(&path, Settings::default(), true).unwrap();
    assert_eq!(stored, Settings::default());
    let backup = dir.path().join("config.toml.bak");
    assert_eq!(
        std::fs::read_to_string(&backup).unwrap(),
        "fps = \"fast\"\n# my notes\n"
    );
    // A file that loaded fine is not backed up.
    std::fs::remove_file(&backup).unwrap();
    wallpaprd::rules::store_settings(&path, Settings::default(), false).unwrap();
    assert!(!backup.exists());
}

#[test]
fn failed_login_setup_leaves_no_unit() {
    let dir = tempfile::tempdir().unwrap();
    let unit = dir.path().join("systemd/user/wallpaprd.service");
    let exe = Path::new("/usr/bin/wallpaprd");
    let refuse = |args: &[&str]| -> Result<(), String> {
        if args[0] == "enable" {
            Err("systemctl: not found".into())
        } else {
            Ok(())
        }
    };
    let r = wallpaprd::rules::set_start_at_login_with(true, exe, dir.path(), &refuse);
    assert!(r.is_err());
    assert!(
        !unit.exists(),
        "a failed enable must not leave the unit behind"
    );
    let accept = |_: &[&str]| -> Result<(), String> { Ok(()) };
    wallpaprd::rules::set_start_at_login_with(true, exe, dir.path(), &accept).unwrap();
    assert!(unit.exists());
    wallpaprd::rules::set_start_at_login_with(false, exe, dir.path(), &accept).unwrap();
}

#[test]
fn dist_units_match_unit_text() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let template = std::fs::read_to_string(root.join("dist/wallpaprd.service.in")).unwrap();
    assert_eq!(
        template.replace("@BINDIR@", "/opt/x/bin"),
        unit_text(Path::new("/opt/x/bin/wallpaprd"))
    );
    let deb = std::fs::read_to_string(root.join("dist/deb/wallpaprd.service")).unwrap();
    assert_eq!(deb, unit_text(Path::new("/usr/bin/wallpaprd")));
}

#[test]
fn missing_assets_are_named_in_failures() {
    let err = "shaders/genericimage2.vert: not found".to_string();
    assert_eq!(wallpaprd::rules::explain_failure(err.clone(), true), err);
    assert_eq!(
        wallpaprd::rules::explain_failure(err, false),
        "Wallpaper Engine's assets folder was not found: install Wallpaper Engine \
         with Steam, or choose its assets folder in Settings \
         (shaders/genericimage2.vert: not found)"
    );
}
