// Uniform naming and lookup rules ported from anima src/render/we_effect.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Compiling a material pass and feeding its uniforms.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use glam::{Mat4, Vec4};
use wallpapr_formats::material::MaterialPass;
use wallpapr_formats::value::{DynamicVal, ShaderValue};
use wallpapr_formats::{FormatError, UserProperties, Vfs};
use wallpapr_shader::{Reflection, ShaderSource, UniformSpec, active_uniforms, reflect, translate};

use crate::gl::{GlCaps, GpuTexture, Program};
use crate::textures::TextureCache;

/// Reads `shaders/<name>.vert` and `shaders/<name>.frag`.
pub fn load_shader_source(vfs: &Vfs, name: &str) -> Result<(String, String), FormatError> {
    Ok((
        vfs.read_string(&format!("shaders/{name}.vert"))?,
        vfs.read_string(&format!("shaders/{name}.frag"))?,
    ))
}

/// The combos a pass compiles with, in anima's order: the shader's
/// defaults, then the material pass's combos, then 1 for each texture slot
/// that declares a combo and has a texture bound, then each layer of
/// `overrides` in order (effect pass, then the scene's per-pass override),
/// so values the scene sets win.
pub fn build_combos(
    refl: &Reflection,
    material: &HashMap<String, i32>,
    overrides: &[&HashMap<String, i32>],
    bound: &dyn Fn(u32) -> bool,
) -> BTreeMap<String, i32> {
    let mut out = refl.combo_defaults.clone();
    for (k, v) in material {
        out.insert(k.clone(), *v);
    }
    for slot in &refl.textures {
        if let Some(combo) = &slot.combo
            && bound(slot.index)
        {
            out.insert(combo.clone(), 1);
        }
    }
    for layer in overrides {
        for (k, v) in layer.iter() {
            out.insert(k.clone(), *v);
        }
    }
    out
}

/// What loading any part of a scene needs.
pub struct LoadCtx<'a> {
    pub gl: &'a glow::Context,
    pub vfs: &'a Vfs,
    pub caps: &'a GlCaps,
    pub cache: &'a mut TextureCache,
    pub props: &'a UserProperties,
}

/// How a pass's output combines with what is under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    /// Straight alpha blending (anima uses it for `normal` and `translucent`).
    Normal,
    Additive,
    Multiply,
    Screen,
    /// No blending: the pass replaces the target.
    Replace,
}

impl Blend {
    pub fn from_material(s: &str) -> Blend {
        match s.trim().to_ascii_lowercase().as_str() {
            "additive" | "add" | "light" => Blend::Additive,
            "multiply" | "mult" => Blend::Multiply,
            "screen" => Blend::Screen,
            _ => Blend::Normal,
        }
    }

    /// Sets the GL blend state.
    pub fn apply(self, gl: &glow::Context) {
        use glow::HasContext;
        // SAFETY: a context is current; this only sets blend state.
        unsafe {
            if self == Blend::Replace {
                gl.disable(glow::BLEND);
                return;
            }
            gl.enable(glow::BLEND);
            let (s, d, sa, da) = match self {
                Blend::Normal => (
                    glow::SRC_ALPHA,
                    glow::ONE_MINUS_SRC_ALPHA,
                    glow::ONE,
                    glow::ONE_MINUS_SRC_ALPHA,
                ),
                Blend::Additive => (glow::SRC_ALPHA, glow::ONE, glow::ZERO, glow::ONE),
                Blend::Multiply => (
                    glow::DST_COLOR,
                    glow::ONE_MINUS_SRC_ALPHA,
                    glow::ZERO,
                    glow::ONE,
                ),
                Blend::Screen => (glow::ONE, glow::ONE_MINUS_SRC_COLOR, glow::ZERO, glow::ONE),
                Blend::Replace => unreachable!(),
            };
            gl.blend_func_separate(s, d, sa, da);
        }
    }
}

/// Where a texture slot's texture comes from.
#[derive(Clone)]
pub enum TextureSource {
    File(Rc<GpuTexture>),
    /// A render target by name: `_rt_FullFrameBuffer`, an effect buffer,
    /// `previous`, and so on. The caller supplies these when drawing.
    Target(String),
}

/// A compiled material pass, ready to draw.
pub struct CompiledPass {
    pub shader: String,
    pub program: Program,
    /// Non-sampler uniforms active in the compiled combos.
    pub uniforms: Vec<UniformSpec>,
    pub textures: Vec<(u32, TextureSource)>,
    /// Constant values by lowercased key.
    pub constants: HashMap<String, DynamicVal<ShaderValue>>,
    pub blend: Blend,
}

