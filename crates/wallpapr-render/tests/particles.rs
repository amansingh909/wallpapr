use std::path::Path;

use glam::Mat4;
use wallpapr_formats::particle::ParticleDef;
use wallpapr_formats::scene::{ObjectKind, Scene};
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::GlCaps;
use wallpapr_render::material::LoadCtx;
use wallpapr_render::particles::Particles;
use wallpapr_render::textures::TextureCache;
use wallpapr_testdata::{assets, require};

fn context() -> Option<HeadlessGl> {
    HeadlessGl::new(None)
        .map_err(|e| println!("skipped: no GL context ({e})"))
        .ok()
}

/// A wallpaper folder with one particle object using `def_json`.
fn particle_wallpaper(dir: &Path, def_json: &str) {
    std::fs::create_dir_all(dir.join("particles")).unwrap();
    std::fs::create_dir_all(dir.join("materials")).unwrap();
    std::fs::write(dir.join("materials/dot.json"), r#"{"passes":[{"shader":"genericparticle","blending":"translucent","textures":["util/white"]}]}"#).unwrap();
    std::fs::write(
        dir.join("project.json"),
        r#"{"type":"scene","file":"scene.json","title":"p"}"#,
    )
    .unwrap();
    std::fs::write(dir.join("particles/p.json"), def_json).unwrap();
    std::fs::write(
        dir.join("scene.json"),
        r#"{"general":{"orthogonalprojection":{"width":1920,"height":1080}},
            "objects":[{"id":1,"name":"dots","particle":"particles/p.json","origin":"960 540 0"}]}"#,
    )
    .unwrap();
}

fn try_load(
    gl: &HeadlessGl,
    dir: &Path,
) -> anyhow::Result<(Particles, Vec<wallpapr_render::Skipped>)> {
    let project = Project::load(dir).unwrap();
    let vfs = Vfs::new(&project, assets()).unwrap();
    let scene = Scene::parse(&vfs.read("scene.json").unwrap()).unwrap();
    let obj = &scene.objects[0];
    let ObjectKind::Particle(p) = &obj.kind else {
        panic!()
    };
    let def = ParticleDef::parse(&vfs.read(p.particle_path.as_deref().unwrap()).unwrap()).unwrap();
    let caps = GlCaps::query(gl.gl());
    let mut cache = TextureCache::default();
    let mut ctx = LoadCtx {
        gl: gl.gl(),
        vfs: &vfs,
        caps: &caps,
        cache: &mut cache,
        props: &project.properties,
    };
    let (mut p, skipped) = Particles::load(&mut ctx, obj, &def, 11, None)?;
    p.set_world(Mat4::from_translation(glam::Vec3::new(960.0, 540.0, 0.0)));
    Ok((p, skipped))
}

fn load(gl: &HeadlessGl, dir: &Path) -> (Particles, Vec<wallpapr_render::Skipped>) {
    try_load(gl, dir).unwrap()
}

const SIMPLE: &str = r#"{"material":"materials/dot.json","maxcount":100,
    "emitter":[{"name":"sphererandom","rate":10,"distancemax":50}],
    "initializer":[{"name":"lifetimerandom","min":1,"max":1},{"name":"sizerandom","min":10,"max":20},
                   {"name":"velocityrandom","min":"-20 -20 0","max":"20 20 0"}],
    "operator":[{"name":"movement"},{"name":"alphafade"}],
    "renderer":[{"name":"sprite"}]}"#;

#[test]
fn sim_is_deterministic() {
    require!(assets());
    let gl = require!(context());
    let tmp = tempfile::tempdir().unwrap();
    particle_wallpaper(tmp.path(), SIMPLE);
    let (mut a, _) = load(&gl, tmp.path());
    let (mut b, _) = load(&gl, tmp.path());
    for _ in 0..100 {
        a.update(1.0 / 30.0, [960.0, 540.0]);
        b.update(1.0 / 30.0, [960.0, 540.0]);
    }
    let n = a.sys.active_count();
    assert!(n > 0);
    assert_eq!(n, b.sys.active_count());
    assert_eq!(a.sys.pos[..n], b.sys.pos[..n]);
    a.destroy(gl.gl());
    b.destroy(gl.gl());
}

#[test]
fn rate_and_lifetime() {
    require!(assets());
    let gl = require!(context());
    let tmp = tempfile::tempdir().unwrap();
    particle_wallpaper(tmp.path(), SIMPLE);
    let (mut sys, skipped) = load(&gl, tmp.path());
    assert!(skipped.is_empty(), "{skipped:?}");
    for _ in 0..150 {
        sys.update(1.0 / 30.0, [960.0, 540.0]);
    }
    let alive = sys.sys.active_count();
    assert!(
        (8..=12).contains(&alive),
        "{alive} particles alive after 5 s"
    );
    sys.destroy(gl.gl());
}

#[test]
fn unknown_pieces_are_reported() {
    require!(assets());
    let gl = require!(context());
    let tmp = tempfile::tempdir().unwrap();
    let def = SIMPLE.replace(
        r#"{"name":"alphafade"}"#,
        r#"{"name":"alphafade"},{"name":"frobnicate"}"#,
    );
    particle_wallpaper(tmp.path(), &def);
    let (sys, skipped) = load(&gl, tmp.path());
    assert!(
        skipped.iter().any(|s| s.what.contains("frobnicate")),
        "{skipped:?}"
    );
    sys.destroy(gl.gl());
}

#[test]
fn missing_particle_material_is_an_error() {
    require!(assets());
    let gl = require!(context());
    let tmp = tempfile::tempdir().unwrap();
    particle_wallpaper(
        tmp.path(),
        &SIMPLE.replace("materials/dot.json", "materials/nope.json"),
    );
    let err = match try_load(&gl, tmp.path()) {
        Ok(_) => panic!("loaded without its material"),
        Err(e) => e,
    };
    let missing = err.chain().any(|c| {
        matches!(
            c.downcast_ref::<wallpapr_formats::FormatError>(),
            Some(wallpapr_formats::FormatError::Missing { .. })
        )
    });
    assert!(missing, "{err:#}");
}

#[test]
fn unknown_pieces_and_unsupported_renderers_are_listed() {
    require!(assets());
    let gl = require!(context());
    let tmp = tempfile::tempdir().unwrap();
    let def = SIMPLE
        .replace(
            r#"{"name":"alphafade"}"#,
            r#"{"name":"alphafade"},{"name":"collisionplane"},{"name":"collisionsphere"}"#,
        )
        .replace(
            r#"{"name":"lifetimerandom","min":1,"max":1}"#,
            r#"{"name":"lifetimerandom","min":1,"max":1},{"name":"hsvcolorrandom"}"#,
        )
        .replace(
            r#""renderer":[{"name":"sprite"}]"#,
            r#""renderer":[{"name":"rope"}]"#,
        );
    particle_wallpaper(tmp.path(), &def);
    let (sys, skipped) = load(&gl, tmp.path());
    let text = format!("{skipped:?}");
    assert!(
        text.contains("rope"),
        "ropes are drawn as sprites for now: {text}"
    );
    // Pieces the reader does not know are not run, so they are listed.
    for not_run in ["collisionsphere", "hsvcolorrandom"] {
        assert!(text.contains(not_run), "{not_run} does not run: {text}");
    }
    assert!(
        !text.contains("collisionplane"),
        "collisionplane runs in the simulator but was reported: {text}"
    );
    sys.destroy(gl.gl());
}
