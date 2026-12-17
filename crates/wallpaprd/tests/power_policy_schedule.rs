use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wallpapr_ipc::Settings;
use wallpapr_wayland::DesktopEvent;
use wallpaprd::policy::{Coverage, Profile, profile};
use wallpaprd::power::{PowerState, read_power};
use wallpaprd::schedule::{Clock, ScreenView, group, next_wake, split_by_draw_size};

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
    // Screens of the same shape share one render, sized for the largest.
    let g = group(&both);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].size, (2560, 1440));
    assert_eq!(
        g[0].screens,
        vec!["HDMI-A-2".to_string(), "eDP-1".to_string()]
    );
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
fn screens_that_draw_at_different_sizes_get_their_own_render() {
    let g = group(&[
        view("eDP-1", (1920, 1080), Some("/w/beach")),
        view("HDMI-A-2", (2560, 1440), Some("/w/beach")),
    ]);
    assert_eq!(g.len(), 1);
    // A scene that keeps every pixel: one render per size, so no screen
    // gets a picture shrunk from a bigger render.
    let split = split_by_draw_size(&g[0], &|s| s);
    assert_eq!(split.len(), 2);
    assert_eq!(split[0].size, (2560, 1440));
    assert_eq!(split[0].screens, vec!["HDMI-A-2".to_string()]);
    assert_eq!(split[1].size, (1920, 1080));
    assert_eq!(split[1].screens, vec!["eDP-1".to_string()]);
    // A photo scene drawn at 1920x1080 for both: still one render.
    let split = split_by_draw_size(&g[0], &|_| (1920, 1080));
    assert_eq!(split, g);
}

#[test]
fn the_largest_screen_sizes_a_group_whatever_the_order() {
    let g = group(&[
        view("A", (1920, 1080), Some("/w/gtr")),
        view("B", (3840, 2160), Some("/w/gtr")),
        view("C", (1280, 720), Some("/w/gtr")),
    ]);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].size, (3840, 2160));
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

mod decide_rules {
    use wallpapr_ipc::{Action, BatteryAction, Settings};
    use wallpaprd::policy::{Decision, Reason, ScreenFacts, decide, profile};
    use wallpaprd::power::PowerState;

    const AC: PowerState = PowerState {
        on_ac: true,
        battery_percent: Some(90),
    };

    fn facts() -> ScreenFacts {
        ScreenFacts {
            coverage: 0.0,
            fullscreen: false,
            maximized: false,
            focused_here: false,
            focus_elsewhere: false,
            window_info: true,
        }
    }

    /// A setting to change, the fact that triggers it, and its reason.
    type Case = (fn(&mut Settings, Action), fn(&mut ScreenFacts), Reason);

    fn expect(action: Action, reason: Reason) -> Decision {
        match action {
            Action::Run => Decision::Run,
            Action::Pause => Decision::Pause(reason),
            Action::Stop => Decision::Stop(reason),
        }
    }

    #[test]
    fn each_rule_each_action() {
        for action in [Action::Run, Action::Pause, Action::Stop] {
            let cases: [Case; 5] = [
                (
                    |s, a| s.fullscreen = a,
                    |f| f.fullscreen = true,
                    Reason::Fullscreen,
                ),
                (
                    |s, a| s.maximized = a,
                    |f| f.maximized = true,
                    Reason::Maximized,
                ),
                (|s, a| s.covered = a, |f| f.coverage = 0.97, Reason::Covered),
                (
                    |s, a| s.focused = a,
                    |f| f.focused_here = true,
                    Reason::Focused,
                ),
                (
                    |s, a| s.unused_screen = a,
                    |f| f.focus_elsewhere = true,
                    Reason::Unused,
                ),
            ];
            for (set, apply, reason) in cases {
                let mut s = Settings {
                    fullscreen: Action::Run,
                    maximized: Action::Run,
                    covered: Action::Run,
                    focused: Action::Run,
                    unused_screen: Action::Run,
                    ..Settings::default()
                };
                set(&mut s, action);
                let mut f = facts();
                apply(&mut f);
                assert_eq!(
                    decide(&f, &AC, false, &s),
                    expect(action, reason),
                    "{reason:?} {action:?}"
                );
            }
        }
    }

    #[test]
    fn strongest_wins() {
        let s = Settings {
            fullscreen: Action::Pause,
            maximized: Action::Stop,
            ..Settings::default()
        };
        let f = ScreenFacts {
            fullscreen: true,
            maximized: true,
            ..facts()
        };
        assert_eq!(
            decide(&f, &AC, false, &s),
            Decision::Stop(Reason::Maximized)
        );
        // The user's pause is a pause, but a stop rule still stops.
        assert_eq!(decide(&f, &AC, true, &s), Decision::Stop(Reason::Maximized));
        assert_eq!(
            decide(&facts(), &AC, true, &s),
            Decision::Pause(Reason::User)
        );
    }

