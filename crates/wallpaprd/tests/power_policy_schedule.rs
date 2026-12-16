use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wallpapr_ipc::{Action, Settings};
use wallpapr_wayland::DesktopEvent;
use wallpaprd::policy::{Coverage, PauseReason, Profile, pause_reason, profile};
use wallpaprd::power::{PowerState, read_power};
use wallpaprd::schedule::{Clock, ScreenView, group, next_wake};

fn supply(root: &Path, name: &str, files: &[(&str, &str)]) {
    let d = root.join(name);
    fs::create_dir_all(&d).unwrap();
    for (f, v) in files {
        fs::write(d.join(f), format!("{v}\n")).unwrap();
    }
}

#[test]
fn peripheral_battery_ignored() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    supply(r, "ADP1", &[("type", "Mains"), ("online", "0")]);
    supply(
        r,
        "BAT1",
        &[
            ("type", "Battery"),
            ("scope", "System"),
            ("capacity", "40"),
            ("status", "Discharging"),
        ],
    );
    supply(
        r,
        "hidpp_battery_7",
        &[
            ("type", "Battery"),
            ("scope", "Device"),
            ("capacity", "5"),
            ("status", "Discharging"),
        ],
    );
    assert_eq!(
        read_power(r),
        PowerState {
            on_ac: false,
            battery_percent: Some(40)
        }
    );
    supply(r, "ADP1", &[("type", "Mains"), ("online", "1")]);
    assert!(read_power(r).on_ac);
}

#[test]
fn no_battery_means_ac() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    let ac = PowerState {
        on_ac: true,
        battery_percent: None,
    };
    assert_eq!(read_power(r), ac);
    assert_eq!(read_power(&r.join("missing")), ac);
    supply(
        r,
        "hidpp_battery_7",
        &[("type", "Battery"), ("scope", "Device"), ("capacity", "5")],
    );
    assert_eq!(read_power(r), ac);
}

#[test]
fn pause_order() {
    let mut rules = Settings {
        battery_below: 20,
        ..Settings::default()
    };
    let low = PowerState {
        on_ac: false,
        battery_percent: Some(10),
    };
    let ac = PowerState {
        on_ac: true,
        battery_percent: Some(10),
    };
    assert_eq!(
        pause_reason(true, 1.0, &low, &rules),
        Some(PauseReason::User)
    );
    assert_eq!(
        pause_reason(false, 0.96, &low, &rules),
        Some(PauseReason::Covered)
    );
    assert_eq!(
        pause_reason(false, 0.5, &low, &rules),
        Some(PauseReason::Battery(20))
    );
    assert_eq!(pause_reason(false, 0.5, &ac, &rules), None);
    assert_eq!(pause_reason(false, 0.94, &ac, &rules), None);
    rules.battery_below = 0;
    assert_eq!(pause_reason(false, 0.5, &low, &rules), None);
    rules.covered = Action::Run;
    assert_eq!(pause_reason(false, 1.0, &ac, &rules), None);
    assert_eq!(PauseReason::Covered.to_string(), "covered by windows");
    assert_eq!(PauseReason::User.to_string(), "paused by you");
    assert_eq!(PauseReason::Battery(20).to_string(), "battery below 20%");
}

#[test]
fn profile_on_battery() {
    let cfg = Settings::default();
    let ac = PowerState {
        on_ac: true,
        battery_percent: Some(50),
    };
    let bat = PowerState {
        on_ac: false,
        battery_percent: Some(50),
    };
    assert_eq!(
        profile(&cfg, &ac),
        Profile {
            fps: 30,
            render_scale: 1.0,
            max_particles: None
        }
    );
    assert_eq!(
        profile(&cfg, &bat),
        Profile {
            fps: 15,
            render_scale: 0.75,
            max_particles: Some(1000)
        }
    );
}

fn view(name: &str, size: (u32, u32), wallpaper: Option<&str>) -> ScreenView {
    ScreenView {
        name: name.into(),
        size,
        wallpaper: wallpaper.map(PathBuf::from),
    }
}

