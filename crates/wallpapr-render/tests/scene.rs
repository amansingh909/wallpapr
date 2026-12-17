use std::path::Path;

use glow::HasContext;
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::camera::{Rect, cover_rect};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::Canvas;
use wallpapr_render::{Frame, LoadOptions, SceneRenderer};
use wallpapr_testdata::{assets, require, wallpaper};

#[test]
fn cover_rect_cases() {
    let close = |a: Rect, b: Rect| {
        (a.x - b.x).abs() < 1e-3
            && (a.y - b.y).abs() < 1e-3
            && (a.w - b.w).abs() < 1e-3
            && (a.h - b.h).abs() < 1e-3
    };
    let r = cover_rect((2560.0, 1080.0), (1920, 1080));
    assert!(
        close(
            r,
            Rect {
                x: 320.0,
                y: 0.0,
                w: 1920.0,
                h: 1080.0
            }
        ),
        "{r:?}"
    );
    let r = cover_rect((2560.0, 1080.0), (2560, 1440));
    assert!(
        close(
            r,
            Rect {
                x: 320.0,
                y: 0.0,
                w: 1920.0,
                h: 1080.0
            }
        ),
        "{r:?}"
    );
    let r = cover_rect((1920.0, 1080.0), (1920, 1080));
    assert!(
        close(
            r,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 1920.0,
                h: 1080.0
            }
        ),
        "{r:?}"
    );
    let r = cover_rect((1920.0, 1080.0), (1080, 1920));
    assert!(
        close(
            r,
            Rect {
                x: 656.25,
                y: 0.0,
                w: 607.5,
                h: 1080.0
            }
        ),
        "{r:?}"
    );
    let r = cover_rect((1920.0, 1080.0), (3840, 1080));
    assert!(
        close(
            r,
            Rect {
                x: 0.0,
                y: 270.0,
                w: 1920.0,
                h: 540.0
            }
        ),
        "{r:?}"
    );
    let r = cover_rect((2560.0, 1080.0), (1, 1));
    assert!(r.w > 0.0 && r.h > 0.0, "{r:?}");
}

/// A frame from the verify schedule.
fn frame(i: u64, w: u32, h: u32) -> Frame {
    let t = i as f64 * 0.25;
    let fx = (i as f32 * 0.2).fract();
    Frame {
        width: w,
        height: h,
        time: t,
        delta: 1.0 / 30.0,
        frame: i,
        mouse: [w as f32 * (0.25 + 0.5 * fx), h as f32 * 0.5],
    }
}

/// Renders `frames` frames of a wallpaper folder into a w x h canvas.
fn render(
    gl: &HeadlessGl,
    dir: &Path,
    w: u32,
    h: u32,
    frames: u64,
    opts: &LoadOptions,
) -> (image::RgbaImage, wallpapr_render::Diagnostics) {
    let project = Project::load(dir).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    let mut scene = SceneRenderer::load(gl.gl(), &project, &vfs, opts).unwrap();
    let target = Canvas::new(gl.gl(), w, h, false).unwrap();
    for i in 0..frames {
        scene
            .render(gl.gl(), &frame(i, w, h), Some(target.fbo))
            .unwrap();
    }
    let img = gl.read_rgba(Some(target.fbo), w, h);
    let diag = scene.diagnostics().clone();
    scene.destroy(gl.gl());
    target.destroy(gl.gl());
    (img, diag)
}

fn lit_fraction(img: &image::RgbaImage) -> f32 {
    let lit = img
        .pixels()
        .filter(|p| p.0[..3].iter().copied().max().unwrap_or(0) > 8)
        .count();
    lit as f32 / (img.width() * img.height()) as f32
}

fn context() -> Option<HeadlessGl> {
    HeadlessGl::new(None)
        .map_err(|e| println!("skipped: no GL context ({e})"))
        .ok()
}

#[test]
fn image_only_scenes_render() {
    require!(assets());
    let gl = require!(context());
    for name in ["beach", "deep_space", "eagleflag"] {
        let dir = require!(wallpaper(name));
        let (img, diag) = render(&gl, &dir, 1280, 720, 40, &LoadOptions::default());
        assert_eq!(gl.error(), None, "{name}");
        assert!(diag.skipped.is_empty(), "{name}: {:?}", diag.skipped);
        assert!(diag.layers > 0, "{name}");
        let lit = lit_fraction(&img);
        assert!(lit > 0.5, "{name}: only {lit} of the pixels are lit");
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &dest);
        } else {
            std::fs::copy(&p, &dest).unwrap();
        }
    }
}

