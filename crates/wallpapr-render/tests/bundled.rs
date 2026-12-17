//! The scenes that ship with Wallpapr play with no Wallpaper Engine files.

use std::path::{Path, PathBuf};

use wallpapr_formats::reads::wallpaper_reads;
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::Canvas;
use wallpapr_render::{Frame, LoadOptions, SceneRenderer};
use wallpapr_testdata::require;

const SCENES: [(&str, &str); 3] = [
    ("night-road", "Stars"),
    ("sunset-sail", "Sparkles"),
    ("aurora-lake", "Snow"),
];

fn scenes() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/scenes")
}

fn context() -> Option<HeadlessGl> {
    HeadlessGl::new(None).ok()
}

/// The frame at `seconds`, stepping the scene at 30 frames a second.
fn render_at(
    gl: &HeadlessGl,
    dir: &Path,
    w: u32,
    h: u32,
    seconds: f64,
) -> (image::RgbaImage, Vec<String>) {
    let project = Project::load(dir).unwrap();
    let vfs = Vfs::new(&project, None).unwrap();
    let mut scene = SceneRenderer::load(gl.gl(), &project, &vfs, &LoadOptions::default()).unwrap();
    let target = Canvas::new(gl.gl(), w, h, false).unwrap();
    let steps = (seconds * 30.0).round() as u64;
    for i in 0..=steps {
        let f = Frame {
            width: w,
            height: h,
            time: i as f64 / 30.0,
            delta: 1.0 / 30.0,
            frame: i,
            mouse: [w as f32 / 2.0, h as f32 / 2.0],
        };
        scene.render(gl.gl(), &f, Some(target.fbo)).unwrap();
    }
    let img = gl.read_rgba(Some(target.fbo), w, h);
    let skipped = scene
        .diagnostics()
        .skipped
        .iter()
        .map(|s| format!("{s:?}"))
        .collect();
    scene.destroy(gl.gl());
    target.destroy(gl.gl());
    (img, skipped)
}

fn mean_difference(a: &image::RgbaImage, b: &image::RgbaImage) -> f64 {
    let total: u64 = a
        .as_raw()
        .iter()
        .zip(b.as_raw())
        .map(|(x, y)| x.abs_diff(*y) as u64)
        .sum();
    total as f64 / a.as_raw().len() as f64
}

/// How many pixels differ by more than 16 levels in some channel.
fn changed_pixels(a: &image::RgbaImage, b: &image::RgbaImage) -> usize {
    a.pixels()
        .zip(b.pixels())
        .filter(|(x, y)| x.0.iter().zip(y.0.iter()).any(|(p, q)| p.abs_diff(*q) > 16))
        .count()
}

/// Share of an edge's pixels that are not black.
fn lit(img: &image::RgbaImage, pixels: impl Iterator<Item = (u32, u32)>) -> f64 {
    let (mut n, mut on) = (0u32, 0u32);
    for (x, y) in pixels {
        n += 1;
        if img.get_pixel(x, y).0[..3].iter().any(|c| *c > 8) {
            on += 1;
        }
    }
    on as f64 / n as f64
}

#[test]
fn bundled_scenes_play_without_wallpaper_engine() {
    let gl = require!(context());
    for (name, effect) in SCENES {
        let dir = scenes().join(name);
        let project = Project::load(&dir).unwrap();
        assert_eq!(
            wallpaper_reads(&project).unwrap().effects,
            [effect],
            "{name}"
        );
        let (start, skipped) = render_at(&gl, &dir, 960, 540, 0.0);
        assert!(skipped.is_empty(), "{name} skipped {skipped:?}");
        let (later, _) = render_at(&gl, &dir, 960, 540, 3.0);
        let moved = changed_pixels(&start, &later);
        println!(
            "{name}: {moved} pixels move in 3 s (mean {:.3})",
            mean_difference(&start, &later)
        );
        assert!(moved > 200, "{name} barely moves: {moved} pixels");
        for (w, h) in [(2560, 1080), (1024, 768)] {
            let (img, _) = render_at(&gl, &dir, w, h, 0.5);
            let edges = [
                lit(&img, (0..w).map(|x| (x, 0))),
                lit(&img, (0..w).map(|x| (x, h - 1))),
                lit(&img, (0..h).map(|y| (0, y))),
                lit(&img, (0..h).map(|y| (w - 1, y))),
            ];
            assert!(
                edges.iter().all(|e| *e > 0.9),
                "{name} at {w}x{h} has bare edges: {edges:?}"
            );
        }
        assert_eq!(gl.error(), None, "{name}");
    }
}

