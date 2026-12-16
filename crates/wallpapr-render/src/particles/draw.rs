//! Particle systems drawn with Wallpaper Engine's own `genericparticle`
//! shader: the simulator gives each particle's centre, size, rotation,
//! velocity and life, and the shader builds the quad, the trail, the
//! sprite sheet frame and the refraction exactly as Wallpaper Engine does.

use std::collections::HashMap;

use anyhow::Context as _;
use glam::{Mat4, Vec2, Vec3};
use glow::HasContext;
use wallpapr_formats::UserProperties;
use wallpapr_formats::material::MaterialData;
use wallpapr_formats::particle::{ParticleDef, ParticleRenderer};

use super::system::{ParticleSystem, ResolvedInstanceOverride};
use super::vertices::{ParticleVertex, build};
use crate::gl::program::{
    ATTR_COLOR, ATTR_POSITION, ATTR_TEXCOORD, ATTR_TEXCOORD_C1, ATTR_TEXCOORD_C2,
};
use crate::material::{CompiledPass, DrawUniforms, LoadCtx, PassOverrides, TextureSource};

/// Eye height above a 2D scene, so trail tangents are well defined.
const EYE_Z: f32 = 10_000.0;

/// One particle system and everything needed to draw it.
pub struct Particles {
    pub sys: ParticleSystem,
    pass: CompiledPass,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ibo: glow::Buffer,
    verts: Vec<ParticleVertex>,
    indices: Vec<u32>,
    world: Mat4,
    /// `g_RenderVar0`: trail length factor, maximum and minimum.
    render_var0: [f32; 4],
    /// `g_RenderVar1`: sprite frame width and height (uv), frame count,
    /// frame height over width.
    render_var1: [f32; 4],
    refract: bool,
    /// Multiplies every particle's drawn width (the user's particle size setting).
    size_scale: f32,
}

fn compile(
    ctx: &mut LoadCtx,
    def: &ParticleDef,
    engine: &HashMap<String, i32>,
) -> anyhow::Result<CompiledPass> {
    let material =
        MaterialData::parse(&ctx.vfs.read(&def.material)?).with_context(|| def.material.clone())?;
    let first = material
        .passes
        .first()
        .ok_or_else(|| anyhow::anyhow!("{} has no passes", def.material))?;
    let over = PassOverrides {
        combos: vec![engine],
        ..Default::default()
    };
    CompiledPass::compile(ctx, first, &over).with_context(|| def.material.clone())
}

