use std::collections::BTreeSet;

use wallpapr_formats::particle::{
    ParticleDef, ParticleEmitter, ParticleOperator, ParticleRenderer,
};
use wallpapr_formats::scene::{ObjectKind, Scene};
use wallpapr_formats::{Project, Vfs};
use wallpapr_testdata::{assets, require, wallpaper};

fn particle_defs(name: &str) -> Option<Vec<ParticleDef>> {
    let project = Project::load(&wallpaper(name)?).unwrap();
    let vfs = Vfs::new(&project, Some(assets()?)).unwrap();
    let scene = Scene::parse(&vfs.read(&project.file).unwrap()).unwrap();
    let mut out = Vec::new();
    for obj in &scene.objects {
        if let ObjectKind::Particle(p) = &obj.kind {
            let path = p.particle_path.as_deref().unwrap();
            out.push(
                ParticleDef::parse(&vfs.read(path).unwrap())
                    .unwrap_or_else(|e| panic!("{path}: {e}")),
            );
        }
    }
    Some(out)
}

#[test]
fn gtr_particles_parse() {
    let defs = require!(particle_defs("gtr"));
    assert_eq!(defs.len(), 6);
    let renderers: Vec<&ParticleRenderer> = defs.iter().flat_map(|d| &d.renderers).collect();
    assert_eq!(
        renderers
            .iter()
            .filter(|r| matches!(r, ParticleRenderer::Sprite { .. }))
            .count(),
        5
    );
    assert_eq!(
        renderers
            .iter()
            .filter(|r| matches!(r, ParticleRenderer::SpriteTrail { .. }))
            .count(),
        1
    );
    let emitters: Vec<&ParticleEmitter> = defs.iter().flat_map(|d| &d.emitters).collect();
    assert_eq!(
        emitters
            .iter()
            .filter(|e| matches!(e, ParticleEmitter::SphereRandom(_)))
            .count(),
        5
    );
    assert_eq!(
        emitters
            .iter()
            .filter(|e| matches!(e, ParticleEmitter::BoxRandom(_)))
            .count(),
        2
    );
    let inits: BTreeSet<&str> = defs
        .iter()
        .flat_map(|d| &d.initializers)
        .map(|i| i.name())
        .collect();
    let want: BTreeSet<&str> = [
        "lifetimerandom",
        "sizerandom",
        "velocityrandom",
        "colorrandom",
        "turbulentvelocityrandom",
        "rotationrandom",
        "alpharandom",
        "angularvelocityrandom",
    ]
    .into();
    assert_eq!(inits, want);
    let ops: BTreeSet<&str> = defs
        .iter()
        .flat_map(|d| &d.operators)
        .map(|o| o.name())
        .collect();
    assert_eq!(
        ops,
        ["movement", "alphafade", "sizechange", "angularmovement"].into()
    );
    for d in &defs {
        assert!(!d.material.is_empty());
        assert!(d.raw.is_object());
    }
}

#[test]
fn phase1_particles_have_no_unknown_pieces() {
    for name in ["gtr", "itachi_old"] {
        for d in require!(particle_defs(name)) {
            let unknown: Vec<String> = d.unknown_pieces().collect();
            assert!(unknown.is_empty(), "{name}: {unknown:?}");
        }
    }
}

#[test]
fn unknown_operator_kept() {
    let def =
        ParticleDef::parse(br#"{"material":"m.json","operator":[{"name":"frobnicate","x":1}]}"#)
            .unwrap();
    match &def.operators[..] {
        [ParticleOperator::Unknown { name, .. }] => assert_eq!(name, "frobnicate"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        def.unknown_pieces().collect::<Vec<_>>(),
        ["operator frobnicate"]
    );
}

#[test]
fn missing_fields_get_defaults() {
    let def = ParticleDef::parse(
        br#"{"material":"m.json","emitter":[{"name":"sphererandom","speedmin":5}],
             "initializer":[{"name":"lifetimerandom"},{"name":"sizerandom"},{"name":"alpharandom"},
                            {"name":"colorrandom","min":"255 0 0"}],
             "operator":[{"name":"sizechange"}],
             "renderer":[{"name":"spritetrail"}]}"#,
    )
    .unwrap();
    assert_eq!(def.max_count, 60);
    let ParticleEmitter::SphereRandom(e) = &def.emitters[0] else {
        panic!()
    };
    // An emitter without a rate emits 5 per second (kabe's default).
    assert_eq!((e.rate, e.speedmin, e.speedmax), (5.0, 5.0, 5.0));
    use wallpapr_formats::particle::ParticleInitializer as I;
    assert!(matches!(
        def.initializers[0],
        I::LifetimeRandom {
            min: 4.0,
            max: 6.0,
            ..
        }
    ));
    assert!(matches!(
        def.initializers[1],
        I::SizeRandom {
            min: 24.0,
            max: 36.0,
            ..
        }
    ));
    assert!(matches!(
        def.initializers[2],
        I::AlphaRandom {
            min: 0.6,
            max: 1.0,
            ..
        }
    ));
    let I::ColorRandom { min, max, .. } = def.initializers[3] else {
        panic!()
    };
    assert_eq!(min.to_array(), [1.0, 0.0, 0.0]);
    assert_eq!(max.to_array(), [1.0, 0.0, 0.0]);
    assert!(matches!(
        def.operators[0],
        ParticleOperator::SizeChange { endvalue: 1.0, .. }
    ));
    assert!(matches!(
        def.renderers[0],
        ParticleRenderer::SpriteTrail {
            length: 0.05,
            maxlength: 100.0,
            ..
        }
    ));
}

#[test]
#[ignore = "survey helper: run with --ignored --nocapture"]
fn survey_phase1_particle_features() {
    for name in ["gtr", "itachi_old"] {
        for d in require!(particle_defs(name)) {
            let keys: Vec<String> = d.raw.as_object().unwrap().keys().cloned().collect();
            let emitters: Vec<String> = d.emitters.iter().map(|e| e.name().to_string()).collect();
            println!(
                "{name} material={} max={} start={} keys={keys:?} emitters={emitters:?} children={} cps={} renderers={:?} flags={}",
                d.material,
                d.max_count,
                d.starttime,
                d.children.len(),
                d.control_points.len(),
                d.renderers.iter().map(|r| r.name()).collect::<Vec<_>>(),
                d.flags
            );
        }
    }
}