#[test]
fn shared_shaders_are_identical() {
    let mut seen: std::collections::HashMap<String, (String, Vec<u8>)> = Default::default();
    for (name, _) in SCENES {
        let dir = scenes().join(name).join("shaders");
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            let bytes = std::fs::read(e.path()).unwrap();
            match seen.get(&file) {
                Some((first, b)) => {
                    assert_eq!(b, &bytes, "{file} differs between {first} and {name}")
                }
                None => {
                    seen.insert(file, (name.to_string(), bytes));
                }
            }
        }
    }
    assert!(
        seen.contains_key("wallpapr_image.frag") && seen.contains_key("wallpapr_particle.vert")
    );
}

/// One freshly loaded frame at `time`.
fn one_frame(gl: &HeadlessGl, dir: &Path, time: f64) -> image::RgbaImage {
    let project = Project::load(dir).unwrap();
    let vfs = Vfs::new(&project, None).unwrap();
    let mut scene = SceneRenderer::load(gl.gl(), &project, &vfs, &LoadOptions::default()).unwrap();
    let target = Canvas::new(gl.gl(), 960, 540, false).unwrap();
    let f = Frame {
        width: 960,
        height: 540,
        time,
        delta: 1.0 / 30.0,
        frame: 0,
        mouse: [480.0, 270.0],
    };
    scene.render(gl.gl(), &f, Some(target.fbo)).unwrap();
    let img = gl.read_rgba(Some(target.fbo), 960, 540);
    scene.destroy(gl.gl());
    target.destroy(gl.gl());
    img
}

#[test]
fn scenes_loop_across_the_hourly_restart() {
    // Wallpapr restarts animation time every hour; the step from the last
    // frame of the hour to time 0 must look like any other frame step.
    let gl = require!(context());
    for (name, _) in SCENES {
        let dir = scenes().join(name);
        let step = changed_pixels(
            &one_frame(&gl, &dir, 0.0),
            &one_frame(&gl, &dir, 1.0 / 30.0),
        );
        let wrap = changed_pixels(
            &one_frame(&gl, &dir, 3600.0 - 1.0 / 30.0),
            &one_frame(&gl, &dir, 0.0),
        );
        assert!(
            wrap <= (step * 3).max(300),
            "{name} jumps at the hour: {wrap} pixels (a frame step: {step})"
        );
    }
}

#[test]
fn bundled_textures_clamp_at_their_edges() {
    for (name, _) in SCENES {
        let dir = scenes().join(name).join("materials");
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            if e.path().extension().is_some_and(|x| x == "tex") {
                let b = std::fs::read(e.path()).unwrap();
                let flags = u32::from_le_bytes(b[22..26].try_into().unwrap());
                assert!(
                    flags & 2 != 0,
                    "{} repeats at its edges",
                    e.path().display()
                );
            }
        }
    }
}

#[test]
fn shaders_hold_no_painting_internals() {
    for (name, _) in SCENES {
        for e in std::fs::read_dir(scenes().join(name).join("shaders"))
            .unwrap()
            .flatten()
        {
            let text = std::fs::read_to_string(e.path()).unwrap().to_lowercase();
            for word in ["2048", "1152", "square"] {
                assert!(
                    !text.contains(word),
                    "{} mentions {word}",
                    e.path().display()
                );
            }
        }
    }
}
