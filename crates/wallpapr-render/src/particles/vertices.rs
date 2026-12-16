//! Live particles as vertices in the layout Wallpaper Engine's
//! `genericparticle.vert` reads: four corners per particle, expanded by the
//! shader itself from the particle's centre, size and rotation.

use bytemuck::{Pod, Zeroable};

use super::system::ParticleSystem;

/// One corner of one particle.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct ParticleVertex {
    /// `a_Position`: the particle's centre in system space.
    pub position: [f32; 3],
    /// `a_TexCoordVec4`: corner uv, rotation around z, drawn width.
    pub tex: [f32; 4],
    /// `a_Color`: colour and alpha.
    pub color: [f32; 4],
    /// `a_TexCoordVec4C1`: velocity, and the sprite sheet position the
    /// simulator computes (life fraction times the sequence multiplier,
    /// or a fixed random frame).
    pub c1: [f32; 4],
    /// `a_TexCoordC2`: rotation around x and y.
    pub c2: [f32; 2],
}

/// Wallpaper Engine draws a particle half as wide as its size value.
/// linux-wallpaperengine feeds the same shader half the size too, and the
/// GT-R preview's exhaust smoke matches it (checked 2026-12-15).
pub const DRAWN_WIDTH: f32 = 0.5;

/// Corner uvs in drawing order.
const CORNERS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// Fills `out` and `indices` (both cleared first) for every live particle.
/// `size_scale` multiplies every particle's drawn width.
pub fn build(
    sys: &ParticleSystem,
    out: &mut Vec<ParticleVertex>,
    indices: &mut Vec<u32>,
    size_scale: f32,
) {
    out.clear();
    indices.clear();
    for i in 0..sys.active_count() {
        let (p, v, r, c) = (sys.pos[i], sys.vel[i], sys.rot[i], sys.color[i]);
        let base = out.len() as u32;
        for [u, w] in CORNERS {
            out.push(ParticleVertex {
                position: p.to_array(),
                tex: [u, w, r.z, sys.size[i] * DRAWN_WIDTH * size_scale],
                color: [c.x, c.y, c.z, sys.alpha[i]],
                c1: [v.x, v.y, v.z, sys.frame[i]],
                c2: [r.x, r.y],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::particles::system::ResolvedInstanceOverride;
    use glam::{Vec2, Vec3};
    use wallpapr_formats::particle::ParticleDef;

    fn one_particle() -> ParticleSystem {
        let def = ParticleDef::parse(
            br#"{"material":"m.json","maxcount":1,
                 "emitter":[{"name":"sphererandom","rate":1000,"distancemax":0}],
                 "initializer":[{"name":"lifetimerandom","min":2,"max":2},
                                {"name":"sizerandom","min":40,"max":40},
                                {"name":"colorrandom","min":"255 0 0","max":"255 0 0"},
                                {"name":"velocityrandom","min":"10 0 0","max":"10 0 0"}],
                 "renderer":[{"name":"sprite"}]}"#,
        )
        .unwrap();
        let mut s = ParticleSystem::with_seed(def, ResolvedInstanceOverride::default(), 100, 3);
        for _ in 0..15 {
            s.update(1.0 / 30.0, Vec2::ZERO, 0.0);
        }
        s.rot[0] = Vec3::new(0.1, 0.2, 0.3);
        s
    }

    #[test]
    fn one_particle_four_vertices() {
        let s = one_particle();
        assert_eq!(s.active_count(), 1);
        let (mut v, mut i) = (Vec::new(), Vec::new());
        build(&s, &mut v, &mut i, 1.0);
        assert_eq!(v.len(), 4);
        assert_eq!(i, vec![0, 1, 2, 0, 2, 3]);
        for (k, c) in v.iter().zip(CORNERS) {
            assert_eq!(k.position, s.pos[0].to_array());
            assert_eq!([k.tex[0], k.tex[1]], c);
            assert_eq!(k.tex[2], 0.3);
            // Drawn half as wide as the size value, as Wallpaper Engine does.
            assert_eq!(k.tex[3], 20.0);
            assert_eq!(k.c2, [0.1, 0.2]);
            assert_eq!([k.c1[0], k.c1[1], k.c1[2]], s.vel[0].to_array());
            assert_eq!(k.c1[3], s.frame[0]);
            assert_eq!([k.color[0], k.color[1], k.color[2]], [1.0, 0.0, 0.0]);
            assert_eq!(k.color[3], s.alpha[0]);
        }
    }

    #[test]
    fn buffers_are_reused() {
        let s = one_particle();
        let (mut v, mut i) = (Vec::new(), Vec::new());
        build(&s, &mut v, &mut i, 1.0);
        let (cv, ci) = (v.capacity(), i.capacity());
        build(&s, &mut v, &mut i, 1.0);
        assert_eq!(v.len(), 4);
        assert_eq!((v.capacity(), i.capacity()), (cv, ci));
    }

    #[test]
    fn size_scale_shrinks_drawn_width() {
        let s = one_particle();
        let (mut v, mut i) = (Vec::new(), Vec::new());
        build(&s, &mut v, &mut i, 0.5);
        // Size 40, drawn half as wide, at half scale.
        assert_eq!(v[0].tex[3], 10.0);
    }

    #[test]
    fn sprite_frame_follows_sequence_multiplier() {
        let def = ParticleDef::parse(
            br#"{"material":"m.json","maxcount":1,"sequencemultiplier":2,
                 "emitter":[{"name":"sphererandom","rate":1000,"distancemax":0}],
                 "initializer":[{"name":"lifetimerandom","min":2,"max":2}],
                 "renderer":[{"name":"sprite"}]}"#,
        )
        .unwrap();
        let mut s = ParticleSystem::with_seed(def, ResolvedInstanceOverride::default(), 100, 3);
        for _ in 0..45 {
            s.update(1.0 / 30.0, Vec2::ZERO, 0.0);
        }
        let (mut v, mut i) = (Vec::new(), Vec::new());
        build(&s, &mut v, &mut i, 1.0);
        // The shader picks the sheet frame from c1.w: the simulator's frame
        // position, which plays the sheet twice per life here.
        assert_eq!(v[0].c1[3], s.frame[0]);
        let life = s.age[0] / s.lifetime[0];
        assert!(((life * 2.0).fract() - s.frame[0]).abs() < 1e-4);
    }

    #[test]
    fn vertex_is_68_bytes() {
        assert_eq!(std::mem::size_of::<ParticleVertex>(), 68);
    }
}
