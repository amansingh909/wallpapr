//! Particles drawn with Wallpaper Engine's own genericparticle shader.

use std::path::Path;

use glam::{Mat4, Vec2, Vec3};
use wallpapr_formats::particle::ParticleDef;
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::camera::{Rect, projection};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::{Canvas, GlCaps};
use wallpapr_render::material::{DrawUniforms, LoadCtx};
use wallpapr_render::particles::Particles;
use wallpapr_render::particles::system::ResolvedInstanceOverride;
use wallpapr_render::textures::TextureCache;
use wallpapr_testdata::{assets, require};

fn context() -> Option<HeadlessGl> {
    HeadlessGl::new(None)
        .map_err(|e| println!("skipped: no GL context ({e})"))
        .ok()
}

/// A wallpaper folder with one particle material.
fn folder(dir: &Path, material: &str) {
    std::fs::create_dir_all(dir.join("materials")).unwrap();
    std::fs::write(dir.join("materials/dot.json"), material).unwrap();
    std::fs::write(
        dir.join("project.json"),
        r#"{"type":"scene","file":"scene.json","title":"p"}"#,
    )
    .unwrap();
}

fn material(shader: &str, combos: &str, texture: &str, blending: &str) -> String {
    format!(
        r#"{{"passes":[{{"shader":"{shader}","blending":"{blending}","combos":{{{combos}}},"textures":["{texture}"]}}]}}"#
    )
}

/// One particle at the system's origin, spawned on the first step.
fn one(size: f32, renderer: &str, velocity: &str) -> ParticleDef {
    ParticleDef::parse(
        format!(
            r#"{{"material":"materials/dot.json","maxcount":1,
                "emitter":[{{"name":"sphererandom","rate":1000,"distancemax":0}}],
                "initializer":[{{"name":"lifetimerandom","min":100,"max":100}},
                               {{"name":"sizerandom","min":{size},"max":{size}}},
                               {{"name":"velocityrandom","min":"{velocity}","max":"{velocity}"}}],
                "renderer":[{renderer}]}}"#
        )
        .as_bytes(),
    )
    .unwrap()
}

fn load(gl: &HeadlessGl, dir: &Path, def: &ParticleDef) -> anyhow::Result<Particles> {
    let project = Project::load(dir).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    let caps = GlCaps::query(gl.gl());
    let mut cache = TextureCache::default();
    let mut ctx = LoadCtx {
        gl: gl.gl(),
        vfs: &vfs,
        caps: &caps,
        cache: &mut cache,
        props: &project.properties,
    };
    Particles::load_def(&mut ctx, def, &ResolvedInstanceOverride::default(), 5, None)
}

/// Draws the system centred in a `side` x `side` scene and returns the
/// picture, top row first.
fn draw(gl: &HeadlessGl, p: &mut Particles, side: u32, steps: usize) -> image::RgbaImage {
    let s = side as f32;
    p.set_world(Mat4::from_translation(Vec3::new(s / 2.0, s / 2.0, 0.0)));
    for _ in 0..steps {
        p.update(1.0 / 30.0, [0.0, 0.0]);
    }
    let canvas = Canvas::new(gl.gl(), side, side, false).unwrap();
    canvas.clear(gl.gl(), [0.0, 0.0, 0.0, 1.0]);
    let view_proj = projection(Rect {
        x: 0.0,
        y: 0.0,
        w: s,
        h: s,
    });
    let base = DrawUniforms {
        mvp: view_proj,
        model: Mat4::IDENTITY,
        view_proj,
        time: 0.0,
        frametime: 1.0 / 30.0,
        daytime: 0.5,
        pointer: [0.5, 0.5],
        target_size: (side, side),
        color: [1.0, 1.0, 1.0],
        alpha: 1.0,
        brightness: 1.0,
        texture_sizes: [(0, 0); 8],
        effect_projection_inverse: Mat4::IDENTITY,
    };
    canvas.bind(gl.gl());
    p.draw(
        gl.gl(),
        &base,
        Vec2::new(s / 2.0, s / 2.0),
        None,
        (side, side),
        &Default::default(),
    );
    let img = gl.read_rgba(Some(canvas.fbo), side, side);
    canvas.destroy(gl.gl());
    img
}

