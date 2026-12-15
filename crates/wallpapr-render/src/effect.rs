// Ported from anima src/render/we_effect.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! A layer's effect chain: each effect's passes run between the layer's
//! two canvases and the effect's named buffers.

use std::collections::HashMap;
use std::rc::Rc;

use glam::Mat4;
use glow::HasContext;
use wallpapr_formats::UserProperties;
use wallpapr_formats::material::{EffectData, MaterialData};
use wallpapr_formats::scene::ObjectEffect;
use wallpapr_formats::value::DynamicVal;

use crate::Skipped;
use crate::gl::{Canvas, GpuTexture};
use crate::material::{Blend, CompiledPass, DrawUniforms, LoadCtx, PassOverrides, TextureSource};

/// Per-frame values effect passes read.
#[derive(Debug, Clone, Copy)]
pub struct EffectInputs {
    pub time: f32,
    pub delta: f32,
    pub daytime: f32,
    /// Pointer in scene UV (0..1, y down).
    pub mouse: [f32; 2],
    /// Scene size over layer size, for `g_EffectTextureProjectionMatrixInverse`.
    pub projection_inverse: Mat4,
}

/// The layer's two canvases. The current picture is in `a` before and
/// after [`EffectChain::apply`].
pub struct LayerCanvases<'a> {
    pub a: &'a mut Canvas,
    pub b: &'a mut Canvas,
}

struct Pass {
    pass: CompiledPass,
    /// Texture slot to `previous`, `input` or a named buffer.
    binds: HashMap<u32, String>,
    target: Option<String>,
}

struct Effect {
    file: String,
    visible: DynamicVal<bool>,
    passes: Vec<Pass>,
    /// Declared buffers: name and divisor of the layer size.
    fbos: Vec<(String, u32)>,
    named: HashMap<String, Canvas>,
    dims: (u32, u32),
}

/// A quad sized in pixels, as anima draws effect passes.
struct PixelQuad {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    dims: (u32, u32),
}

impl PixelQuad {
    fn new(gl: &glow::Context) -> anyhow::Result<PixelQuad> {
        use crate::gl::program::{ATTR_POSITION, ATTR_TEXCOORD};
        // SAFETY: a context is current; the buffer is sized before use.
        unsafe {
            let vao = gl.create_vertex_array().map_err(anyhow::Error::msg)?;
            let vbo = gl.create_buffer().map_err(anyhow::Error::msg)?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_size(glow::ARRAY_BUFFER, 80, glow::DYNAMIC_DRAW);
            gl.enable_vertex_attrib_array(ATTR_POSITION);
            gl.vertex_attrib_pointer_f32(ATTR_POSITION, 3, glow::FLOAT, false, 20, 0);
            gl.enable_vertex_attrib_array(ATTR_TEXCOORD);
            gl.vertex_attrib_pointer_f32(ATTR_TEXCOORD, 2, glow::FLOAT, false, 20, 12);
            gl.bind_vertex_array(None);
            Ok(PixelQuad {
                vao,
                vbo,
                dims: (0, 0),
            })
        }
    }

    /// Draws a quad of half size `w/2` by `h/2`; `v = 0` is at row 0.
    fn draw(&mut self, gl: &glow::Context, w: u32, h: u32) {
        let (hw, hh) = (w.max(1) as f32 * 0.5, h.max(1) as f32 * 0.5);
        // SAFETY: a context is current; the buffer holds 4 vertices.
        unsafe {
            if self.dims != (w, h) {
                #[rustfmt::skip]
                let verts: [f32; 20] = [
                    -hw, -hh, 0.0, 0.0, 0.0,
                     hw, -hh, 0.0, 1.0, 0.0,
                    -hw,  hh, 0.0, 0.0, 1.0,
                     hw,  hh, 0.0, 1.0, 1.0,
                ];
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
                gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, 0, bytemuck::cast_slice(&verts));
                gl.bind_buffer(glow::ARRAY_BUFFER, None);
                self.dims = (w, h);
            }
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_vertex_array(None);
        }
    }

    fn destroy(self, gl: &glow::Context) {
        // SAFETY: a context is current; the objects are not used afterwards.
        unsafe {
            gl.delete_vertex_array(self.vao);
            gl.delete_buffer(self.vbo);
        }
    }
}

