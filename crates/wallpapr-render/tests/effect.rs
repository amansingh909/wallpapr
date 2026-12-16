use wallpapr_formats::scene::{ObjectKind, Scene};
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::effect::EffectChain;
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::{Canvas, GlCaps};
use wallpapr_render::material::LoadCtx;
use wallpapr_render::textures::TextureCache;
use wallpapr_render::{Frame, LoadOptions, SceneRenderer};
use wallpapr_testdata::{assets, require, wallpaper};

fn context() -> Option<HeadlessGl> {
    HeadlessGl::new(None)
        .map_err(|e| println!("skipped: no GL context ({e})"))
        .ok()
}

#[test]
fn gtr_effects_build() {
    require!(assets());
    let gl = require!(context());
    let project = Project::load(&require!(wallpaper("gtr"))).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    let scene = Scene::parse(&vfs.read(&project.file).unwrap()).unwrap();
    let img = scene
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Image(i) => Some(i),
            _ => None,
        })
        .unwrap();
    let caps = GlCaps::query(gl.gl());
    let mut cache = TextureCache::default();
    let mut ctx = LoadCtx {
        gl: gl.gl(),
        vfs: &vfs,
        caps: &caps,
        cache: &mut cache,
        props: &project.properties,
    };
    let (mut chain, skipped) = EffectChain::load(&mut ctx, &img.effects);
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(chain.pass_counts(), vec![1, 1, 4]);
    // Named buffers are made when the chain first runs, at the declared
    // fraction of the layer size.
    let (w, h) = (1000u32, 400u32);
    chain.ensure_targets(gl.gl(), w, h).unwrap();
    let mut sizes = chain.target_sizes();
    sizes.sort();
    assert_eq!(
        sizes,
        vec![
            ("_rt_QuarterCompoBuffer1".to_string(), (250, 100)),
            ("_rt_QuarterCompoBuffer2".to_string(), (250, 100))
        ]
    );
    assert_eq!(gl.error(), None);
    chain.destroy(gl.gl());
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
fn gtr_effects_animate() {
    require!(assets());
    let gl = require!(context());
    let project = Project::load(&require!(wallpaper("gtr"))).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    let mut scene = SceneRenderer::load(
        gl.gl(),
        &project,
        &vfs,
        &LoadOptions {
            max_particles: Some(0),
            ..LoadOptions::default()
        },
    )
    .unwrap();
    assert!(
        scene
            .diagnostics()
            .skipped
            .iter()
            .all(|s| !s.what.contains("effect")),
        "{:?}",
        scene.diagnostics().skipped
    );
    let (w, h) = (640, 360);
    let target = Canvas::new(gl.gl(), w, h, false).unwrap();
    scene
        .render(gl.gl(), &frame(0, w, h), Some(target.fbo))
        .unwrap();
    let first = gl.read_rgba(Some(target.fbo), w, h);
    for i in 1..=20 {
        scene
            .render(gl.gl(), &frame(i, w, h), Some(target.fbo))
            .unwrap();
    }
    let later = gl.read_rgba(Some(target.fbo), w, h);
    assert_eq!(gl.error(), None);
    let d = mad(&first, &later);
    assert!(d > 1.0, "frames 0 and 20 differ by only {d}");
    scene.destroy(gl.gl());
    target.destroy(gl.gl());
}

#[test]
fn effect_canvases_capped() {
    require!(assets());
    let gl = require!(context());
    let project = Project::load(&require!(wallpaper("gtr"))).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    let mut scene = SceneRenderer::load(gl.gl(), &project, &vfs, &LoadOptions::default()).unwrap();
    scene.draw(gl.gl(), &frame(0, 2560, 1440)).unwrap();
    let sizes = scene.effect_canvas_sizes();
    assert!(!sizes.is_empty(), "gtr has effect layers");
    for (w, h) in &sizes {
        assert!(
            *w <= 2560 && *h <= 1080,
            "effect canvas {w}x{h} is larger than the layer's 2560x1080 scene units"
        );
    }
    assert_eq!(gl.error(), None);
    scene.destroy(gl.gl());
}
