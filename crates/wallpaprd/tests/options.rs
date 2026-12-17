use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use wallpapr_formats::reads::{SceneReads, read_scene_file, scene_reads};
use wallpapr_formats::{Project, UserProperties};
use wallpapr_ipc::{OptionKind, WallpaperValues};
use wallpapr_testdata::{require, wallpaper};
use wallpaprd::library::{display_label, option_infos, scan};
use wallpaprd::rules::{clean_values, mark_options};

fn props(json: Value) -> UserProperties {
    UserProperties::from_project_json(&json!({"general": {"properties": json}}))
}

fn reads(keys: &[&str]) -> SceneReads {
    SceneReads {
        keys: keys.iter().map(|k| k.to_string()).collect(),
        effects: Vec::new(),
    }
}

fn json_map(text: &str) -> BTreeMap<String, Value> {
    serde_json::from_str(text).unwrap()
}

#[test]
fn labels_read_as_words() {
    assert_eq!(
        display_label("ui_browse_properties_scheme_color"),
        "Scheme color"
    );
    assert_eq!(
        display_label("<b>Fog</b> density<br/>(night)"),
        "Fog density (night)"
    );
    assert_eq!(display_label("Rain &amp; snow"), "Rain & snow");
    assert_eq!(display_label("Wind (Sound Effect)"), "Wind (Sound Effect)");
    assert_eq!(display_label("  "), "");
    assert_eq!(
        display_label("ui_editor_properties_brightness"),
        "Brightness"
    );
}

#[test]
fn only_options_the_scene_reads_are_shown() {
    let p = props(json!({
        "schemecolor": {"type": "color", "order": 0, "text": "ui_browse_properties_scheme_color", "value": "1 0 0"},
        "g1": {"type": "group", "order": 1, "text": "Weather"},
        "snow": {"type": "bool", "order": 2, "text": "Snow", "value": true},
        "g2": {"type": "group", "order": 3, "text": "Sound"},
        "audio": {"type": "combo", "order": 4, "text": "Audio", "value": "1",
                  "options": [{"label": "One", "value": "1"}]},
        "g3": {"type": "group", "order": 5, "text": "Extra"},
        "note": {"type": "text", "order": 6, "text": "Made with love"},
        "pic": {"type": "file", "order": 7, "text": "Picture"}
    }));
    let infos = option_infos(&p, &reads(&["snow", "pic"]));
    let keys: Vec<&str> = infos.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "schemecolor",
            "g1",
            "snow",
            "g2",
            "audio",
            "g3",
            "note",
            "pic"
        ]
    );
    let shown: Vec<&str> = infos
        .iter()
        .filter(|i| i.shown)
        .map(|i| i.key.as_str())
        .collect();
    assert_eq!(
        shown,
        ["g1", "snow", "g3", "note", "pic"],
        "g2 heads only hidden options"
    );
    let pic = infos.iter().find(|i| i.key == "pic").unwrap();
    assert_eq!(pic.kind, OptionKind::Unsupported);
    assert_eq!(pic.label, "Picture (not supported yet)");
    let audio = infos.iter().find(|i| i.key == "audio").unwrap();
    assert_eq!(
        (audio.kind, audio.default.clone()),
        (OptionKind::Choice, json!("1"))
    );
    let scheme = infos.iter().find(|i| i.key == "schemecolor").unwrap();
    assert_eq!(
        (scheme.label.as_str(), scheme.default.clone()),
        ("Scheme color", json!("1 0 0"))
    );
}

fn defs() -> UserProperties {
    props(json!({
        "snow": {"type": "bool", "value": true},
        "fog": {"type": "slider", "min": 0, "max": 1, "step": 0.1, "value": 0.6},
        "tint": {"type": "color", "value": "1 1 1"},
        "audio": {"type": "combo", "value": "1",
                  "options": [{"label": "One", "value": "1"}, {"label": "Two", "value": "2"}]},
        "name": {"type": "textinput", "value": ""},
        "g": {"type": "group", "text": "Group"}
    }))
}

#[test]
fn option_values_are_checked_against_their_kind() {
    let v = clean_values(
        &defs().defs,
        WallpaperValues {
            options: json_map(
                r#"{"snow": "yes", "fog": 7, "tint": "2 -1 0.5", "audio": "9", "name": "x",
                    "gone": true, "g": true, "fog2": null}"#,
            ),
            ..Default::default()
        },
    );
    assert_eq!(
        v.options,
        json_map(r#"{"fog": 1.0, "tint": "1 0 0.5", "name": "x"}"#)
    );
}

