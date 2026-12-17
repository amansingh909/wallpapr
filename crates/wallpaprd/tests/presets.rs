use std::fs;
use std::path::Path;

use wallpapr_ipc::{Preset, WallpaperValues};
use wallpaprd::presets::Presets;

fn preset(name: &str, speed: f32) -> Preset {
    Preset {
        name: name.to_string(),
        values: WallpaperValues {
            particle_speed: Some(speed),
            ..Default::default()
        },
    }
}

fn names(p: &Presets, w: &Path) -> Vec<String> {
    p.by_wallpaper
        .get(w)
        .map(|l| l.iter().map(|p| p.name.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn save_replaces_by_name_ignoring_case() {
    let w = Path::new("/lib/gtr");
    let mut p = Presets::default();
    p.save_preset(w, preset("Night", 0.2)).unwrap();
    p.save_preset(w, preset("Day", 1.0)).unwrap();
    p.save_preset(w, preset("  night ", 0.5)).unwrap();
    assert_eq!(
        names(&p, w),
        ["night", "Day"],
        "replaced in place, name trimmed"
    );
    assert_eq!(p.by_wallpaper[w][0].values.particle_speed, Some(0.5));
}

#[test]
fn blank_and_long_names_are_refused() {
    let w = Path::new("/lib/gtr");
    let mut p = Presets::default();
    assert!(p.save_preset(w, preset("   ", 1.0)).is_err());
    assert!(p.save_preset(w, preset(&"x".repeat(65), 1.0)).is_err());
    assert!(p.save_preset(w, preset(&"x".repeat(64), 1.0)).is_ok());
    assert!(p.by_wallpaper[w].len() == 1);
}

#[test]
fn no_more_than_a_hundred_presets() {
    let w = Path::new("/lib/gtr");
    let mut p = Presets::default();
    for i in 0..100 {
        p.save_preset(w, preset(&format!("P{i}"), 1.0)).unwrap();
    }
    assert!(p.save_preset(w, preset("One more", 1.0)).is_err());
    assert!(
        p.save_preset(w, preset("P5", 2.0)).is_ok(),
        "replacing still works"
    );
}

#[test]
fn rename_onto_another_preset_is_refused() {
    let w = Path::new("/lib/gtr");
    let mut p = Presets::default();
    p.save_preset(w, preset("Night", 0.2)).unwrap();
    p.save_preset(w, preset("Day", 1.0)).unwrap();
    assert!(p.rename(w, "Night", "DAY").is_err());
    assert!(p.rename(w, "Nope", "Other").is_err());
    assert!(p.rename(w, "Night", " ").is_err());
    p.rename(w, "night", "Late").unwrap();
    assert_eq!(names(&p, w), ["Late", "Day"]);
}

#[test]
fn rename_can_change_letter_case() {
    let w = Path::new("/lib/gtr");
    let mut p = Presets::default();
    p.save_preset(w, preset("night", 0.2)).unwrap();
    p.rename(w, "night", "Night").unwrap();
    assert_eq!(names(&p, w), ["Night"]);
}

#[test]
fn delete_unknown_is_an_error() {
    let w = Path::new("/lib/gtr");
    let mut p = Presets::default();
    p.save_preset(w, preset("Night", 0.2)).unwrap();
    assert!(p.delete(w, "Day").is_err());
    p.delete(w, "NIGHT").unwrap();
    assert!(names(&p, w).is_empty());
    assert!(!p.by_wallpaper.contains_key(w), "an empty list is dropped");
}

#[test]
fn broken_presets_file_is_moved_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("presets.json");
    fs::write(&path, "{not json").unwrap();
    let (p, problem) = Presets::load(&path);
    assert!(p.by_wallpaper.is_empty());
    let problem = problem.expect("a problem is reported");
    assert!(problem.contains("presets.json.bak"), "{problem}");
    assert_eq!(
        fs::read(dir.path().join("presets.json.bak")).unwrap(),
        b"{not json"
    );
    assert!(!path.exists());
}

#[test]
fn missing_presets_file_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let (p, problem) = Presets::load(&dir.path().join("presets.json"));
    assert!(p.by_wallpaper.is_empty() && problem.is_none());
}

#[test]
fn presets_survive_a_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wallpapr/presets.json");
    let w = Path::new("/lib/gtr");
    let mut p = Presets::default();
    p.save_preset(w, preset("Night", 0.2)).unwrap();
    p.save(&path).unwrap();
    let (back, problem) = Presets::load(&path);
    assert!(problem.is_none());
    assert_eq!(back.by_wallpaper, p.by_wallpaper);
    assert!(!path.with_extension("json.tmp").exists());
}
