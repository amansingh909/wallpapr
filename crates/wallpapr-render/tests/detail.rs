//! Photo scenes hold about one picture pixel per scene unit, so drawing
//! them finer only stretches the picture. They are drawn no finer than
//! that and scaled to the screen.

use std::path::{Path, PathBuf};

use glow::HasContext;
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::Canvas;
use wallpapr_render::{Drawn, Frame, LoadOptions, Presenter, SceneRenderer};
use wallpapr_testdata::{assets, require, wallpaper};

fn context() -> Option<HeadlessGl> {
    HeadlessGl::new(None)
        .map_err(|e| println!("skipped: no GL context ({e})"))
        .ok()
}

fn bundled(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../dist/scenes")
        .join(name)
}

fn load(gl: &HeadlessGl, dir: &Path) -> SceneRenderer {
    let project = Project::load(dir).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    SceneRenderer::load(gl.gl(), &project, &vfs, &LoadOptions::default()).unwrap()
}

fn frame(i: u64, w: u32, h: u32) -> Frame {
    Frame {
        width: w,
        height: h,
        time: i as f64 * 0.25,
        delta: 1.0 / 30.0,
        frame: i,
        mouse: [w as f32 * 0.5, h as f32 * 0.5],
    }
}

fn draw_last(gl: &HeadlessGl, scene: &mut SceneRenderer, w: u32, h: u32) -> Drawn {
    for i in 0..39 {
        scene.draw(gl.gl(), &frame(i, w, h)).unwrap();
    }
    scene.draw(gl.gl(), &frame(39, w, h)).unwrap()
}

fn read_texture(gl: &HeadlessGl, tex: glow::Texture, w: u32, h: u32) -> image::RgbaImage {
    // SAFETY: the context is current and `tex` is a live w x h texture.
    let mut img = unsafe {
        let fbo = gl.gl().create_framebuffer().unwrap();
        gl.gl().bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.gl().framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(tex),
            0,
        );
        let img = gl.read_rgba(Some(fbo), w, h);
        gl.gl().bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.gl().delete_framebuffer(fbo);
        img
    };
    img.pixels_mut().for_each(|p| p.0[3] = 255);
    img
}

fn mad(a: &image::RgbaImage, b: &image::RgbaImage) -> f32 {
    let sum: u64 = a
        .pixels()
        .zip(b.pixels())
        .map(|(p, q)| {
            (0..3)
                .map(|c| (p.0[c] as i32 - q.0[c] as i32).unsigned_abs() as u64)
                .sum::<u64>()
        })
        .sum();
    sum as f32 / (a.width() * a.height() * 3) as f32
}

/// Mean absolute 4-neighbour Laplacian of luminance: how much fine detail
/// a picture holds.
fn detail(img: &image::RgbaImage) -> f32 {
    let (w, h) = img.dimensions();
    let lum = |x: u32, y: u32| {
        let p = img.get_pixel(x, y).0;
        0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
    };
    let mut sum = 0.0f64;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let l = 4.0 * lum(x, y) - lum(x - 1, y) - lum(x + 1, y) - lum(x, y - 1) - lum(x, y + 1);
            sum += l.abs() as f64;
        }
    }
    (sum / ((w - 2) * (h - 2)) as f64) as f32
}

#[test]
fn photo_scenes_draw_no_finer_than_their_pictures() {
    require!(assets());
    let gtr = require!(wallpaper("gtr"));
    let itachi = require!(wallpaper("itachi_old"));
    let beach = require!(wallpaper("beach"));
    let gl = require!(context());
    let s = load(&gl, &gtr);
    assert_eq!(s.useful_size((2560, 1440)), (1920, 1080));
    assert_eq!(s.useful_size((1920, 1080)), (1920, 1080));
    assert_eq!(s.useful_size((1280, 720)), (1280, 720));
    // Past a 4:3 stretch the particles soften: 4K keeps every pixel.
    assert_eq!(s.useful_size((3840, 2160)), (3840, 2160));
    s.destroy(gl.gl());
    let s = load(&gl, &itachi);
    assert_eq!(s.useful_size((2560, 1440)), (1920, 1080));
    assert_eq!(s.useful_size((1440, 2560)), (1440, 2560));
    s.destroy(gl.gl());
    // A portrait crop of a 3840x2160 scene starts half a scene unit in:
    // drawn at one pixel per unit, every picture pixel would be blurred.
    if let Some(dir) = wallpaper("razer_bedroom") {
        let s = load(&gl, &dir);
        assert_eq!(s.useful_size((1440, 2560)), (1440, 2560));
        s.destroy(gl.gl());
    }
    // Layers that draw their own detail keep every pixel.
    for dir in [beach, bundled("dusk-hills")] {
        let s = load(&gl, &dir);
        assert_eq!(
            s.useful_size((2560, 1440)),
            (2560, 1440),
            "{}",
            dir.display()
        );
        s.destroy(gl.gl());
    }
}

#[test]
fn capped_photo_scenes_look_native_when_scaled_up() {
    require!(assets());
    let gl = require!(context());
    let presenter = Presenter::new(gl.gl()).unwrap();
    for (w, h) in [(2560, 1440), (3840, 2160), (1440, 2560)] {
        for name in [
            "gtr",
            "itachi_old",
            "itachi_fuji",
            "razer_bedroom",
            "razer_vortex",
            // shimmering_particles is capped too, but draws a blank picture
            // today, so it can show nothing here.
        ] {
            let Some(dir) = wallpaper(name) else {
                continue;
            };
            let mut native = load(&gl, &dir);
            let mut capped = load(&gl, &dir);
            let (cw, ch) = capped.useful_size((w, h));
            let full = draw_last(&gl, &mut native, w, h);
            let full = read_texture(&gl, full.tex, w, h);
            let small = draw_last(&gl, &mut capped, cw, ch);
            let target = Canvas::new(gl.gl(), w, h, false).unwrap();
            presenter.draw(gl.gl(), &small, Some(target.fbo), (w, h), false);
            let shown = gl.read_rgba(Some(target.fbo), w, h);
            let (ds, dn) = (detail(&shown), detail(&full));
            assert!(dn > 0.5, "{name}: the native picture is blank");
            let d = mad(&shown, &full);
            println!(
                "{name} on {w}x{h}: drawn {cw}x{ch}, detail {:.2} of native, difference {d:.2}",
                ds / dn.max(1e-6)
            );
            assert!(
                ds >= 0.9 * dn,
                "{name}: detail {ds} under 0.9 of native {dn}"
            );
            assert!(d <= 1.5, "{name}: differs from native by {d}");
            target.destroy(gl.gl());
            native.destroy(gl.gl());
            capped.destroy(gl.gl());
        }
    }
    assert_eq!(gl.error(), None);
    presenter.destroy(gl.gl());
}