impl Particles {
    /// Loads the system's material and compiles `genericparticle` with the
    /// combos the engine sets.
    pub fn load_def(
        ctx: &mut LoadCtx,
        def: &ParticleDef,
        over: &ResolvedInstanceOverride,
        seed: u64,
        max_particles: Option<u32>,
    ) -> anyhow::Result<Particles> {
        let trail = def.renderers.iter().find_map(|r| match r {
            ParticleRenderer::SpriteTrail {
                length,
                minlength,
                maxlength,
            } => Some([*length, *maxlength, *minlength, 0.0]),
            _ => None,
        });
        let mut engine: HashMap<String, i32> = [
            ("GS_ENABLED".to_string(), 0),
            ("THICKFORMAT".to_string(), 1),
        ]
        .into();
        if trail.is_some() {
            engine.insert("TRAILRENDERER".into(), 1);
        }
        let mut pass = compile(ctx, def, &engine)?;
        let sheet = pass
            .textures
            .iter()
            .find_map(|(slot, src)| match (slot, src) {
                (0, TextureSource::File(t)) if !t.frames.is_empty() => Some(t.clone()),
                _ => None,
            });
        let mut render_var1 = [1.0, 1.0, 1.0, 1.0];
        if let Some(t) = sheet {
            pass.destroy(ctx.gl);
            engine.insert("SPRITESHEET".into(), 1);
            pass = compile(ctx, def, &engine)?;
            render_var1 = sprite_render_var(&t.frames, t.image_size, t.uv_scale);
        }
        let refract = def_material_refracts(&pass);
        let budget = max_particles.map_or(usize::MAX, |m| m as usize);
        let sys = ParticleSystem::with_seed(def.clone(), *over, budget, seed);
        let gl = ctx.gl;
        // SAFETY: a context is current; the buffers are bound to this VAO
        // and described with the vertex layout's offsets.
        let (vao, vbo, ibo) = unsafe {
            let vao = gl.create_vertex_array().map_err(anyhow::Error::msg)?;
            let vbo = gl.create_buffer().map_err(anyhow::Error::msg)?;
            let ibo = gl.create_buffer().map_err(anyhow::Error::msg)?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ibo));
            let stride = std::mem::size_of::<ParticleVertex>() as i32;
            for (loc, size, offset) in [
                (ATTR_POSITION, 3, 0),
                (ATTR_TEXCOORD, 4, 12),
                (ATTR_COLOR, 4, 28),
                (ATTR_TEXCOORD_C1, 4, 44),
                (ATTR_TEXCOORD_C2, 2, 60),
            ] {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, size, glow::FLOAT, false, stride, offset);
            }
            gl.bind_vertex_array(None);
            (vao, vbo, ibo)
        };
        Ok(Particles {
            sys,
            pass,
            vao,
            vbo,
            ibo,
            verts: Vec::new(),
            indices: Vec::new(),
            world: Mat4::IDENTITY,
            render_var0: trail.unwrap_or([0.0; 4]),
            render_var1,
            refract,
            size_scale: 1.0,
        })
    }

    /// Draws every particle this many times its normal width.
    pub fn set_size_scale(&mut self, scale: f32) {
        self.size_scale = scale.max(0.0);
    }

    /// The system's placement in the scene.
    pub fn set_world(&mut self, world: Mat4) {
        self.world = world;
    }

    /// Advances the simulation; the pointer is in scene units.
    pub fn update(&mut self, dt: f32, pointer_world: [f32; 2]) {
        let local = self.world.inverse().transform_point3(Vec3::new(
            pointer_world[0],
            pointer_world[1],
            0.0,
        ));
        self.sys.update(dt, Vec2::new(local.x, local.y), 0.0);
    }

    /// Whether the material reads the scene drawn so far.
    pub fn refract(&self) -> bool {
        self.refract
    }

    /// Draws the live particles into the bound framebuffer. `base` holds the
    /// frame's engine values; `frame_copy` is the scene so far for refraction.
    pub fn draw(
        &mut self,
        gl: &glow::Context,
        base: &DrawUniforms,
        scene_centre: Vec2,
        frame_copy: Option<glow::Texture>,
        frame_size: (u32, u32),
        props: &UserProperties,
    ) {
        build(
            &self.sys,
            &mut self.verts,
            &mut self.indices,
            self.size_scale,
        );
        if self.indices.is_empty() {
            return;
        }
        let mut u = *base;
        u.mvp = base.view_proj * self.world;
        u.model = self.world;
        // SAFETY: a context is current; the VAO's buffers are alive and the
        // uploaded slices match the layout described at load.
        unsafe {
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&self.verts),
                glow::STREAM_DRAW,
            );
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.ibo));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                bytemuck::cast_slice(&self.indices),
                glow::STREAM_DRAW,
            );
            for (slot, src) in &self.pass.textures {
                let (tex, size) = match src {
                    TextureSource::File(t) => (Some(t.tex), t.texture_size),
                    TextureSource::Target(n) if n.contains("FrameBuffer") => {
                        (frame_copy, frame_size)
                    }
                    TextureSource::Target(_) => (None, (0, 0)),
                };
                if (*slot as usize) < 8 {
                    gl.active_texture(glow::TEXTURE0 + slot);
                    gl.bind_texture(glow::TEXTURE_2D, tex);
                    u.texture_sizes[*slot as usize] = size;
                }
            }
            gl.active_texture(glow::TEXTURE0);
        }
        self.pass.set_uniforms(gl, &u, props);
        let p = &mut self.pass.program;
        p.set_vec3(gl, "g_OrientationRight", [1.0, 0.0, 0.0]);
        p.set_vec3(gl, "g_OrientationUp", [0.0, 1.0, 0.0]);
        p.set_vec3(gl, "g_OrientationForward", [0.0, 0.0, 1.0]);
        p.set_vec3(gl, "g_ViewRight", [1.0, 0.0, 0.0]);
        p.set_vec3(gl, "g_ViewUp", [0.0, 1.0, 0.0]);
        p.set_vec3(gl, "g_EyePosition", [scene_centre.x, scene_centre.y, EYE_Z]);
        p.set_vec4(gl, "g_RenderVar0", self.render_var0);
        p.set_vec4(gl, "g_RenderVar1", self.render_var1);
        p.set_mat4(
            gl,
            "g_ModelMatrixInverse",
            &self.world.inverse().to_cols_array(),
        );
        self.pass.blend.apply(gl);
        // SAFETY: a context is current; the element buffer holds
        // `indices.len()` u32 indices.
        unsafe {
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.draw_elements(
                glow::TRIANGLES,
                self.indices.len() as i32,
                glow::UNSIGNED_INT,
                0,
            );
            gl.bind_vertex_array(None);
        }
    }

    pub fn destroy(self, gl: &glow::Context) {
        // SAFETY: a context is current and these objects belong to it.
        unsafe {
            gl.delete_vertex_array(self.vao);
            gl.delete_buffer(self.vbo);
            gl.delete_buffer(self.ibo);
        }
        self.pass.destroy(gl);
    }
}

/// `g_RenderVar1` for a sprite sheet: frame width and height in texture uv,
/// frame count, and frame height over width in pixels.
pub fn sprite_render_var(
    frames: &[wallpapr_formats::tex::SpriteFrame],
    image_size: (u32, u32),
    uv_scale: (f32, f32),
) -> [f32; 4] {
    let Some(f) = frames.first() else {
        return [1.0, 1.0, 1.0, 1.0];
    };
    // Frame sizes are stored as fractions of the image.
    let (iw, ih) = (image_size.0.max(1) as f32, image_size.1.max(1) as f32);
    [
        f.width * uv_scale.0,
        f.height * uv_scale.1,
        frames.len() as f32,
        (f.height * ih) / (f.width * iw).max(1e-6),
    ]
}

/// Refraction is on when the compiled pass samples the scene drawn so far.
fn def_material_refracts(pass: &CompiledPass) -> bool {
    pass.textures
        .iter()
        .any(|(_, s)| matches!(s, TextureSource::Target(n) if n.contains("FrameBuffer")))
}