/// What a pass is built from beyond its material pass.
#[derive(Default)]
pub struct PassOverrides<'a> {
    /// Combo layers applied after the bound texture combos (effect pass, scene).
    pub combos: Vec<&'a HashMap<String, i32>>,
    /// Textures by slot that replace the material's.
    pub textures: Vec<Option<String>>,
    /// Constant layers applied after the material's own.
    pub constants: Vec<&'a HashMap<String, DynamicVal<ShaderValue>>>,
}

impl CompiledPass {
    /// Loads, translates and links a material pass and loads its textures.
    /// A missing file keeps its [`FormatError`] in the error chain.
    pub fn compile(
        ctx: &mut LoadCtx,
        pass: &MaterialPass,
        over: &PassOverrides,
    ) -> anyhow::Result<CompiledPass> {
        use anyhow::Context as _;
        let (gl, vfs, caps, props) = (ctx.gl, ctx.vfs, ctx.caps, ctx.props);
        let name = pass.shader.as_str();
        let (vert, frag) =
            load_shader_source(vfs, name).with_context(|| format!("shader {name}"))?;
        let src = ShaderSource {
            name,
            vertex: &vert,
            fragment: &frag,
        };
        let include = |n: &str| vfs.read_string(&format!("shaders/{n}")).ok();
        let refl = reflect(&src, &include).with_context(|| format!("shader {name}"))?;
        let slot_name = |slot: u32| -> Option<String> {
            let s = slot as usize;
            over.textures
                .get(s)
                .cloned()
                .flatten()
                .or_else(|| pass.textures.get(s).cloned().flatten())
        };
        let combos = build_combos(&refl, &pass.combos, &over.combos, &|slot| {
            slot_name(slot).is_some()
        });
        let (v, f) =
            translate(&src, &combos, &include).with_context(|| format!("shader {name}"))?;
        let program = Program::new(gl, &v, &f)
            .map_err(|e| anyhow::anyhow!("shader {name}: {}", first_error(&e)))?;
        let uniforms = match active_uniforms(&src, &combos, &include) {
            Ok(u) => u,
            Err(e) => {
                program.destroy(gl);
                return Err(anyhow::Error::new(e).context(format!("shader {name}")));
            }
        };
        let mut textures = Vec::new();
        for slot in &refl.textures {
            // A sampler the compiled combos leave out needs no texture (for
            // example genericparticle's light cookie without LIGHTING).
            // SAFETY: the program is linked and the context is current.
            let active = unsafe {
                glow::HasContext::get_uniform_location(
                    gl,
                    program.id,
                    &format!("g_Texture{}", slot.index),
                )
            }
            .is_some();
            if !active {
                continue;
            }
            let Some(tex_name) = slot_name(slot.index).or_else(|| slot.default.clone()) else {
                continue;
            };
            let source = if tex_name.starts_with("_rt_") || tex_name == "previous" {
                TextureSource::Target(tex_name)
            } else {
                match ctx.cache.get(gl, vfs, caps, &tex_name) {
                    Ok(t) => TextureSource::File(t),
                    Err(e) => {
                        program.destroy(gl);
                        return Err(e.context(format!("texture {tex_name}")));
                    }
                }
            };
            textures.push((slot.index, source));
        }
        let mut constants: HashMap<String, DynamicVal<ShaderValue>> = HashMap::new();
        for layer in
            std::iter::once(&pass.constantshadervalues).chain(over.constants.iter().copied())
        {
            for (k, v) in layer {
                constants.insert(k.to_ascii_lowercase(), v.clone());
            }
        }
        for (prop, key) in &pass.usershadervalues {
            if let Some(v) = props.get(prop) {
                let value = match v {
                    wallpapr_formats::UserPropValue::Color(c) => ShaderValue::Vec3(*c),
                    wallpapr_formats::UserPropValue::Float(f) => ShaderValue::Float(*f),
                    wallpapr_formats::UserPropValue::Int(i) => ShaderValue::Float(*i as f32),
                    wallpapr_formats::UserPropValue::Bool(b) => {
                        ShaderValue::Float(f32::from(u8::from(*b)))
                    }
                    wallpapr_formats::UserPropValue::String(s) => ShaderValue::Vec4(
                        wallpapr_formats::util::parse_vec4(s, Vec4::new(0.0, 0.0, 0.0, 1.0)),
                    ),
                };
                constants.insert(key.to_ascii_lowercase(), DynamicVal::constant(value));
            }
        }
        Ok(CompiledPass {
            shader: name.to_string(),
            program,
            uniforms,
            textures,
            constants,
            blend: Blend::from_material(&pass.blending),
        })
    }

    pub fn destroy(self, gl: &glow::Context) {
        self.program.destroy(gl);
    }
}

