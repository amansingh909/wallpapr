//! Translates Wallpaper Engine shaders (GLSL with HLSL habits, `#include`d
//! headers and `// {json}` annotations) to GLSL ES 3.00, and reads the
//! uniform, texture and combo metadata from their comments.
//!
//! Headers such as `common.h` are never embedded here: callers pass an
//! `include` resolver that reads them from the user's Wallpaper Engine
//! assets folder.

use std::collections::BTreeMap;

use serde_json::Value;

mod preprocess;
mod reflect;
mod typefix;

#[cfg(test)]
mod anima_tests;

use preprocess::{expand_includes, preprocess};
use reflect::{RawUniform, UniformKind, filter_active_lines, parse_combo_defaults, parse_uniforms};

/// One shader: its name (for messages) and both stages' text.
#[derive(Debug, Clone, Copy)]
pub struct ShaderSource<'a> {
    pub name: &'a str,
    pub vertex: &'a str,
    pub fragment: &'a str,
}

/// A uniform declared by the shader.
#[derive(Debug, Clone, PartialEq)]
pub struct UniformSpec {
    pub name: String,
    /// The GLSL type as declared: `float`, `vec2`, `vec3`, `vec4`, `int`,
    /// `bool`, `mat3`, `mat4` or `sampler2D`.
    pub glsl_type: String,
    pub array_len: Option<u32>,
    /// The key material and effect files use to set this uniform.
    pub material_key: Option<String>,
    /// Keys the other stage used for the same uniform.
    pub alt_material_keys: Vec<String>,
    pub label: Option<String>,
    pub default: Option<Vec<f32>>,
}

/// A texture slot (`g_TextureN`).
#[derive(Debug, Clone, PartialEq)]
pub struct TextureSlot {
    pub index: u32,
    /// The texture to use when the material binds none.
    pub default: Option<String>,
    /// The combo to set to 1 when a texture is bound.
    pub combo: Option<String>,
    pub material_key: Option<String>,
}

/// What a shader declares.
#[derive(Debug, Clone, Default)]
pub struct Reflection {
    pub uniforms: Vec<UniformSpec>,
    pub textures: Vec<TextureSlot>,
    /// Defaults from `// [COMBO]` lines; the fragment stage wins a clash.
    pub combo_defaults: BTreeMap<String, i32>,
}

#[derive(Debug, thiserror::Error)]
pub enum ShaderError {
    #[error("shader include {0} not found")]
    MissingInclude(String),
    #[error("shader {shader}: {detail}")]
    Syntax { shader: String, detail: String },
}

/// Deepest bracket nesting accepted. The rewrite passes recurse on
/// brackets, so a limit keeps a hostile shader from exhausting the stack.
pub const MAX_NESTING: usize = 64;