#[test]
fn values_equal_to_the_defaults_are_not_stored() {
    let clean = |text: &str| {
        clean_values(
            &defs().defs,
            WallpaperValues {
                options: json_map(text),
                ..Default::default()
            },
        )
        .options
    };
    assert_eq!(
        clean(r#"{"snow": true, "fog": 0.6, "tint": "1 1 1", "audio": 1}"#),
        BTreeMap::new()
    );
    assert_eq!(
        clean(r#"{"fog": 0.64}"#),
        BTreeMap::new(),
        "rounds to the step, then equals"
    );
    assert_eq!(
        clean(r#"{"snow": false, "fog": 0.66, "audio": 2}"#),
        json_map(r#"{"snow": false, "fog": 0.7, "audio": "2"}"#)
    );
    let long = "x".repeat(1025);
    assert_eq!(
        clean(&format!(r#"{{"name": "{long}"}}"#)),
        BTreeMap::new(),
        "too long"
    );
}

#[test]
fn particle_values_are_cleaned_too() {
    let v = clean_values(
        &defs().defs,
        WallpaperValues {
            particle_speed: Some(100.0),
            effect_sizes: [("Rain refractive".to_string(), 1.0)].into(),
            ..Default::default()
        },
    );
    assert_eq!(v.particle_speed, Some(4.0));
    assert!(v.effect_sizes.is_empty());
}

#[test]
fn saved_values_for_gone_options_are_kept_and_ignored() {
    let lib = tempfile::tempdir().unwrap();
    let dir = lib.path().join("w");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("project.json"),
        r#"{"title":"W","type":"scene","file":"scene.json"}"#,
    )
    .unwrap();
    fs::write(dir.join("scene.json"), r#"{"objects":[]}"#).unwrap();
    let mut entries = scan(&[lib.path().to_path_buf()]);
    let saved: BTreeMap<_, _> = [(
        dir.clone(),
        WallpaperValues {
            options: json_map(r#"{"gone": true}"#),
            ..Default::default()
        },
    )]
    .into();
    mark_options(&mut entries, &saved, &Default::default());
    assert_eq!(entries[0].own.options, json_map(r#"{"gone": true}"#));
    assert!(entries[0].options.is_empty());
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn scan_lists_options_and_effects() {
    let lib = tempfile::tempdir().unwrap();
    let dir = lib.path().join("w");
    write(
        &dir.join("project.json"),
        r#"{"title":"W","type":"scene","file":"scene.json","general":{"properties":{
            "snow":{"type":"bool","text":"Snow","value":true},
            "schemecolor":{"type":"color","text":"ui_browse_properties_scheme_color","value":"1 1 1"}}}}"#,
    );
    write(
        &dir.join("scene.json"),
        r#"{"objects":[{"id":1,"name":"Snowfall","particle":"p/snow.json","visible":{"user":"snow","value":true}}]}"#,
    );
    let entries = scan(&[lib.path().to_path_buf()]);
    let e = &entries[0];
    let shown: Vec<&str> = e
        .options
        .iter()
        .filter(|i| i.shown)
        .map(|i| i.key.as_str())
        .collect();
    assert_eq!(shown, ["snow"]);
    assert_eq!(e.effects, ["Snowfall"]);
}

#[test]
fn real_fuji_scene_shows_its_drawn_options() {
    let project = Project::load(&require!(wallpaper("itachi_fuji"))).unwrap();
    let r = scene_reads(&serde_json::from_slice(&read_scene_file(&project).unwrap()).unwrap());
    let infos = option_infos(&project.properties, &r);
    let shown: Vec<&str> = infos
        .iter()
        .filter(|i| i.shown)
        .map(|i| i.key.as_str())
        .collect();
    assert!(
        shown.contains(&"snow") && shown.contains(&"leaves"),
        "{shown:?}"
    );
    for hidden in ["schemecolor", "audio", "daylargefont"] {
        assert!(!shown.contains(&hidden), "{hidden} in {shown:?}");
    }
}

#[test]
fn material_bound_options_are_shown() {
    let neon = require!(wallpaper("neon_sunset"));
    let flag = require!(wallpaper("eagleflag"));
    let lib = tempfile::tempdir().unwrap();
    for (name, src) in [("neon", &neon), ("flag", &flag)] {
        std::os::unix::fs::symlink(src, lib.path().join(name)).unwrap();
    }
    let entries = scan(&[lib.path().to_path_buf()]);
    let shown = |n: &str| -> Vec<String> {
        let e = entries.iter().find(|e| e.name == n).unwrap();
        e.options
            .iter()
            .filter(|i| i.shown)
            .map(|i| i.key.clone())
            .collect()
    };
    assert!(shown("neon").len() >= 5, "{:?}", shown("neon"));
    assert!(
        shown("flag").contains(&"flagcolor1".to_string()),
        "{:?}",
        shown("flag")
    );
}

#[test]
fn light_scan_lists_the_same_wallpapers_without_options() {
    let lib = tempfile::tempdir().unwrap();
    let dir = lib.path().join("w");
    write(
        &dir.join("project.json"),
        r#"{"title":"W","type":"scene","file":"scene.json","general":{"properties":{
            "snow":{"type":"bool","text":"Snow","value":true}}}}"#,
    );
    write(
        &dir.join("scene.json"),
        r#"{"objects":[{"id":1,"particle":"p/snow.json","visible":{"user":"snow","value":true}}]}"#,
    );
    let full = scan(&[lib.path().to_path_buf()]);
    let light = wallpaprd::library::scan_light(&[lib.path().to_path_buf()]);
    assert_eq!(
        full.iter().map(|e| &e.path).collect::<Vec<_>>(),
        light.iter().map(|e| &e.path).collect::<Vec<_>>()
    );
    assert!(
        !full[0].options.is_empty() && light[0].options.is_empty() && light[0].effects.is_empty()
    );
}

#[test]
fn a_scene_installed_twice_is_listed_once() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home-share");
    let system = root.path().join("usr-share");
    for base in [&home, &system] {
        write(
            &base.join("wallpapr/scenes/night-road/project.json"),
            r#"{"title":"Night road","type":"scene","file":"scene.json"}"#,
        );
        write(
            &base.join("wallpapr/scenes/night-road/scene.json"),
            r#"{"objects":[]}"#,
        );
    }
    let folders =
        wallpaprd::library::library_folders(&[], &home, std::slice::from_ref(&system), &[]);
    let entries = scan(&folders);
    let found: Vec<_> = entries
        .iter()
        .filter(|e| e.name == "night-road")
        .map(|e| e.path.clone())
        .collect();
    assert_eq!(
        found,
        vec![home.join("wallpapr/scenes/night-road")],
        "the person's own copy wins"
    );
    let light = wallpaprd::library::scan_light(&folders);
    assert_eq!(light.iter().filter(|e| e.name == "night-road").count(), 1);
}
