use std::path::PathBuf;

use wallpapr_ipc::{ScreenStatus, Settings, Status};
use wallpaprd::tray::{
    Action, Entry, MenuModel, icon_installed_in, menu_entries, menu_label, model,
};

fn screen(name: &str, title: Option<&str>, state: &str) -> ScreenStatus {
    ScreenStatus {
        name: name.into(),
        size: (1920, 1080),
        wallpaper: title.map(|t| PathBuf::from(format!("/w/{t}"))),
        title: title.map(str::to_string),
        instance: None,
        state: state.into(),
        fps: 0.0,
        load_ms: None,
    }
}

fn status(paused: bool, screens: Vec<ScreenStatus>) -> Status {
    Status {
        gpu: String::new(),
        paused,
        power: String::new(),
        cover_pause_available: true,
        window_info: true,
        config_error: None,
        presets_error: None,
        screens,
    }
}

fn item(label: &str, action: Action) -> Entry {
    Entry::Item(label.to_string(), action)
}

#[test]
fn menu_shows_pause_or_resume() {
    let playing = menu_entries(&MenuModel {
        paused: false,
        screens: vec![],
    });
    assert_eq!(
        playing,
        [
            item("Pause all screens", Action::TogglePause),
            Entry::Separator,
            item("Open Wallpapr", Action::OpenApp),
            item("Stop Wallpapr", Action::Stop),
        ]
    );
    let paused = menu_entries(&MenuModel {
        paused: true,
        screens: vec![],
    });
    assert_eq!(paused[0], item("Resume all screens", Action::TogglePause));
}

#[test]
fn labels_keep_underscores() {
    // DBusMenu reads one underscore as a keyboard mnemonic and hides it.
    assert_eq!(
        menu_label("DP-1: itachi_old, playing"),
        "DP-1: itachi__old, playing"
    );
}

#[test]
fn menu_lists_each_screen_with_state() {
    let m = model(&status(
        false,
        vec![
            screen("eDP-1", Some("Nissan GT-R35"), "showing"),
            screen(
                "HDMI-A-2",
                Some("Nissan GT-R35"),
                "paused: a window is maximized",
            ),
            screen("DP-1", None, "no wallpaper"),
            screen("DP-2", Some("Beach"), "stopped: on battery"),
            screen("DP-3", Some("Beach"), "failed: no such file"),
        ],
    ));
    assert_eq!(
        m.screens,
        [
            "eDP-1: Nissan GT-R35, playing",
            "HDMI-A-2: Nissan GT-R35, paused",
            "DP-1: no wallpaper",
            "DP-2: Beach, stopped",
            "DP-3: Beach, failed",
        ]
    );
    let entries = menu_entries(&m);
    assert_eq!(entries[0], item("Pause all screens", Action::TogglePause));
    assert_eq!(entries[1], Entry::Separator);
    for (e, line) in entries[2..7].iter().zip(&m.screens) {
        assert_eq!(e, &item(line, Action::OpenApp));
    }
    assert_eq!(
        &entries[7..],
        [
            Entry::Separator,
            item("Open Wallpapr", Action::OpenApp),
            item("Stop Wallpapr", Action::Stop),
        ]
    );
}

#[test]
fn old_settings_without_tray_default_on() {
    let s: Settings = toml::from_str("fps = 24\n").unwrap();
    assert!(s.tray);
    assert!(Settings::default().tray);
}

#[test]
fn installed_icon_is_found_in_data_dirs() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let dirs = vec![a.path().to_path_buf(), b.path().to_path_buf()];
    assert!(!icon_installed_in(&dirs));
    let apps = b.path().join("icons/hicolor/symbolic/apps");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::write(
        apps.join("io.github.amansingh909.Wallpapr-symbolic.svg"),
        "<svg/>",
    )
    .unwrap();
    assert!(icon_installed_in(&dirs));
}
