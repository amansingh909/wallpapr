//! The literal particle simulator follows Wallpaper Engine's rules.

use glam::Vec2;
use wallpapr_formats::particle::ParticleDef;
use wallpapr_render::particles::system::{MAX_STEP_DT, ParticleSystem, ResolvedInstanceOverride};

fn def(json: &str) -> ParticleDef {
    ParticleDef::parse(json.as_bytes()).unwrap()
}

fn system(json: &str) -> ParticleSystem {
    ParticleSystem::with_seed(def(json), ResolvedInstanceOverride::default(), 100_000, 7)
}

/// Steps `secs` seconds at 30 fps.
fn run(sys: &mut ParticleSystem, secs: f32) {
    let steps = (secs * 30.0).round() as usize;
    for _ in 0..steps {
        sys.update(1.0 / 30.0, Vec2::ZERO, 0.0);
    }
}

/// One particle that spawns on the first step and lives `life` seconds.
fn one(life: f32, extra_init: &str, ops: &str) -> String {
    format!(
        r#"{{
            "material": "materials/x.json",
            "maxcount": 1,
            "emitter": [{{"name": "sphererandom", "rate": 1000, "distancemax": 0}}],
            "initializer": [
                {{"name": "lifetimerandom", "min": {life}, "max": {life}}},
                {{"name": "sizerandom", "min": 100, "max": 100}}
                {extra_init}
            ],
            "operator": [{ops}],
            "renderer": [{{"name": "sprite"}}]
        }}"#
    )
}

#[test]
fn size_is_full_width() {
    let mut s = system(&one(10.0, "", ""));
    run(&mut s, 0.1);
    assert_eq!(s.active_count(), 1);
    assert!((s.size[0] - 100.0).abs() < 1e-3, "{}", s.size[0]);
}

#[test]
fn sizechange_over_life_fraction() {
    let ops =
        r#"{"name": "sizechange", "starttime": 0, "endtime": 1, "startvalue": 0, "endvalue": 2}"#;
    let mut s = system(&one(2.0, "", ops));
    run(&mut s, 1.0);
    assert_eq!(s.active_count(), 1);
    // Half way through its life the multiplier is 1.
    assert!((s.size[0] - 100.0).abs() < 8.0, "{}", s.size[0]);
}

#[test]
fn alphafade_over_life_fraction() {
    let ops = r#"{"name": "alphafade", "fadeintime": 0.5, "fadeouttime": 0.5}"#;
    let mut s = system(&one(2.0, "", ops));
    run(&mut s, 0.5);
    assert!(
        (s.alpha[0] - 0.5).abs() < 0.1,
        "quarter life: {}",
        s.alpha[0]
    );
    run(&mut s, 0.5);
    assert!(s.alpha[0] > 0.9, "half life: {}", s.alpha[0]);
}

#[test]
fn lifetime_random_either_order() {
    let mut s = system(
        r#"{
            "material": "materials/x.json",
            "maxcount": 200,
            "emitter": [{"name": "sphererandom", "rate": 10000, "distancemax": 0}],
            "initializer": [{"name": "lifetimerandom", "min": 32, "max": 5}],
            "renderer": [{"name": "sprite"}]
        }"#,
    );
    run(&mut s, 0.1);
    let n = s.active_count();
    assert!(n > 50, "{n}");
    let lives = &s.lifetime[..n];
    assert!(lives.iter().all(|l| (5.0..=32.0).contains(l)), "{lives:?}");
    let spread = lives.iter().cloned().fold(f32::MIN, f32::max)
        - lives.iter().cloned().fold(f32::MAX, f32::min);
    assert!(spread > 10.0, "lifetimes barely vary: {spread}");
}

#[test]
fn default_rate_is_5() {
    let mut s = system(
        r#"{
            "material": "materials/x.json",
            "maxcount": 1000,
            "emitter": [{"name": "boxrandom", "distancemax": "100 100 0"}],
            "initializer": [{"name": "lifetimerandom", "min": 100, "max": 100}],
            "renderer": [{"name": "sprite"}]
        }"#,
    );
    run(&mut s, 2.0);
    let n = s.active_count();
    assert!((8..=12).contains(&n), "2 s at the default rate spawned {n}");
}

#[test]
fn maxcount_caps() {
    let mut s = system(
        r#"{
            "material": "materials/x.json",
            "maxcount": 7,
            "emitter": [{"name": "sphererandom", "rate": 1000, "distancemax": 0}],
            "initializer": [{"name": "lifetimerandom", "min": 100, "max": 100}],
            "renderer": [{"name": "sprite"}]
        }"#,
    );
    run(&mut s, 1.0);
    assert_eq!(s.active_count(), 7);
}