    #[test]
    fn no_window_info_means_no_window_rules() {
        let s = Settings {
            fullscreen: Action::Stop,
            focused: Action::Stop,
            unused_screen: Action::Stop,
            ..Settings::default()
        };
        let f = ScreenFacts {
            fullscreen: true,
            focused_here: true,
            focus_elsewhere: true,
            window_info: false,
            ..facts()
        };
        assert_eq!(decide(&f, &AC, false, &s), Decision::Run);
    }

    #[test]
    fn unused_screen_needs_focus_elsewhere() {
        let s = Settings {
            unused_screen: Action::Pause,
            ..Settings::default()
        };
        assert_eq!(decide(&facts(), &AC, false, &s), Decision::Run);
        let f = ScreenFacts {
            focus_elsewhere: true,
            ..facts()
        };
        assert_eq!(decide(&f, &AC, false, &s), Decision::Pause(Reason::Unused));
    }

    #[test]
    fn battery_actions() {
        let bat = PowerState {
            on_ac: false,
            battery_percent: Some(50),
        };
        let low = PowerState {
            on_ac: false,
            battery_percent: Some(10),
        };
        for (action, want) in [
            (BatteryAction::Run, Decision::Run),
            (BatteryAction::Saver, Decision::Run),
            (BatteryAction::Pause, Decision::Pause(Reason::Battery)),
            (BatteryAction::Stop, Decision::Stop(Reason::Battery)),
        ] {
            let s = Settings {
                on_battery: action,
                ..Settings::default()
            };
            assert_eq!(decide(&facts(), &bat, false, &s), want, "{action:?}");
            assert_eq!(decide(&facts(), &AC, false, &s), Decision::Run);
        }
        let s = Settings::default();
        assert_eq!(
            decide(&facts(), &low, false, &s),
            Decision::Pause(Reason::LowBattery(20))
        );
        let off = Settings {
            battery_below: 0,
            ..Settings::default()
        };
        assert_eq!(decide(&facts(), &low, false, &off), Decision::Run);
        assert_eq!(Reason::Fullscreen.to_string(), "a window is fullscreen");
        assert_eq!(Reason::LowBattery(20).to_string(), "battery below 20%");
    }

    #[test]
    fn profile_cases() {
        let off = Settings {
            particles: false,
            render_scale: 0.5,
            ..Settings::default()
        };
        let p = profile(&off, &AC);
        assert_eq!((p.fps, p.render_scale, p.max_particles), (30, 0.5, Some(0)));
        let bat = PowerState {
            on_ac: false,
            battery_percent: Some(50),
        };
        let p = profile(&off, &bat);
        assert_eq!(
            p.max_particles,
            Some(0),
            "particles off stays off in saver mode"
        );
        let run = Settings {
            on_battery: BatteryAction::Run,
            ..Settings::default()
        };
        assert_eq!(profile(&run, &bat).fps, 30);
    }
}

#[test]
fn reason_texts() {
    use wallpaprd::policy::Reason;
    // The status texts scripts and the app look for.
    assert_eq!(Reason::User.to_string(), "paused by you");
    assert_eq!(Reason::Covered.to_string(), "covered by windows");
    assert_eq!(Reason::LowBattery(20).to_string(), "battery below 20%");
    assert_eq!(Reason::Fullscreen.to_string(), "a window is fullscreen");
}

#[test]
fn power_uevent_detected() {
    use wallpaprd::power::is_power_event;
    // Kernel uevents: "action@devpath" then NUL-separated KEY=VALUE pairs.
    let unplug = b"change@/devices/LNXSYSTM:00/ACPI0003:00/power_supply/ADP1\0ACTION=change\0DEVPATH=/devices/LNXSYSTM:00/ACPI0003:00/power_supply/ADP1\0SUBSYSTEM=power_supply\0POWER_SUPPLY_NAME=ADP1\0POWER_SUPPLY_ONLINE=0\0SEQNUM=5121\0";
    assert!(is_power_event(unplug));
    let usb = b"add@/devices/pci0000:00/usb1/1-1\0ACTION=add\0SUBSYSTEM=usb\0SEQNUM=5122\0";
    assert!(!is_power_event(usb));
    // udev's own re-broadcasts start with "libudev"; the kernel's do not.
    assert!(!is_power_event(
        b"libudev\0\xfe\xed\xca\xfeSUBSYSTEM=power_supply\0"
    ));
    assert!(!is_power_event(b""));
}

#[test]
fn a_paused_screen_still_draws_its_first_frame() {
    use wallpaprd::policy::{Decision, Reason, draws};
    // COSMIC says which windows sit on the shown workspace only to a
    // surface that has shown a frame. Until then a maximized window on
    // another workspace looks like one on this screen, so a screen paused
    // before its first frame would never learn otherwise.
    assert!(draws(&Decision::Pause(Reason::Maximized), false));
    assert!(!draws(&Decision::Pause(Reason::Maximized), true));
    assert!(draws(&Decision::Run, false));
    assert!(draws(&Decision::Run, true));
    // Stopped screens show a see-through placeholder instead.
    assert!(!draws(&Decision::Stop(Reason::Maximized), false));
}