/// Refuses text whose `(` or `[` nesting goes past [`MAX_NESTING`].
fn check_nesting(name: &str, text: &str) -> Result<(), ShaderError> {
    let mut depth = 0usize;
    for b in text.bytes() {
        match b {
            b'(' | b'[' => {
                depth += 1;
                if depth > MAX_NESTING {
                    return Err(ShaderError::Syntax {
                        shader: name.to_string(),
                        detail: format!("brackets nest deeper than {MAX_NESTING}"),
                    });
                }
            }
            b')' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

/// Expands one stage's includes and checks its nesting.
fn expand_checked(
    name: &str,
    text: &str,
    include: &dyn Fn(&str) -> Option<String>,
) -> Result<String, ShaderError> {
    let out = expand_includes(text, include)?;
    check_nesting(name, &out)?;
    Ok(out)
}

fn check(src: &ShaderSource) -> Result<(), ShaderError> {
    for (stage, text) in [("vertex", src.vertex), ("fragment", src.fragment)] {
        if !text.contains("main") {
            return Err(ShaderError::Syntax {
                shader: src.name.to_string(),
                detail: format!("{stage} stage has no main"),
            });
        }
    }
    Ok(())
}

fn glsl_type(kind: &UniformKind) -> (&'static str, Option<u32>) {
    match kind {
        UniformKind::Float => ("float", None),
        UniformKind::FloatArray(n) => ("float", Some(*n as u32)),
        UniformKind::Int => ("int", None),
        UniformKind::Bool => ("bool", None),
        UniformKind::Vec2 => ("vec2", None),
        UniformKind::Vec3 => ("vec3", None),
        UniformKind::Vec4 => ("vec4", None),
        UniformKind::Mat3 => ("mat3", None),
        UniformKind::Mat4 => ("mat4", None),
        UniformKind::Sampler => ("sampler2D", None),
        UniformKind::Other => ("other", None),
    }
}

/// Numbers from an annotation's `default`: a number, a bool, a
/// space separated string or an array. Texture names give `None`.
fn default_numbers(v: &Value) -> Option<Vec<f32>> {
    match v {
        Value::Number(n) => Some(vec![n.as_f64()? as f32]),
        Value::Bool(b) => Some(vec![if *b { 1.0 } else { 0.0 }]),
        Value::String(s) => {
            let parts: Vec<f32> = s
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|p| !p.is_empty())
                .map(|p| p.parse().ok())
                .collect::<Option<_>>()?;
            (!parts.is_empty()).then_some(parts)
        }
        Value::Array(a) => a.iter().map(|x| x.as_f64().map(|f| f as f32)).collect(),
        _ => None,
    }
}

/// Merges the two stages' uniforms the way anima does: the wider vector
/// type wins, the first material key is kept and others are listed.
fn merge_uniforms(frag: Vec<RawUniform>, vert: Vec<RawUniform>) -> Vec<RawUniform> {
    let rank = |k: &UniformKind| match k {
        UniformKind::Float => 1,
        UniformKind::Vec2 => 2,
        UniformKind::Vec3 => 3,
        UniformKind::Vec4 => 4,
        _ => 0,
    };
    let mut all = frag;
    for u in vert {
        if let Some(existing) = all.iter_mut().find(|x| x.name == u.name) {
            if rank(&u.kind) > rank(&existing.kind) {
                existing.kind = u.kind.clone();
                if u.default.is_some() {
                    existing.default = u.default.clone();
                }
            }
            match (&existing.material, u.material) {
                (None, m) => existing.material = m,
                (Some(cur), Some(m)) if *cur != m && !existing.alt_materials.contains(&m) => {
                    existing.alt_materials.push(m)
                }
                _ => {}
            }
            if existing.label.is_none() {
                existing.label = u.label;
            }
            if existing.default.is_none() {
                existing.default = u.default;
            }
            if existing.default_tex.is_none() {
                existing.default_tex = u.default_tex;
            }
            if existing.combo.is_none() {
                existing.combo = u.combo;
            }
        } else {
            all.push(u);
        }
    }
    all
}

fn public_uniform(u: &RawUniform) -> UniformSpec {
    let (ty, array_len) = glsl_type(&u.kind);
    UniformSpec {
        name: u.name.clone(),
        glsl_type: ty.to_string(),
        array_len,
        material_key: u.material.clone(),
        alt_material_keys: u.alt_materials.clone(),
        label: u.label.clone(),
        default: u.default.as_ref().and_then(default_numbers),
    }
}

fn combo_list(combos: &BTreeMap<String, i32>) -> Vec<(String, i32)> {
    combos.iter().map(|(k, v)| (k.clone(), *v)).collect()
}

/// The uniforms both stages declare in the branches `combos` keep.
pub fn active_uniforms(
    src: &ShaderSource,
    combos: &BTreeMap<String, i32>,
    include: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<UniformSpec>, ShaderError> {
    let list = combo_list(combos);
    let vert = expand_checked(src.name, src.vertex, include)?;
    let frag = expand_checked(src.name, src.fragment, include)?;
    let merged = merge_uniforms(
        parse_uniforms(&filter_active_lines(&frag, &list)),
        parse_uniforms(&filter_active_lines(&vert, &list)),
    );
    Ok(merged
        .iter()
        .filter(|u| u.kind != UniformKind::Sampler)
        .map(public_uniform)
        .collect())
}

/// Reads a shader's combo defaults, texture slots and uniforms (the
/// uniforms in the branches the combo defaults keep).
pub fn reflect(
    src: &ShaderSource,
    include: &dyn Fn(&str) -> Option<String>,
) -> Result<Reflection, ShaderError> {
    let vert = expand_checked(src.name, src.vertex, include)?;
    let frag = expand_checked(src.name, src.fragment, include)?;
    let mut combo_defaults = BTreeMap::new();
    for (k, v) in parse_combo_defaults(&vert)
        .into_iter()
        .chain(parse_combo_defaults(&frag))
    {
        combo_defaults.insert(k, v);
    }
    // Texture slots come from every declaration, as anima infers texture combos.
    let mut textures: Vec<TextureSlot> = Vec::new();
    for u in merge_uniforms(parse_uniforms(&frag), parse_uniforms(&vert)) {
        let Some(slot) = u.slot else { continue };
        if !textures.iter().any(|t| t.index == slot as u32) {
            textures.push(TextureSlot {
                index: slot as u32,
                default: u.default_tex,
                combo: u.combo,
                material_key: u.material,
            });
        }
    }
    textures.sort_by_key(|t| t.index);
    let uniforms = active_uniforms(src, &combo_defaults, include)?;
    Ok(Reflection {
        uniforms,
        textures,
        combo_defaults,
    })
}

/// Translates both stages to GLSL ES 3.00 with `combos` defined. Each
/// output starts with `#version 300 es` and sets `precision highp float`.
pub fn translate(
    src: &ShaderSource,
    combos: &BTreeMap<String, i32>,
    include: &dyn Fn(&str) -> Option<String>,
) -> Result<(String, String), ShaderError> {
    check(src)?;
    let list = combo_list(combos);
    let vs = preprocess(&expand_checked(src.name, src.vertex, include)?, true, &list);
    let fs = preprocess(
        &expand_checked(src.name, src.fragment, include)?,
        false,
        &list,
    );
    let (vs, fs) = typefix::reconcile_varyings(&vs, &fs);
    let fs = typefix::demote_unmatched_inputs(&vs, &fs);
    let (vs, fs) = typefix::reconcile_uniforms(&vs, &fs);
    let (vs, fs) = typefix::lower_large_varying_kernels(&vs, &fs);
    let fs = typefix::make_written_inputs_mutable(&fs);
    Ok((vs, fs))
}