/// Width and height of the lit area (any channel above 128).
fn lit_box(img: &image::RgbaImage) -> (u32, u32) {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p.0[..3].iter().any(|&c| c > 128) {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x0 == u32::MAX {
        (0, 0)
    } else {
        (x1 - x0 + 1, y1 - y0 + 1)
    }
}

#[test]
fn single_particle_footprint() {
    require!(assets());
    let gl = require!(context());
    let dir = tempfile::tempdir().unwrap();
    folder(
        dir.path(),
        &material("genericparticle", "", "util/white", "translucent"),
    );
    let mut p = load(
        &gl,
        dir.path(),
        &one(100.0, r#"{"name":"sprite"}"#, "0 0 0"),
    )
    .unwrap();
    let img = draw(&gl, &mut p, 400, 2);
    let (w, h) = lit_box(&img);
    // A size of 100 draws 50 wide: Wallpaper Engine draws particles half as
    // wide as their size value (linux-wallpaperengine does the same, and the
    // GT-R preview's exhaust smoke matches it).
    assert!(
        (47..=53).contains(&w) && (47..=53).contains(&h),
        "lit area {w}x{h}"
    );
    assert_eq!(gl.error(), None);
    p.destroy(gl.gl());
}

#[test]
fn trail_points_along_velocity() {
    require!(assets());
    let gl = require!(context());
    let dir = tempfile::tempdir().unwrap();
    folder(
        dir.path(),
        &material("genericparticle", "", "util/white", "translucent"),
    );
    let trail = r#"{"name":"spritetrail","length":1,"maxlength":200,"minlength":0}"#;
    let mut p = load(&gl, dir.path(), &one(20.0, trail, "300 0 0")).unwrap();
    let img = draw(&gl, &mut p, 600, 1);
    let (w, h) = lit_box(&img);
    assert!(w > 3 * h && w > 100, "lit area {w}x{h}");
    p.destroy(gl.gl());
}

#[test]
fn all_particle_combos_compile() {
    require!(assets());
    let gl = require!(context());
    let trail = r#"{"name":"spritetrail","length":1,"maxlength":200,"minlength":0}"#;
    for (combos, texture, renderer) in [
        ("", "util/white", r#"{"name":"sprite"}"#),
        (r#""REFRACT":1"#, "particle/halo_6", r#"{"name":"sprite"}"#),
        ("", "util/white", trail),
        ("", "particle/smoke/smoke1", r#"{"name":"sprite"}"#),
        (r#""REFRACT":1"#, "particle/smoke/smoke1", trail),
    ] {
        let dir = tempfile::tempdir().unwrap();
        folder(
            dir.path(),
            &material("genericparticle", combos, texture, "translucent"),
        );
        let p = load(&gl, dir.path(), &one(50.0, renderer, "10 0 0"))
            .unwrap_or_else(|e| panic!("{combos} {texture} {renderer}: {e:#}"));
        p.destroy(gl.gl());
    }
}

#[test]
fn broken_particle_material_is_skipped() {
    require!(assets());
    let gl = require!(context());
    let dir = tempfile::tempdir().unwrap();
    folder(
        dir.path(),
        &material("nosuchshader", "", "util/white", "translucent"),
    );
    let err = load(&gl, dir.path(), &one(10.0, r#"{"name":"sprite"}"#, "0 0 0"))
        .err()
        .expect("a missing shader fails to load");
    assert!(format!("{err:#}").contains("nosuchshader"), "{err:#}");
}

#[test]
fn sprite_sheet_frame_size_in_uv() {
    use wallpapr_formats::tex::TexFile;
    use wallpapr_render::particles::draw::sprite_render_var;
    let a = require!(assets());
    let bytes = std::fs::read(a.join("materials/particle/smoke/smoke2.tex")).unwrap();
    let t = TexFile::parse(&bytes).unwrap();
    // smoke2 is an 8 x 8 sheet of square frames.
    let v = sprite_render_var(&t.frames, t.image_size, (1.0, 1.0));
    assert_eq!(v, [0.125, 0.125, 64.0, 1.0]);
}

#[test]
fn size_scale_shrinks_footprint() {
    require!(assets());
    let gl = require!(context());
    let dir = tempfile::tempdir().unwrap();
    folder(
        dir.path(),
        &material("genericparticle", "", "util/white", "translucent"),
    );
    let mut p = load(
        &gl,
        dir.path(),
        &one(100.0, r#"{"name":"sprite"}"#, "0 0 0"),
    )
    .unwrap();
    p.set_size_scale(0.5);
    let img = draw(&gl, &mut p, 400, 2);
    let (w, h) = lit_box(&img);
    // Size 100 draws 50 wide; at half scale 25.
    assert!(
        (22..=28).contains(&w) && (22..=28).contains(&h),
        "lit area {w}x{h}"
    );
    p.destroy(gl.gl());
}
