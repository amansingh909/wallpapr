use wallpapr_formats::pkg::read_entry;
use wallpapr_formats::reads::{read_scene_file, scene_reads};
use wallpapr_formats::{Choice, Project, UserProperties};

/// Writes a `PKGV0001` archive. Each entry's size in the header is the
/// claimed one when given, else its real length.
fn build_pkg(entries: &[(&str, Vec<u8>, Option<u32>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let magic = b"PKGV0001";
    out.extend_from_slice(&(magic.len() as u32).to_le_bytes());
    out.extend_from_slice(magic);
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    let mut off = 0u32;
    for (name, data, claimed) in entries {
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&off.to_le_bytes());
        out.extend_from_slice(&claimed.unwrap_or(data.len() as u32).to_le_bytes());
        off += data.len() as u32;
    }
    for (_, data, _) in entries {
        out.extend_from_slice(data);
    }
    out
}

#[test]
fn parses_order_step_and_choices() {
    let json = serde_json::json!({"general":{"properties":{
        "audio":{"type":"combo","order":100,"text":"Audio","value":"2",
                 "options":[{"label":"One","value":"1"},{"label":"Two","value":2}]},
        "fog":{"type":"slider","order":5,"min":0,"max":1,"step":0.1,"value":0.6}}}});
    let p = UserProperties::from_project_json(&json);
    let audio = &p.defs["audio"];
    assert_eq!(audio.order, 100);
    assert_eq!(
        audio.choices,
        vec![
            Choice {
                label: "One".into(),
                value: "1".into()
            },
            Choice {
                label: "Two".into(),
                value: "2".into()
            }
        ]
    );
    assert_eq!(p.defs["fog"].step, Some(0.1));
    assert_eq!(p.defs["fog"].order, 5);
    assert_eq!(p.defs["fog"].choices, vec![]);
}

#[test]
fn scene_reads_bindings_of_drawn_objects_only() {
    let scene = serde_json::json!({
    "general": {"clearcolor": {"user":"bg","value":"0 0 0"}},
    "objects": [
        {"id":1,"name":"Car","image":"models/a.json","visible":{"user":"showcar","value":true}},
        {"id":2,"name":"Rain refractive","particle":"p/rain.json",
         "instanceoverride":{"rate":{"user":{"name":"rain","condition":"1"},"value":1}}},
        {"id":3,"name":"Smoke cloud","particle":"p/smoke.json"},
        {"id":4,"name":"Smoke cloud","particle":"p/smoke.json"},
        {"id":5,"name":"Clock","text":{"value":"x"},"visible":{"user":"clock","value":true}},
        {"id":6,"name":"music","sound":["a.mp3"],"volume":{"user":"vol","value":1}}
    ]});
    let r = scene_reads(&scene);
    let want: std::collections::BTreeSet<String> = ["bg", "rain", "showcar"]
        .map(String::from)
        .into_iter()
        .collect();
    assert_eq!(r.keys, want);
    assert_eq!(
        r.effects,
        vec!["Rain refractive".to_string(), "Smoke cloud".to_string()]
    );
}

#[test]
fn effect_without_a_name_uses_its_file() {
    let scene =
        serde_json::json!({"objects":[{"id":7,"particle":"particles/presets/smoke1.json"}]});
    assert_eq!(scene_reads(&scene).effects, vec!["smoke1".to_string()]);
}

#[test]
fn reads_one_entry_without_the_rest() {
    // The second entry claims far more bytes than the file holds: the
    // whole-package parser refuses it, the one-entry reader still returns
    // the first entry.
    let pkg = build_pkg(&[
        ("scene.json", b"{}".to_vec(), None),
        ("big.tex", vec![1, 2, 3], Some(1 << 30)),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.pkg");
    std::fs::write(&path, &pkg).unwrap();
    assert!(wallpapr_formats::PkgArchive::open(&path).is_err());
    assert_eq!(
        read_entry(&path, "SCENE.json").unwrap(),
        Some(b"{}".to_vec())
    );
    assert_eq!(read_entry(&path, "missing.json").unwrap(), None);
    assert!(
        read_entry(&path, "big.tex").is_err(),
        "an entry past the end is an error"
    );
}

#[test]
fn scene_file_comes_from_the_folder_or_a_package() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("project.json"),
        r#"{"title":"T","type":"scene","file":"scene.json"}"#,
    )
    .unwrap();
    std::fs::write(
        dir.path().join("scene.pkg"),
        build_pkg(&[("scene.json", b"{\"from\":\"pkg\"}".to_vec(), None)]),
    )
    .unwrap();
    let p = Project::load(dir.path()).unwrap();
    assert_eq!(read_scene_file(&p).unwrap(), b"{\"from\":\"pkg\"}".to_vec());
    std::fs::write(dir.path().join("scene.json"), b"{\"from\":\"dir\"}").unwrap();
    assert_eq!(read_scene_file(&p).unwrap(), b"{\"from\":\"dir\"}".to_vec());
}

#[test]
fn real_scenes_read_what_they_draw() {
    use wallpapr_testdata::{require, wallpaper};
    let fuji = Project::load(&require!(wallpaper("itachi_fuji"))).unwrap();
    let r = scene_reads(&serde_json::from_slice(&read_scene_file(&fuji).unwrap()).unwrap());
    for k in ["snow", "leaves"] {
        assert!(r.keys.contains(k), "{k} drives drawn layers: {:?}", r.keys);
    }
    for k in ["schemecolor", "audio", "daylargefont", "windsoundeffect"] {
        assert!(
            !r.keys.contains(k),
            "{k} only drives text, sound or nothing: {:?}",
            r.keys
        );
    }
    let gtr = Project::load(&require!(wallpaper("gtr"))).unwrap();
    let r = scene_reads(&serde_json::from_slice(&read_scene_file(&gtr).unwrap()).unwrap());
    assert_eq!(r.effects, ["Smoke cloud", "Rain refractive", "Magic pulse"]);
}

#[test]
fn options_bound_in_materials_and_models_count() {
    use wallpapr_formats::reads::wallpaper_reads;
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(
        d.join("project.json"),
        r#"{"title":"T","type":"scene","file":"scene.json"}"#,
    )
    .unwrap();
    std::fs::write(
        d.join("scene.json"),
        r#"{"objects":[{"id":1,"name":"Flag","image":"models/flag.json"}]}"#,
    )
    .unwrap();
    std::fs::create_dir_all(d.join("materials")).unwrap();
    std::fs::create_dir_all(d.join("models")).unwrap();
    std::fs::write(
        d.join("materials/flag.json"),
        r#"{"passes":[{"shader":"x","usershadervalues":{"flagcolor1":"g_Color1"}}]}"#,
    )
    .unwrap();
    std::fs::write(
        d.join("models/flag.json"),
        r#"{"material":"materials/flag.json","puppet":{"user":"wave","value":1}}"#,
    )
    .unwrap();
    let r = wallpaper_reads(&Project::load(d).unwrap()).unwrap();
    assert!(
        r.keys.contains("flagcolor1") && r.keys.contains("wave"),
        "{:?}",
        r.keys
    );
}

#[test]
fn options_bound_in_packed_materials_count() {
    use wallpapr_formats::reads::wallpaper_reads;
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(
        d.join("project.json"),
        r#"{"title":"T","type":"scene","file":"scene.json"}"#,
    )
    .unwrap();
    std::fs::write(
        d.join("scene.pkg"),
        build_pkg(&[
            ("scene.json", br#"{"objects":[]}"#.to_vec(), None),
            (
                "materials/m.json",
                br#"{"passes":[{"usershadervalues":{"tint":"g_Tint"}}]}"#.to_vec(),
                None,
            ),
            ("materials/m.tex", vec![0u8; 64], Some(1 << 30)),
        ]),
    )
    .unwrap();
    let r = wallpaper_reads(&Project::load(d).unwrap()).unwrap();
    assert!(r.keys.contains("tint"), "{:?}", r.keys);
}

#[test]
fn real_material_bound_options_are_read() {
    use wallpapr_formats::reads::wallpaper_reads;
    use wallpapr_testdata::{require, wallpaper};
    let neon = Project::load(&require!(wallpaper("neon_sunset"))).unwrap();
    let r = wallpaper_reads(&neon).unwrap();
    assert!(
        r.keys.len() >= 5,
        "Neon Sunset reads its options in materials: {:?}",
        r.keys
    );
    let flag = Project::load(&require!(wallpaper("eagleflag"))).unwrap();
    let r = wallpaper_reads(&flag).unwrap();
    assert!(r.keys.contains("flagcolor1"), "{:?}", r.keys);
}

#[test]
fn package_index_with_too_many_entries_is_refused() {
    use wallpapr_formats::pkg::entry_names;
    // 100 001 empty-named entries: enough bytes to pass the size check.
    let count: u32 = 100_001;
    let mut pkg = Vec::new();
    pkg.extend_from_slice(&8u32.to_le_bytes());
    pkg.extend_from_slice(b"PKGV0001");
    pkg.extend_from_slice(&count.to_le_bytes());
    pkg.resize(pkg.len() + count as usize * 12, 0);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.pkg");
    std::fs::write(&path, &pkg).unwrap();
    assert!(entry_names(&path).is_err());
}

#[test]
fn several_entries_are_read_in_one_pass() {
    use wallpapr_formats::pkg::read_entries;
    let pkg = build_pkg(&[
        ("scene.json", b"{}".to_vec(), None),
        ("materials/a.json", b"{\"a\":1}".to_vec(), None),
        ("materials/a.tex", vec![7u8; 10], None),
        ("materials/b.json", b"{\"b\":2}".to_vec(), None),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.pkg");
    std::fs::write(&path, &pkg).unwrap();
    let got = read_entries(
        &path,
        &|name, _| name.starts_with("materials/") && name.ends_with(".json"),
        10,
    )
    .unwrap();
    let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["materials/a.json", "materials/b.json"]);
    assert_eq!(got[1].1, b"{\"b\":2}");
    assert_eq!(
        read_entries(&path, &|_, _| true, 2).unwrap().len(),
        2,
        "at most max"
    );
}

#[test]
fn decimal_choice_values_read_as_text() {
    let json = serde_json::json!({"general":{"properties":{
        "speed":{"type":"combo","value":0.5,
                 "options":[{"label":"Slow","value":0.5},{"label":"Fast","value":1.5}]}}}});
    let p = UserProperties::from_project_json(&json);
    let d = &p.defs["speed"];
    assert_eq!(d.default_value.as_string(), "0.5");
    assert!(
        d.choices
            .iter()
            .any(|c| c.value == d.default_value.as_string())
    );
}