fn first_error(log: &str) -> String {
    log.lines()
        .find(|l| l.contains("error"))
        .unwrap_or(log.lines().next().unwrap_or(""))
        .trim()
        .to_string()
}

/// Per-draw values for the uniforms the engine provides.
#[derive(Debug, Clone, Copy)]
pub struct DrawUniforms {
    pub mvp: Mat4,
    pub model: Mat4,
    pub view_proj: Mat4,
    pub time: f32,
    pub frametime: f32,
    pub daytime: f32,
    /// Pointer in scene UV (0..1, y down).
    pub pointer: [f32; 2],
    /// Size of the target being drawn into, in pixels.
    pub target_size: (u32, u32),
    /// The object's tint color.
    pub color: [f32; 3],
    /// The object's alpha, multiplied into `g_UserAlpha`.
    pub alpha: f32,
    /// The object's brightness, multiplied into `g_Brightness`.
    pub brightness: f32,
    /// Bound texture sizes by slot.
    pub texture_sizes: [(u32, u32); 8],
    /// `g_EffectTextureProjectionMatrixInverse`: identity for plain layers,
    /// scene size over layer size for effect passes (as anima).
    pub effect_projection_inverse: Mat4,
}

/// Looks up a uniform's constant the way anima does: by its material key
/// (also with the `ui_editor_properties_` prefix), the other stage's keys,
/// its label, then its name without the `g_` or `u_` prefix.
pub fn lookup_constant<'a, T>(spec: &UniformSpec, map: &'a HashMap<String, T>) -> Option<&'a T> {
    if map.is_empty() {
        return None;
    }
    let by_key = |m: &str| {
        let ml = m.to_ascii_lowercase();
        map.get(&ml)
            .or_else(|| map.get(&format!("ui_editor_properties_{ml}")))
    };
    spec.material_key
        .as_deref()
        .and_then(by_key)
        .or_else(|| spec.alt_material_keys.iter().find_map(|m| by_key(m)))
        .or_else(|| {
            spec.label
                .as_ref()
                .and_then(|l| map.get(&l.to_ascii_lowercase()))
        })
        .or_else(|| {
            let short = spec
                .name
                .strip_prefix("g_")
                .or_else(|| spec.name.strip_prefix("u_"))
                .unwrap_or(&spec.name);
            map.get(&short.to_ascii_lowercase())
        })
}

fn set_value(gl: &glow::Context, p: &mut Program, spec: &UniformSpec, v: Vec4) {
    let name = spec.name.as_str();
    match spec.glsl_type.as_str() {
        "float" if spec.array_len.is_none() => p.set_f32(gl, name, v.x),
        "int" | "bool" => p.set_i32(gl, name, v.x.round() as i32),
        "vec2" => p.set_vec2(gl, name, [v.x, v.y]),
        "vec3" => p.set_vec3(gl, name, [v.x, v.y, v.z]),
        "vec4" => p.set_vec4(gl, name, v.to_array()),
        _ => {}
    }
}

fn shader_vec4(v: &ShaderValue) -> Vec4 {
    match v {
        ShaderValue::Float(f) => Vec4::new(*f, *f, *f, *f),
        ShaderValue::Int(i) => Vec4::splat(*i as f32),
        other => other.as_vec4(),
    }
}