/// The effects of one layer.
pub struct EffectChain {
    effects: Vec<Effect>,
    quad: Option<PixelQuad>,
    white: Option<Rc<GpuTexture>>,
    transparent: Option<Rc<GpuTexture>>,
}

fn load_effect(ctx: &mut LoadCtx, eff: &ObjectEffect) -> anyhow::Result<Effect> {
    use anyhow::Context as _;
    let data = EffectData::parse(&ctx.vfs.read(&eff.file)?).with_context(|| eff.file.clone())?;
    let mut passes: Vec<Pass> = Vec::new();
    for (i, def) in data.passes.iter().enumerate() {
        let result = (|| -> anyhow::Result<Pass> {
            let Some(material_path) = &def.material else {
                anyhow::bail!("pass {i} is a command pass, which is not supported yet");
            };
            let material = MaterialData::parse(&ctx.vfs.read(material_path)?)
                .with_context(|| material_path.clone())?;
            let first = material
                .passes
                .first()
                .ok_or_else(|| anyhow::anyhow!("{material_path} has no passes"))?;
            let scene_pass = eff.passes.get(i);
            let mut textures = def.textures.clone();
            if let Some(sp) = scene_pass {
                for (slot, t) in sp.textures.iter().enumerate() {
                    if t.is_some() {
                        if textures.len() <= slot {
                            textures.resize(slot + 1, None);
                        }
                        textures[slot] = t.clone();
                    }
                }
            }
            let mut over = PassOverrides {
                textures,
                ..Default::default()
            };
            over.combos.push(&def.combos);
            over.constants.push(&def.constantshadervalues);
            if let Some(sp) = scene_pass {
                over.combos.push(&sp.combos);
                over.constants.push(&sp.constant_shader_values);
            }
            let pass = CompiledPass::compile(ctx, first, &over)?;
            let binds = def
                .bind
                .iter()
                .map(|b| (b.index as u32, b.name.clone()))
                .collect();
            Ok(Pass {
                pass,
                binds,
                target: def.target.clone(),
            })
        })();
        match result {
            Ok(p) => passes.push(p),
            Err(e) => {
                for p in passes {
                    p.pass.destroy(ctx.gl);
                }
                return Err(e);
            }
        }
    }
    anyhow::ensure!(!passes.is_empty(), "{} has no passes", eff.file);
    let fbos = data
        .fbos
        .iter()
        .map(|f| (f.name.clone(), fbo_divisor(f.scale)))
        .collect();
    Ok(Effect {
        file: eff.file.clone(),
        visible: eff.visible.clone(),
        passes,
        fbos,
        named: HashMap::new(),
        dims: (0, 0),
    })
}

/// An effect buffer's size divisor from its `scale`: at least 1, at most
/// 4096, and 1 for values that are not numbers.
pub(crate) fn fbo_divisor(scale: f32) -> u32 {
    if scale.is_nan() {
        1
    } else {
        scale.round().clamp(1.0, 4096.0) as u32
    }
}

impl EffectChain {
    /// Loads each effect. An effect with a pass that cannot be built is
    /// left out and reported.
    pub fn load(ctx: &mut LoadCtx, effects: &[ObjectEffect]) -> (EffectChain, Vec<Skipped>) {
        let mut out = Vec::new();
        let mut skipped = Vec::new();
        for eff in effects {
            match load_effect(ctx, eff) {
                Ok(e) => out.push(e),
                Err(e) => skipped.push(Skipped {
                    what: format!("effect {}", eff.file),
                    reason: format!("{e:#}").replace('\n', " "),
                }),
            }
        }
        let quad = if out.is_empty() {
            None
        } else {
            PixelQuad::new(ctx.gl).ok()
        };
        let fallback =
            |ctx: &mut LoadCtx, name: &str| ctx.cache.get(ctx.gl, ctx.vfs, ctx.caps, name).ok();
        let white = fallback(ctx, "util/white");
        let transparent = fallback(ctx, "util/transparent");
        (
            EffectChain {
                effects: out,
                quad,
                white,
                transparent,
            },
            skipped,
        )
    }

    pub fn is_empty(&self) -> bool {
        self.effects.is_empty()
    }