#[test]
fn screen_removed_regroups() {
    let both = [
        view("eDP-1", (1920, 1080), Some("/w/gtr")),
        view("HDMI-A-2", (2560, 1440), Some("/w/gtr")),
    ];
    // Screens of different sizes each get their own render at their own
    // size: a render scaled down to a smaller screen loses its sharpness.
    let g = group(&both);
    assert_eq!(g.len(), 2);
    assert_eq!(g[0].size, (2560, 1440));
    assert_eq!(g[0].screens, vec!["HDMI-A-2".to_string()]);
    assert_eq!(g[1].size, (1920, 1080));
    assert_eq!(g[1].screens, vec!["eDP-1".to_string()]);
    let g = group(&both[..1]);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].size, (1920, 1080));
    assert_eq!(g[0].screens, vec!["eDP-1".to_string()]);
    let g = group(&[
        view("eDP-1", (1920, 1080), Some("/w/gtr")),
        view("HDMI-A-2", (2560, 1440), Some("/w/beach")),
        view("DP-3", (1280, 720), None),
    ]);
    assert_eq!(g.len(), 2);
    assert_eq!(g[0].wallpaper, PathBuf::from("/w/beach"));
}

#[test]
fn different_shapes_split() {
    let g = group(&[
        view("A", (3440, 1440), Some("/w/gtr")),
        view("B", (2560, 1440), Some("/w/gtr")),
    ]);
    assert_eq!(g.len(), 2);
    assert_eq!(g[0].size, (3440, 1440));
    assert_eq!(g[1].size, (2560, 1440));
}

#[test]
fn clock_freezes_and_wraps() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    let (t, d) = c.tick(t0);
    assert!((d - 1.0 / 30.0).abs() < 1e-9);
    assert!((t - 1.0 / 30.0).abs() < 1e-9);
    // A long pause advances the scene by at most 0.1 s.
    let (t, d) = c.tick(t0 + Duration::from_secs(600));
    assert!((d - 0.1).abs() < 1e-9);
    assert!((t - (1.0 / 30.0 + 0.1)).abs() < 1e-9);
    // Very short gaps are raised to 1/240 s.
    let (_, d) = c.tick(t0 + Duration::from_secs(600));
    assert!((d - 1.0 / 240.0).abs() < 1e-9);
    let mut now = t0 + Duration::from_secs(600);
    let mut last = 0.0;
    let mut wrapped = false;
    for _ in 0..40_000 {
        now += Duration::from_millis(100);
        let (t, _) = c.tick(now);
        assert!((0.0..3600.0).contains(&t));
        if t < last {
            wrapped = true;
        }
        last = t;
    }
    assert!(wrapped, "shader time wraps after an hour");
}

#[test]
fn no_ready_screen_no_wake() {
    let now = Instant::now();
    assert_eq!(next_wake(&[], 30, now), None);
    assert_eq!(
        next_wake(&[(None, false), (Some(now), false)], 30, now),
        None
    );
}

#[test]
fn wake_respects_fps() {
    let now = Instant::now();
    assert_eq!(next_wake(&[(None, true)], 30, now), Some(now));
    let last = now - Duration::from_millis(10);
    let w = next_wake(&[(Some(last), true), (None, false)], 30, now).unwrap();
    let expect = last + Duration::from_secs_f64(1.0 / 30.0);
    assert!(w >= expect - Duration::from_micros(10) && w <= expect + Duration::from_micros(10));
    assert_eq!(
        next_wake(&[(Some(now - Duration::from_secs(1)), true)], 30, now),
        Some(now)
    );
    let a = now - Duration::from_millis(30);
    let b = now - Duration::from_millis(5);
    let w = next_wake(&[(Some(b), true), (Some(a), true)], 30, now).unwrap();
    assert!(w < b + Duration::from_millis(20), "earliest instance wins");
}

#[test]
fn removed_screen_forgets_coverage() {
    let mut c = Coverage::default();
    assert_eq!(c.get("eDP-1"), 0.0);
    c.apply(&DesktopEvent::CoverageChanged("eDP-1".into(), 1.0));
    c.apply(&DesktopEvent::CoverageChanged("HDMI-A-2".into(), 0.5));
    assert_eq!(c.get("eDP-1"), 1.0);
    c.apply(&DesktopEvent::ScreenRemoved("eDP-1".into()));
    assert_eq!(
        c.get("eDP-1"),
        0.0,
        "a screen that comes back starts uncovered"
    );
    c.apply(&DesktopEvent::SurfaceClosed("HDMI-A-2".into()));
    assert_eq!(c.get("HDMI-A-2"), 0.0);
    c.apply(&DesktopEvent::CoverageChanged("HDMI-A-2".into(), 0.97));
    c.forget("HDMI-A-2");
    assert_eq!(c.get("HDMI-A-2"), 0.0);
}

#[test]
fn same_size_screens_share() {
    let g = group(&[
        view("DP-1", (1920, 1080), Some("/w/gtr")),
        view("DP-2", (1920, 1080), Some("/w/gtr")),
    ]);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].screens, vec!["DP-1".to_string(), "DP-2".to_string()]);
}
