use std::path::{Path, PathBuf};
use std::time::Instant;

use wallpapr_render::LoadOptions;
use wallpapr_render::egl::HeadlessGl;
use wallpapr_testdata::{assets, require, wallpaper};
use wallpaprd::instances::Instances;
use wallpaprd::schedule::{ScreenView, group};

fn context() -> Option<HeadlessGl> {
    HeadlessGl::new(None)
        .map_err(|e| println!("skipped: no GL context ({e})"))
        .ok()
}

fn views(edp: Option<&Path>, hdmi: Option<&Path>) -> Vec<ScreenView> {
    vec![
        ScreenView {
            name: "eDP-1".into(),
            size: (1920, 1080),
            wallpaper: edp.map(PathBuf::from),
        },
        ScreenView {
            name: "HDMI-A-2".into(),
            size: (2560, 1440),
            wallpaper: hdmi.map(PathBuf::from),
        },
    ]
}

#[test]
fn apply_loads_and_shares() {
    let a = require!(assets());
    let gtr = require!(wallpaper("gtr"));
    let gl = require!(context());
    let mut inst = Instances::new(gl.gl()).unwrap();
    let opts = LoadOptions::default();
    let errors = inst.apply(
        gl.gl(),
        &group(&views(Some(&gtr), Some(&gtr))),
        Some(&a),
        &|_| opts.clone(),
    );
    assert!(errors.is_empty(), "{errors:?}");
    // Same shape: one render for both screens. The GT-R's picture has one
    // pixel per scene unit, so it is never drawn finer than 1920x1080.
    assert_eq!(inst.count(), 1);
    let id = inst.instance_of("eDP-1").unwrap();
    assert_eq!(inst.instance_of("HDMI-A-2"), Some(id));
    let drawn = inst.draw(gl.gl(), id, Instant::now(), 1.0).unwrap();
    assert_eq!((drawn.width, drawn.height), (1920, 1080));
    // The battery render scale still saves work after the cap.
    let drawn = inst.draw(gl.gl(), id, Instant::now(), 0.5).unwrap();
    assert_eq!((drawn.width, drawn.height), (960, 540));
    assert_eq!(gl.error(), None);
    inst.destroy(gl.gl());
}

