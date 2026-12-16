//! Particle systems: kabe's literal simulator, drawn with Wallpaper
//! Engine's own `genericparticle` shader.

pub mod draw;
pub mod noise;
pub mod system;
pub mod vertices;

pub use draw::Particles;

use wallpapr_formats::particle::{
    ParticleDef, ParticleEmitter, ParticleInitializer, ParticleOperator, ParticleRenderer,
};
use wallpapr_formats::scene::{ObjectKind, SceneObject};

use crate::Skipped;
use crate::material::LoadCtx;
use system::ResolvedInstanceOverride;

/// Pieces of a particle file that are not run or not drawn, for
/// diagnostics: names the reader does not know, rope renderers (drawn as
/// sprites for now) and child systems.
pub fn unsupported(def: &ParticleDef) -> Vec<String> {
    let mut out = Vec::new();
    for e in &def.emitters {
        if let ParticleEmitter::Unknown { name, .. } = e {
            out.push(format!("emitter {name}"));
        }
    }
    for i in &def.initializers {
        if let ParticleInitializer::Unknown { name, .. } = i {
            out.push(format!("initializer {name}"));
        }
    }
    for o in &def.operators {
        if let ParticleOperator::Unknown { name, .. } = o {
            out.push(format!("operator {name}"));
        }
    }
    for r in &def.renderers {
        match r {
            ParticleRenderer::Unknown { name, .. } => out.push(format!("renderer {name}")),
            ParticleRenderer::Rope { .. } | ParticleRenderer::RopeTrail { .. } => {
                out.push(format!("renderer {}: drawn as sprites for now", r.name()))
            }
            _ => {}
        }
    }
    if !def.children.is_empty() {
        out.push(format!("{} child systems", def.children.len()));
    }
    out
}

impl Particles {
    /// Loads a scene's particle object: its instance override, material
    /// and simulator. Pieces that will not run are returned as skipped.
    pub fn load(
        ctx: &mut LoadCtx,
        obj: &SceneObject,
        def: &ParticleDef,
        seed: u64,
        max_particles: Option<u32>,
    ) -> anyhow::Result<(Particles, Vec<Skipped>)> {
        let ObjectKind::Particle(p) = &obj.kind else {
            anyhow::bail!("{} is not a particle object", obj.name);
        };
        let over = ResolvedInstanceOverride::from_override(&p.instance_override, ctx.props);
        let parts = Particles::load_def(ctx, def, &over, seed, max_particles)?;
        let skipped = unsupported(def)
            .into_iter()
            .map(|w| Skipped {
                what: format!("particles {} {w}", obj.name),
                reason: "not supported yet".to_string(),
            })
            .collect();
        Ok((parts, skipped))
    }
}