#[test]
fn starttime_prewarms() {
    let s = system(
        r#"{
            "material": "materials/x.json",
            "maxcount": 100,
            "starttime": 2,
            "emitter": [{"name": "sphererandom", "rate": 5, "distancemax": 0}],
            "initializer": [{"name": "lifetimerandom", "min": 100, "max": 100}],
            "renderer": [{"name": "sprite"}]
        }"#,
    );
    let n = s.active_count();
    assert!(
        (8..=12).contains(&n),
        "2 s of warm-up at 5 per second gave {n}"
    );
}

#[test]
fn angular_movement_spins() {
    let init = r#", {"name": "angularvelocityrandom", "min": "0 0 -3.141", "max": "0 0 -3.141"}"#;
    let ops = r#"{"name": "angularmovement", "force": "0 0 0"}"#;
    let mut s = system(&one(10.0, init, ops));
    run(&mut s, 0.5);
    let z = s.rot[0].z;
    assert!((z + 1.57).abs() < 0.2, "rotation after 0.5 s: {z}");
}

#[test]
fn same_seed_same_particles() {
    let json = r#"{
        "material": "materials/x.json",
        "maxcount": 50,
        "emitter": [{"name": "boxrandom", "rate": 30, "distancemax": "500 500 0"}],
        "initializer": [
            {"name": "lifetimerandom", "min": 1, "max": 3},
            {"name": "velocityrandom", "min": "-50 -50 0", "max": "50 50 0"}
        ],
        "operator": [{"name": "movement"}],
        "renderer": [{"name": "sprite"}]
    }"#;
    let (mut a, mut b) = (system(json), system(json));
    run(&mut a, 2.0);
    run(&mut b, 2.0);
    assert_eq!(a.active_count(), b.active_count());
    assert_eq!(a.pos[..a.active_count()], b.pos[..b.active_count()]);
}

#[test]
fn override_count_caps_and_scales() {
    let json = r#"{
        "material": "materials/x.json",
        "maxcount": 100,
        "emitter": [{"name": "sphererandom", "rate": 10000, "distancemax": 0}],
        "initializer": [{"name": "lifetimerandom", "min": 100, "max": 100}],
        "renderer": [{"name": "sprite"}]
    }"#;
    let half = ResolvedInstanceOverride {
        count: 0.5,
        ..ResolvedInstanceOverride::default()
    };
    let mut s = ParticleSystem::with_seed(def(json), half, 100_000, 1);
    run(&mut s, 0.5);
    assert_eq!(s.active_count(), 50);
    let mut capped =
        ParticleSystem::with_seed(def(json), ResolvedInstanceOverride::default(), 10, 1);
    run(&mut capped, 0.5);
    assert_eq!(capped.active_count(), 10);
}

#[test]
fn long_delta_is_capped() {
    let init = r#", {"name": "velocityrandom", "min": "100 0 0", "max": "100 0 0"}"#;
    let ops = r#"{"name": "movement"}"#;
    let mut s = system(&one(100.0, init, ops));
    s.update(1.0 / 30.0, Vec2::ZERO, 0.0);
    let before = s.pos[0];
    s.update(10.0, Vec2::ZERO, 0.0);
    let moved = (s.pos[0] - before).length();
    assert!(s.pos[0].is_finite());
    assert!(
        moved <= 100.0 * MAX_STEP_DT + 1.0,
        "moved {moved} in one long step"
    );
}

#[test]
fn absurd_maxcount_is_capped() {
    use wallpapr_render::particles::system::MAX_PARTICLES_PER_SYSTEM;
    let json = r#"{
        "material": "materials/x.json",
        "maxcount": 4000000000,
        "emitter": [{"name": "sphererandom", "rate": 10, "distancemax": 0}],
        "renderer": [{"name": "sprite"}]
    }"#;
    let huge = ResolvedInstanceOverride {
        count: 1.0e9,
        ..ResolvedInstanceOverride::default()
    };
    let s = ParticleSystem::with_seed(def(json), huge, usize::MAX, 1);
    assert!(
        s.capacity() <= MAX_PARTICLES_PER_SYSTEM,
        "capacity {}",
        s.capacity()
    );
    assert!(s.pos.len() <= MAX_PARTICLES_PER_SYSTEM);
}
