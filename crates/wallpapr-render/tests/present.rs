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

fn frame(i: u64, w: u32, h: u32) -> Frame {
    let fx = (i as f32 * 0.2).fract();
    Frame {
        width: w,
        height: h,
        time: i as f64 * 0.25,
        delta: 1.0 / 30.0,
        frame: i,
        mouse: [w as f32 * (0.25 + 0.5 * fx), h as f32 * 0.5],
    }
}

fn load_gtr(gl: &HeadlessGl) -> SceneRenderer {
    let project = Project::load(&wallpaper("gtr").unwrap()).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    SceneRenderer::load(gl.gl(), &project, &vfs, &LoadOptions::default()).unwrap()
}

/// Runs the verify schedule and returns the last frame drawn.
fn draw_last(gl: &HeadlessGl, scene: &mut SceneRenderer, w: u32, h: u32) -> Drawn {
    for i in 0..39 {
        scene.draw(gl.gl(), &frame(i, w, h)).unwrap();
    }
    scene.draw(gl.gl(), &frame(39, w, h)).unwrap()
}

/// Reads a texture through a temporary framebuffer.
fn read_texture(gl: &HeadlessGl, tex: glow::Texture, w: u32, h: u32) -> image::RgbaImage {
    // SAFETY: the context is current and `tex` is a live w x h texture.
    unsafe {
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
    }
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

#[test]
fn present_same_size_is_exact() {
    require!(assets());
    require!(wallpaper("gtr"));
    let gl = require!(context());
    let (w, h) = (1280, 720);
    let mut scene = load_gtr(&gl);
    let presenter = Presenter::new(gl.gl()).unwrap();
    let drawn = draw_last(&gl, &mut scene, w, h);
    assert_eq!((drawn.width, drawn.height), (w, h));
    let mut source = read_texture(&gl, drawn.tex, w, h);
    // Screens are opaque: the presenter writes alpha 1.
    source.pixels_mut().for_each(|p| p.0[3] = 255);

    let target = Canvas::new(gl.gl(), w, h, false).unwrap();
    presenter.draw(gl.gl(), &drawn, Some(target.fbo), (w, h), false);
    let straight = gl.read_rgba(Some(target.fbo), w, h);
    assert!(
        straight == source,
        "unflipped present differs from the scene"
    );

    presenter.draw(gl.gl(), &drawn, Some(target.fbo), (w, h), true);
    let flipped = gl.read_rgba(Some(target.fbo), w, h);
    assert!(
        flipped == image::imageops::flip_vertical(&source),
        "flipped present is not the scene upside down"
    );
    assert_eq!(gl.error(), None);
    target.destroy(gl.gl());
    presenter.destroy(gl.gl());
    scene.destroy(gl.gl());
}

#[test]
fn present_scales_down() {
    require!(assets());
    require!(wallpaper("gtr"));
    let gl = require!(context());
    let mut big = load_gtr(&gl);
    let mut small = load_gtr(&gl);
    let presenter = Presenter::new(gl.gl()).unwrap();
    let drawn_big = draw_last(&gl, &mut big, 2560, 1440);
    let target = Canvas::new(gl.gl(), 1920, 1080, false).unwrap();
    presenter.draw(gl.gl(), &drawn_big, Some(target.fbo), (1920, 1080), false);
    let scaled = gl.read_rgba(Some(target.fbo), 1920, 1080);
    let drawn_small = draw_last(&gl, &mut small, 1920, 1080);
    let direct = read_texture(&gl, drawn_small.tex, 1920, 1080);
    let d = mad(&scaled, &direct);
    assert!(
        d <= 6.0,
        "scaled 2560x1440 differs from a 1920x1080 render by {d}"
    );
    assert_eq!(gl.error(), None);
    target.destroy(gl.gl());
    presenter.destroy(gl.gl());
    big.destroy(gl.gl());
    small.destroy(gl.gl());
}

#[test]
fn present_cover_crops() {
    let gl = require!(context());
    let (sw, sh) = (400u32, 100u32);
    let mut pixels = Vec::with_capacity((sw * sh * 4) as usize);
    for _y in 0..sh {
        for x in 0..sw {
            let c: [u8; 4] = match x {
                0..=49 => [255, 0, 0, 255],
                50..=349 => [0, 255, 0, 255],
                _ => [0, 0, 255, 255],
            };
            pixels.extend_from_slice(&c);
        }
    }
    let source = Canvas::new(gl.gl(), sw, sh, false).unwrap();
    // SAFETY: the context is current and the canvas texture is sw x sh RGBA8.
    unsafe {
        gl.gl().bind_texture(glow::TEXTURE_2D, Some(source.tex));
        gl.gl().tex_sub_image_2d(
            glow::TEXTURE_2D,
            0,
            0,
            0,
            sw as i32,
            sh as i32,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&pixels)),
        );
    }
    let drawn = Drawn {
        tex: source.tex,
        width: sw,
        height: sh,
    };
    let presenter = Presenter::new(gl.gl()).unwrap();
    let target = Canvas::new(gl.gl(), 200, 100, false).unwrap();
    presenter.draw(gl.gl(), &drawn, Some(target.fbo), (200, 100), false);
    let out = gl.read_rgba(Some(target.fbo), 200, 100);
    let not_green = out.pixels().filter(|p| p.0 != [0, 255, 0, 255]).count();
    assert_eq!(
        not_green, 0,
        "{not_green} pixels outside the cropped middle"
    );
    assert_eq!(gl.error(), None);
    target.destroy(gl.gl());
    source.destroy(gl.gl());
    presenter.destroy(gl.gl());
}