    /// Pass count of each loaded effect.
    pub fn pass_counts(&self) -> Vec<usize> {
        self.effects.iter().map(|e| e.passes.len()).collect()
    }

    /// The named buffers and their sizes, after [`EffectChain::ensure_targets`].
    pub fn target_sizes(&self) -> Vec<(String, (u32, u32))> {
        self.effects
            .iter()
            .flat_map(|e| {
                e.named
                    .iter()
                    .filter(|(n, _)| !n.starts_with("__"))
                    .map(|(n, c)| (n.clone(), (c.w, c.h)))
            })
            .collect()
    }

    /// Makes every effect's named buffers for a `w` by `h` layer: declared
    /// buffers at `size / scale`, undeclared pass targets at full size, and
    /// a step buffer when several passes have no target.
    pub fn ensure_targets(&mut self, gl: &glow::Context, w: u32, h: u32) -> anyhow::Result<()> {
        for e in &mut self.effects {
            let needs_step = e.passes.iter().filter(|p| p.target.is_none()).count() > 1;
            if e.dims == (w, h) {
                continue;
            }
            e.dims = (w, h);
            for (_, c) in e.named.drain() {
                c.destroy(gl);
            }
            for (name, scale) in &e.fbos {
                e.named.insert(
                    name.clone(),
                    Canvas::new(gl, (w / scale).max(1), (h / scale).max(1), false)?,
                );
            }
            for p in &e.passes {
                if let Some(t) = &p.target
                    && !e.named.contains_key(t)
                {
                    e.named.insert(t.clone(), Canvas::new(gl, w, h, false)?);
                }
            }
            if needs_step {
                e.named
                    .insert("__step".to_string(), Canvas::new(gl, w, h, false)?);
            }
        }
        Ok(())
    }