#[test]
fn broken_shader_is_skipped() {
    require!(assets());
    let gl = require!(context());
    let src = require!(wallpaper("beach"));
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("beach");
    copy_dir(&src, &dir);
    // Point one image material at a shader that does not exist.
    let mut broken = None;
    for e in std::fs::read_dir(dir.join("materials")).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "json") {
            let text = std::fs::read_to_string(&p).unwrap();
            if text.contains("\"flowimage\"") {
                std::fs::write(&p, text.replacen("\"flowimage\"", "\"doesnotexist\"", 1)).unwrap();
                broken = Some(p);
                break;
            }
        }
    }
    assert!(broken.is_some(), "no flowimage material in beach");
    let (img, diag) = render(&gl, &dir, 640, 360, 4, &LoadOptions::default());
    assert_eq!(gl.error(), None);
    assert_eq!(diag.skipped.len(), 1, "{:?}", diag.skipped);
    assert!(
        diag.skipped[0].reason.contains("doesnotexist"),
        "{:?}",
        diag.skipped
    );
    assert!(lit_fraction(&img) > 0.5);
}

#[test]
fn odd_sizes_render() {
    require!(assets());
    let gl = require!(context());
    let dir = require!(wallpaper("gtr"));
    let opts = LoadOptions {
        max_particles: Some(0),
        ..LoadOptions::default()
    };
    for (w, h) in [(1, 1), (2560, 1440)] {
        let (img, _) = render(&gl, &dir, w, h, 2, &opts);
        assert_eq!(img.dimensions(), (w, h));
        assert_eq!(gl.error(), None, "{w}x{h}");
    }
    // The default framebuffer is never touched by offscreen rendering.
    unsafe { gl.gl().bind_framebuffer(glow::FRAMEBUFFER, None) };
}

#[test]
fn three_d_models_are_reported_as_unsupported() {
    require!(assets());
    let gl = require!(context());
    let project = Project::load(&require!(wallpaper("fantasticcar"))).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    let err = match SceneRenderer::load(gl.gl(), &project, &vfs, &LoadOptions::default()) {
        Ok(s) => {
            let d = s.diagnostics().clone();
            s.destroy(gl.gl());
            panic!("a 3D scene loaded: {d:?}");
        }
        Err(e) => format!("{e:#}"),
    };
    assert!(err.contains("3D models"), "{err}");
}

#[test]
fn particle_speed_scales_time() {
    require!(assets());
    let gl = require!(HeadlessGl::new(None).ok());
    let project = Project::load(&require!(wallpaper("gtr"))).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    let elapsed = |speed: f32| {
        let opts = LoadOptions {
            particle_speed: speed,
            ..LoadOptions::default()
        };
        let mut scene = SceneRenderer::load(gl.gl(), &project, &vfs, &opts).unwrap();
        for i in 0..30 {
            let f = Frame {
                width: 320,
                height: 180,
                time: i as f64 / 30.0,
                delta: 1.0 / 30.0,
                frame: i,
                mouse: [160.0, 90.0],
            };
            scene.draw(gl.gl(), &f).unwrap();
        }
        let e = scene.particle_elapsed();
        scene.destroy(gl.gl());
        e
    };
    let (normal, slow) = (elapsed(1.0), elapsed(0.25));
    assert_eq!(normal.len(), slow.len());
    assert!(!normal.is_empty());
    for (n, s) in normal.iter().zip(&slow) {
        // One second of frames: the slow systems advance a quarter second.
        assert!(((n - s) - 0.75).abs() < 0.02, "normal {n} slow {s}");
    }
    assert_eq!(LoadOptions::default().particle_speed, 1.0);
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

#[test]
fn options_change_what_is_drawn() {
    require!(assets());
    let gl = require!(context());
    let dir = require!(wallpaper("itachi_fuji"));
    let (plain, _) = render(&gl, &dir, 480, 270, 12, &LoadOptions::default());
    let off = LoadOptions {
        options: [
            ("snow".to_string(), serde_json::json!(false)),
            ("leaves".to_string(), serde_json::json!(false)),
        ]
        .into(),
        ..LoadOptions::default()
    };
    let (changed, _) = render(&gl, &dir, 480, 270, 12, &off);
    assert!(mean_difference(&plain, &changed) > 0.0);
}

#[test]
fn effect_size_changes_only_its_effect() {
    require!(assets());
    let gl = require!(context());
    let dir = require!(wallpaper("gtr"));
    let (plain, _) = render(&gl, &dir, 480, 270, 12, &LoadOptions::default());
    let sized = |name: &str| LoadOptions {
        effect_sizes: [(name.to_string(), 3.0)].into(),
        ..LoadOptions::default()
    };
    let (bigger, _) = render(&gl, &dir, 480, 270, 12, &sized("Rain refractive"));
    assert!(mean_difference(&plain, &bigger) > 0.0);
    let (same, _) = render(&gl, &dir, 480, 270, 12, &sized("No such effect"));
    assert_eq!(plain.as_raw(), same.as_raw());
}