impl CompiledPass {
    /// Binds the program, sets texture units for `bound` (slot, texture,
    /// size) and every uniform: engine values first, then constants, then
    /// shader defaults.
    pub fn set_uniforms(&mut self, gl: &glow::Context, u: &DrawUniforms, props: &UserProperties) {
        self.program.bind(gl);
        let p = &mut self.program;
        for slot in 0..8u32 {
            p.set_i32(gl, &format!("g_Texture{slot}"), slot as i32);
            let (w, h) = u.texture_sizes[slot as usize];
            if w > 0 {
                let (w, h) = (w as f32, h as f32);
                p.set_vec4(gl, &format!("g_Texture{slot}Resolution"), [w, h, w, h]);
            }
        }
        let (tw, th) = (u.target_size.0.max(1) as f32, u.target_size.1.max(1) as f32);
        p.set_mat4(gl, "g_ModelViewProjectionMatrix", &u.mvp.to_cols_array());
        p.set_mat4(
            gl,
            "g_EffectModelViewProjectionMatrix",
            &u.mvp.to_cols_array(),
        );
        p.set_mat4(gl, "g_ModelMatrix", &u.model.to_cols_array());
        p.set_mat4(gl, "g_ViewProjectionMatrix", &u.view_proj.to_cols_array());
        p.set_mat4(
            gl,
            "g_EffectTextureProjectionMatrix",
            &Mat4::IDENTITY.to_cols_array(),
        );
        p.set_mat4(
            gl,
            "g_EffectTextureProjectionMatrixInverse",
            &Mat4::IDENTITY.to_cols_array(),
        );
        p.set_f32(gl, "g_Time", u.time);
        p.set_f32(gl, "g_Frametime", u.frametime);
        p.set_f32(gl, "g_Daytime", u.daytime);
        p.set_vec2(gl, "g_PointerPosition", u.pointer);
        p.set_vec2(gl, "g_PointerPositionLast", u.pointer);
        p.set_vec2(gl, "g_ParallaxPosition", [u.pointer[0], 1.0 - u.pointer[1]]);
        p.set_vec2(gl, "g_TexelSize", [1.0 / tw, 1.0 / th]);
        p.set_vec2(gl, "g_TexelSizeHalf", [0.5 / tw, 0.5 / th]);
        p.set_f32(gl, "g_TextureReductionScale", 1.0);
        p.set_vec3(gl, "g_Screen", [tw, th, tw / th]);
        p.set_vec4(gl, "g_Color4", [u.color[0], u.color[1], u.color[2], 1.0]);
        p.set_vec4(gl, "g_Texture0Rotation", [1.0, 0.0, 0.0, 1.0]);
        p.set_vec2(gl, "g_Texture0Translation", [0.0, 0.0]);
        let mut identity3 = [0.0f32; 9];
        identity3[0] = 1.0;
        identity3[4] = 1.0;
        identity3[8] = 1.0;
        p.set_mat3(gl, "g_NormalModelMatrix", &identity3);
        let engine = [
            "g_ModelViewProjectionMatrix",
            "g_EffectModelViewProjectionMatrix",
            "g_ModelMatrix",
            "g_ViewProjectionMatrix",
            "g_EffectTextureProjectionMatrix",
            "g_EffectTextureProjectionMatrixInverse",
            "g_Time",
            "g_Frametime",
            "g_Daytime",
            "g_PointerPosition",
            "g_PointerPositionLast",
            "g_ParallaxPosition",
            "g_TexelSize",
            "g_TexelSizeHalf",
            "g_TextureReductionScale",
            "g_Screen",
            "g_Color4",
            "g_NormalModelMatrix",
        ];
        for spec in &self.uniforms {
            if engine.contains(&spec.name.as_str())
                || (spec.name.starts_with("g_Texture") && spec.name.ends_with("Resolution"))
            {
                continue;
            }
            let value = lookup_constant(spec, &self.constants)
                .map(|c| shader_vec4(&c.resolve_at(props, u.time)))
                .or_else(|| {
                    spec.default.as_ref().map(|d| {
                        let g = |i: usize| {
                            d.get(i)
                                .copied()
                                .unwrap_or(if d.len() == 1 { d[0] } else { 0.0 })
                        };
                        Vec4::new(g(0), g(1), g(2), g(3))
                    })
                });
            let mut value = match value {
                Some(v) => v,
                None if spec.name == "g_Texture0Rotation" => continue,
                None => continue,
            };
            match spec.name.as_str() {
                "g_UserAlpha" | "g_Alpha" => value *= u.alpha,
                "g_Brightness" => value *= u.brightness,
                _ => {}
            }
            set_value(gl, p, spec, value);
        }
        // Object values a shader reads without a constant behind them.
        if !self.uniforms.iter().any(|s| {
            s.name == "g_UserAlpha"
                && (s.default.is_some() || lookup_constant(s, &self.constants).is_some())
        }) {
            p.set_f32(gl, "g_UserAlpha", u.alpha);
        }
        if !self.uniforms.iter().any(|s| {
            s.name == "g_Brightness"
                && (s.default.is_some() || lookup_constant(s, &self.constants).is_some())
        }) {
            p.set_f32(gl, "g_Brightness", u.brightness);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wallpapr_shader::TextureSlot;

    #[test]
    fn combo_order_matches_anima() {
        let refl = Reflection {
            combo_defaults: [("MASK".to_string(), 0), ("MODE".to_string(), 1)].into(),
            textures: vec![TextureSlot {
                index: 1,
                default: None,
                combo: Some("MASK".into()),
                material_key: None,
            }],
            ..Default::default()
        };
        let material: HashMap<String, i32> =
            [("MASK".to_string(), 0), ("MODE".to_string(), 2)].into();
        let scene: HashMap<String, i32> = [("MODE".to_string(), 3)].into();
        let c = build_combos(&refl, &material, &[&scene], &|slot| slot == 1);
        assert_eq!(c["MASK"], 1, "a bound texture beats the material's value");
        assert_eq!(c["MODE"], 3, "the scene's value wins");
        let unbound = build_combos(&refl, &material, &[], &|_| false);
        assert_eq!((unbound["MASK"], unbound["MODE"]), (0, 2));
    }
}
