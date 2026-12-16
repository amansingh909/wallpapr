//! Particle systems: anima's simulator driven from Wallpapr's scene objects.

pub mod draw;
pub mod draw2;
pub mod json;
pub mod noise;
pub mod sim;
pub mod system;
pub mod vertices;

use std::collections::HashMap;

use glam::Mat4;
use wallpapr_formats::material::MaterialData;
use wallpapr_formats::particle::ParticleDef;
use wallpapr_formats::scene::SceneObject;
use wallpapr_formats::{UserPropValue, UserProperties};

use crate::Skipped;
use crate::material::{Blend, LoadCtx};
use json::Affine;
pub use sim::Particle;
use sim::{Emitter, ParticleKind};

/// One particle object: its simulation and the packed instances of the
/// current frame.
pub struct ParticleSystem {
    emitter: Emitter,
    scratch: Vec<f32>,
    ortho: [f32; 2],
}

/// User properties as the JSON values anima's parser reads.
fn props_json(props: &UserProperties) -> HashMap<String, serde_json::Value> {
    props
        .values
        .iter()
        .map(|(k, v)| {
            let j = match v {
                UserPropValue::Bool(b) => serde_json::Value::Bool(*b),
                UserPropValue::Float(f) => serde_json::json!(f),
                UserPropValue::Int(i) => serde_json::json!(i),
                UserPropValue::Color(c) => {
                    serde_json::Value::String(format!("{} {} {}", c.x, c.y, c.z))
                }
                UserPropValue::String(s) => serde_json::Value::String(s.clone()),
            };
            (k.clone(), j)
        })
        .collect()
}

/// The 2D part of a world matrix.
pub fn affine(m: Mat4) -> Affine {
    Affine {
        a: m.x_axis.x,
        b: m.x_axis.y,
        c: m.y_axis.x,
        d: m.y_axis.y,
        tx: m.w_axis.x,
        ty: m.w_axis.y,
    }
}

/// Pieces of a particle file the simulator does not run, for diagnostics.
/// Names are checked against the lists the simulator's parser matches, so
/// the report and the simulation cannot drift apart.
fn unsupported(def: &ParticleDef) -> Vec<String> {
    let mut out = Vec::new();
    for (key, kind, known) in [
        ("emitter", "emitter", sim::EMITTERS),
        ("initializer", "initializer", sim::INITIALIZERS),
        ("operator", "operator", sim::OPERATORS),
        ("renderer", "renderer", sim::RENDERERS),
    ] {
        for (i, piece) in def
            .raw
            .get(key)
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .enumerate()
        {
            let name = piece
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !known.contains(&name.as_str()) {
                out.push(format!("{kind} {name}"));
            } else if key == "emitter" && i > 0 {
                out.push(format!(
                    "emitter {} ({name}): only the first emitter runs",
                    i + 1
                ));
            }
        }
    }
    if !def.children.is_empty() {
        out.push(format!("{} child systems", def.children.len()));
    }
    out
}

impl ParticleSystem {
    /// Builds the simulation for a particle object at `world`. `max_particles`
    /// caps the count. Pieces the simulator does not run are returned as
    /// skipped; the rest of the system still runs.
    pub fn load(
        ctx: &mut LoadCtx,
        obj: &SceneObject,
        def: &ParticleDef,
        world: Mat4,
        max_particles: Option<u32>,
    ) -> anyhow::Result<(ParticleSystem, Vec<Skipped>)> {
        let path = match &obj.kind {
            wallpapr_formats::scene::ObjectKind::Particle(p) => {
                p.particle_path.clone().unwrap_or_default()
            }
            _ => String::new(),
        };
        // A missing material or texture is an error here, where anima would
        // quietly draw plain shapes, so the problem shows in diagnostics.
        {
            use anyhow::Context as _;
            let material = MaterialData::parse(&ctx.vfs.read(&def.material)?)
                .with_context(|| def.material.clone())?;
            if let Some(pass) = material.passes.first() {
                let refract = pass.combos.get("REFRACT").is_some_and(|v| *v != 0);
                let wanted = pass
                    .textures
                    .iter()
                    .take(if refract { 2 } else { 1 })
                    .flatten();
                for t in wanted.filter(|t| !t.starts_with("_rt_")) {
                    ctx.cache
                        .get(ctx.gl, ctx.vfs, ctx.caps, t)
                        .with_context(|| format!("texture {t}"))?;
                }
            }
        }
        let kind = ParticleKind::from_hint(&format!("{} {path}", obj.name));
        let props = props_json(ctx.props);
        let emitter = Emitter::from_we_preset(
            ctx.gl,
            ctx.vfs,
            ctx.caps,
            ctx.cache,
            &def.raw,
            &obj.raw,
            affine(world),
            kind,
            &props,
            None,
            max_particles.map(|n| n as usize),
            1.0,
            None,
        );
        let skipped = unsupported(def)
            .into_iter()
            .map(|w| Skipped {
                what: format!("particles {} {w}", obj.name),
                reason: "not supported yet".to_string(),
            })
            .collect();
        Ok((
            ParticleSystem {
                emitter,
                scratch: Vec::new(),
                ortho: [1920.0, 1080.0],
            },
            skipped,
        ))
    }

    /// Sets the scene's orthographic size (anima scales some motion by it).
    pub fn set_ortho(&mut self, ortho: [f32; 2]) {
        self.ortho = ortho;
    }

    /// Moves the system with its object.
    pub fn set_transform(&mut self, world: Mat4) {
        let a = affine(world);
        self.emitter.center = [a.tx, a.ty];
        if let Some(spec) = &mut self.emitter.we_spec {
            spec.transform = a;
        }
    }

    /// Steps the simulation and packs this frame's instances. The pointer
    /// is in scene units, y up.
    pub fn update(&mut self, delta: f32, time: f32, pointer_world: [f32; 2]) {
        let spectrum = [0.0f32; 64];
        self.emitter.update_and_pack(
            delta,
            time,
            self.ortho,
            [0.0; 4],
            &spectrum,
            [0.0, 0.0],
            pointer_world,
            None,
            &mut self.scratch,
        );
    }

    /// Instances packed by the last update.
    pub fn instances(&self) -> usize {
        self.scratch.len() / draw::INSTANCE_FLOATS
    }

    pub fn alive(&self) -> usize {
        self.emitter.particles.len()
    }

    pub fn particles(&self) -> &[Particle] {
        &self.emitter.particles
    }

    /// Whether the system samples the scene drawn so far.
    pub fn refract(&self) -> bool {
        self.emitter.refract
    }

    pub fn blend(&self) -> Blend {
        self.emitter.blend
    }

    pub fn destroy(self, _gl: &glow::Context) {}
}