#[test]
fn a_scene_that_keeps_every_pixel_gets_a_render_per_size() {
    let a = require!(assets());
    let beach = require!(wallpaper("beach"));
    let gl = require!(context());
    let mut inst = Instances::new(gl.gl()).unwrap();
    let opts = LoadOptions::default();
    let errors = inst.apply(
        gl.gl(),
        &group(&views(Some(&beach), Some(&beach))),
        Some(&a),
        &|_| opts.clone(),
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(inst.count(), 2);
    let small = inst.instance_of("eDP-1").unwrap();
    let big = inst.instance_of("HDMI-A-2").unwrap();
    assert_ne!(small, big);
    let drawn = inst.draw(gl.gl(), small, Instant::now(), 1.0).unwrap();
    assert_eq!((drawn.width, drawn.height), (1920, 1080));
    let drawn = inst.draw(gl.gl(), big, Instant::now(), 1.0).unwrap();
    assert_eq!((drawn.width, drawn.height), (2560, 1440));
    assert_eq!(gl.error(), None);
    inst.destroy(gl.gl());
}

#[test]
fn apply_drops_and_regroups() {
    let a = require!(assets());
    let gtr = require!(wallpaper("gtr"));
    let beach = require!(wallpaper("beach"));
    let gl = require!(context());
    let mut inst = Instances::new(gl.gl()).unwrap();
    let opts = LoadOptions::default();
    inst.apply(
        gl.gl(),
        &group(&views(Some(&gtr), Some(&gtr))),
        Some(&a),
        &|_| opts.clone(),
    );
    let first = inst.instance_of("eDP-1").unwrap();
    let errors = inst.apply(
        gl.gl(),
        &group(&views(Some(&gtr), Some(&beach))),
        Some(&a),
        &|_| opts.clone(),
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(inst.count(), 2);
    assert_eq!(
        inst.instance_of("eDP-1"),
        Some(first),
        "gtr is kept, not reloaded"
    );
    assert_ne!(inst.instance_of("HDMI-A-2"), Some(first));
    let drawn = inst.draw(gl.gl(), first, Instant::now(), 1.0).unwrap();
    assert_eq!((drawn.width, drawn.height), (1920, 1080));
    // The beach draws its own detail: every pixel of the big screen.
    let beach_id = inst.instance_of("HDMI-A-2").unwrap();
    let drawn = inst.draw(gl.gl(), beach_id, Instant::now(), 1.0).unwrap();
    assert_eq!((drawn.width, drawn.height), (2560, 1440));
    inst.apply(gl.gl(), &group(&views(Some(&gtr), None)), Some(&a), &|_| {
        opts.clone()
    });
    assert_eq!(inst.count(), 1);
    assert_eq!(inst.instance_of("HDMI-A-2"), None);
    assert_eq!(gl.error(), None);
    inst.destroy(gl.gl());
}

#[test]
fn failed_set_keeps_previous() {
    let a = require!(assets());
    let gtr = require!(wallpaper("gtr"));
    let beach = require!(wallpaper("beach"));
    let gl = require!(context());
    let empty = tempfile::tempdir().unwrap();
    let mut inst = Instances::new(gl.gl()).unwrap();
    let opts = LoadOptions::default();
    inst.apply(gl.gl(), &group(&views(Some(&gtr), None)), Some(&a), &|_| {
        opts.clone()
    });
    let before = inst.instance_of("eDP-1").unwrap();
    let err = inst
        .load(gl.gl(), &beach, Some(empty.path()), &opts)
        .unwrap_err();
    let msg = format!("{err:#}");
    assert!(
        msg.contains("missing") || msg.contains("not found"),
        "{msg}"
    );
    assert_eq!(inst.instance_of("eDP-1"), Some(before));
    assert_eq!(inst.count(), 1);
    let sheep = tempfile::tempdir().unwrap();
    std::fs::write(
        sheep.path().join("project.json"),
        r#"{"title":"Sheep","type":"application","file":"sheep.exe"}"#,
    )
    .unwrap();
    assert!(inst.load(gl.gl(), sheep.path(), Some(&a), &opts).is_err());
    assert_eq!(inst.count(), 1);
    inst.destroy(gl.gl());
}

#[test]
fn failed_draw_still_waits() {
    let a = require!(assets());
    // The beach keeps every pixel; a photo scene would be drawn at its
    // picture's size whatever the screen.
    let beach = require!(wallpaper("beach"));
    let gl = require!(context());
    let mut inst = Instances::new(gl.gl()).unwrap();
    let opts = LoadOptions::default();
    // Far beyond any GPU's texture limit, so the scene canvas cannot exist.
    let huge = vec![ScreenView {
        name: "huge".into(),
        size: (60000, 60000),
        wallpaper: Some(beach.clone()),
    }];
    let errors = inst.apply(gl.gl(), &group(&huge), Some(&a), &|_| opts.clone());
    assert!(errors.is_empty(), "{errors:?}");
    let id = inst.instance_of("huge").unwrap();
    let now = Instant::now();
    assert!(inst.due(id, now, 30));
    assert!(inst.draw(gl.gl(), id, now, 1.0).is_err());
    assert!(
        !inst.due(id, now, 30),
        "a failed draw must still wait a frame, or the loop spins"
    );
    let _ = gl.error();
    inst.destroy(gl.gl());
}

#[test]
fn a_screen_keeps_its_render_when_another_joins() {
    let a = require!(assets());
    let gtr = require!(wallpaper("gtr"));
    let beach = require!(wallpaper("beach"));
    let gl = require!(context());
    let mut inst = Instances::new(gl.gl()).unwrap();
    let opts = LoadOptions::default();
    inst.apply(
        gl.gl(),
        &group(&views(Some(&gtr), Some(&beach))),
        Some(&a),
        &|_| opts.clone(),
    );
    let laptop = inst.instance_of("eDP-1").unwrap();
    // The big screen switches to gtr too: both share the laptop screen's
    // render, which is kept, not reloaded.
    inst.apply(
        gl.gl(),
        &group(&views(Some(&gtr), Some(&gtr))),
        Some(&a),
        &|_| opts.clone(),
    );
    assert_eq!(inst.instance_of("eDP-1"), Some(laptop));
    assert_eq!(inst.instance_of("HDMI-A-2"), Some(laptop));
    inst.destroy(gl.gl());
}