    /// Runs every visible effect. Each reads `a` and writes `b`, then the
    /// two swap, so the result ends in `a`.
    pub fn apply(
        &mut self,
        gl: &glow::Context,
        inputs: &EffectInputs,
        canvases: &mut LayerCanvases<'_>,
        props: &UserProperties,
    ) -> anyhow::Result<()> {
        let (w, h) = (canvases.a.w, canvases.a.h);
        self.ensure_targets(gl, w, h)?;
        let Some(quad) = self.quad.as_mut() else {
            return Ok(());
        };
        for e in &mut self.effects {
            if !e.visible.resolve(props) {
                continue;
            }
            run_effect(
                gl,
                e,
                quad,
                inputs,
                canvases.a,
                canvases.b,
                self.white.as_deref(),
                self.transparent.as_deref(),
                props,
            );
            std::mem::swap(&mut canvases.a, &mut canvases.b);
        }
        // SAFETY: a context is current; this only resets binding state.
        unsafe {
            for slot in 0..8u32 {
                gl.active_texture(glow::TEXTURE0 + slot);
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
            gl.active_texture(glow::TEXTURE0);
            gl.disable(glow::BLEND);
        }
        Ok(())
    }

    pub fn destroy(self, gl: &glow::Context) {
        for e in self.effects {
            for (_, c) in e.named {
                c.destroy(gl);
            }
            for p in e.passes {
                p.pass.destroy(gl);
            }
        }
        if let Some(q) = self.quad {
            q.destroy(gl);
        }
    }
}

type Tex = (glow::Texture, u32, u32);

#[allow(clippy::too_many_arguments)]
fn run_effect(
    gl: &glow::Context,
    e: &mut Effect,
    quad: &mut PixelQuad,
    inputs: &EffectInputs,
    input: &Canvas,
    output: &Canvas,
    white: Option<&GpuTexture>,
    transparent: Option<&GpuTexture>,
    props: &UserProperties,
) {
    let input_tex: Tex = (input.tex, input.w, input.h);
    let mut prev: Tex = input_tex;
    let untargeted = e.passes.iter().filter(|p| p.target.is_none()).count();
    let mut seen = 0usize;
    for pass in &mut e.passes {
        let target_name = if pass.target.is_none() {
            seen += 1;
            if seen < untargeted {
                Some("__step".to_string())
            } else {
                None
            }
        } else {
            pass.target.clone()
        };
        let target = match &target_name {
            Some(n) => match e.named.get(n) {
                Some(c) => c,
                None => continue,
            },
            None => output,
        };
        let (tw, th) = (target.w, target.h);
        let target_tex = target.tex;
        // SAFETY: a context is current and the target is complete.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
            gl.viewport(0, 0, tw as i32, th as i32);
            gl.disable(glow::DEPTH_TEST);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
        if pass.pass.blend == Blend::Additive {
            // SAFETY: a context is current.
            unsafe {
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE);
            }
        } else {
            Blend::Replace.apply(gl);
        }
        let mut bound: [Option<Tex>; 8] = [None; 8];
        for (slot, b) in bound.iter_mut().enumerate() {
            let s = slot as u32;
            let from_bind = pass.binds.get(&s).map(|name| match name.as_str() {
                "previous" => Some(prev),
                "input" => Some(input_tex),
                other => e.named.get(other).map(|c| (c.tex, c.w, c.h)),
            });
            let tex = match from_bind {
                Some(t) => t,
                None => pass
                    .pass
                    .textures
                    .iter()
                    .find(|(i, _)| *i == s)
                    .and_then(|(_, src)| match src {
                        TextureSource::File(t) => Some((t.tex, t.image_size.0, t.image_size.1)),
                        TextureSource::Target(n) if n.starts_with("_rt_imageLayerComposite_") => {
                            // The layer's own composite: its canvas, or transparent
                            // when that canvas is the one being drawn (as Direct3D
                            // reads an unbound target).
                            let own = if n.ends_with("_b") {
                                (output.tex, output.w, output.h)
                            } else {
                                input_tex
                            };
                            if own.0 == target_tex {
                                transparent.map(|t| (t.tex, t.image_size.0, t.image_size.1))
                            } else {
                                Some(own)
                            }
                        }
                        TextureSource::Target(_) => Some(prev),
                    }),
            };
            *b = tex.or_else(|| {
                if slot == 0 {
                    Some(prev)
                } else {
                    white.map(|t| (t.tex, t.image_size.0, t.image_size.1))
                }
            });
        }
        let mut sizes = [(0u32, 0u32); 8];
        // SAFETY: a context is current; texture units 0..8 exist.
        unsafe {
            for (slot, t) in bound.iter().enumerate() {
                if let Some((tex, w, h)) = t {
                    gl.active_texture(glow::TEXTURE0 + slot as u32);
                    gl.bind_texture(glow::TEXTURE_2D, Some(*tex));
                    sizes[slot] = (*w, *h);
                }
            }
            gl.active_texture(glow::TEXTURE0);
        }
        let (hw, hh) = (tw.max(1) as f32 * 0.5, th.max(1) as f32 * 0.5);
        let mvp = Mat4::from_scale(glam::Vec3::new(1.0 / hw, 1.0 / hh, 1.0));
        let u = DrawUniforms {
            mvp,
            model: Mat4::IDENTITY,
            view_proj: Mat4::IDENTITY,
            time: inputs.time,
            frametime: inputs.delta,
            daytime: inputs.daytime,
            pointer: inputs.mouse,
            target_size: (tw, th),
            color: [1.0, 1.0, 1.0],
            alpha: 1.0,
            brightness: 1.0,
            texture_sizes: sizes,
            effect_projection_inverse: inputs.projection_inverse,
        };
        pass.pass.set_uniforms(gl, &u, props);
        quad.draw(gl, tw, th);
        if target_name.as_deref().is_none_or(|n| n == "__step") {
            prev = (target_tex, tw, th);
        }
    }
    let _ = &e.file;
}

#[cfg(test)]
mod tests {
    use super::fbo_divisor;

    #[test]
    fn fbo_divisor_is_always_usable() {
        assert_eq!(fbo_divisor(4.0), 4);
        assert_eq!(fbo_divisor(1.0), 1);
        assert_eq!(fbo_divisor(0.0), 1);
        assert_eq!(fbo_divisor(-3.0), 1);
        assert_eq!(fbo_divisor(f32::NAN), 1);
        assert!(fbo_divisor(4_294_967_296.0) >= 1);
        assert!(fbo_divisor(f32::INFINITY) >= 1);
    }
}
