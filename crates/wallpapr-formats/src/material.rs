// Ported from kabe crates/wpe-formats/src/material.rs at d78c5a2 (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Model, material and effect files.

use std::collections::HashMap;

use glam::Vec2;
use serde_json::Value;

use crate::error::FormatError;
use crate::util::strip_bom;
use crate::value::{
    DynamicVal, FromWeValue, ShaderValue, parse_combos, parse_shader_constants, parse_texture_slots,
};

/// Parsed Wallpaper Engine model definition (`models/*.json`).
#[derive(Debug, Clone, Default)]
pub struct ModelData {
    pub material: String,
    pub puppet: Option<String>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub autosize: bool,
    pub crop_offset: Vec2,
    pub fullscreen: bool,
    pub solid_layer: bool,
    pub passthrough: bool,
    pub no_padding: bool,
}

impl ModelData {
    /// Parses a model file.
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        let text = String::from_utf8_lossy(bytes);
        let root: Value =
            serde_json::from_str(strip_bom(&text)).map_err(|e| FormatError::json("model", e))?;
        Self::from_json(&root)
    }

    pub fn from_json(root: &Value) -> Result<Self, FormatError> {
        let obj = root
            .as_object()
            .ok_or_else(|| FormatError::corrupt("model", "the top level is not an object"))?;
        Ok(Self {
            material: obj
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            puppet: obj
                .get("puppet")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string()),
            width: obj.get("width").and_then(|v| {
                if v.is_null() {
                    None
                } else {
                    Some(f32::from_json_value(v, 0.0))
                }
            }),
            height: obj.get("height").and_then(|v| {
                if v.is_null() {
                    None
                } else {
                    Some(f32::from_json_value(v, 0.0))
                }
            }),
            autosize: obj
                .get("autosize")
                .map(|v| bool::from_json_value(v, false))
                .unwrap_or(false),
            crop_offset: obj
                .get("cropoffset")
                .map(|v| Vec2::from_json_value(v, Vec2::ZERO))
                .unwrap_or(Vec2::ZERO),
            fullscreen: obj
                .get("fullscreen")
                .map(|v| bool::from_json_value(v, false))
                .unwrap_or(false),
            solid_layer: obj
                .get("solidlayer")
                .map(|v| bool::from_json_value(v, false))
                .unwrap_or(false),
            passthrough: obj
                .get("passthrough")
                .map(|v| bool::from_json_value(v, false))
                .unwrap_or(false),
            no_padding: obj
                .get("nopadding")
                .map(|v| bool::from_json_value(v, false))
                .unwrap_or(false),
        })
    }
}

/// A single shader pass inside a `.json` material file.
#[derive(Debug, Clone, Default)]
pub struct MaterialPass {
    pub shader: String,
    pub blending: String,
    pub cullmode: String,
    pub depthtest: String,
    pub depthwrite: String,
    pub alphawriting: Option<String>,
    /// Texture asset names indexed by texture unit slot (`None` = empty/unbound slot).
    pub textures: Vec<Option<String>>,
    pub usertextures: Vec<Option<Value>>,
    pub combos: HashMap<String, i32>,
    pub constantshadervalues: HashMap<String, DynamicVal<ShaderValue>>,
    /// User property name to the material key it sets.
    pub usershadervalues: HashMap<String, String>,
}

/// Parsed Wallpaper Engine material (`materials/*.json`).
#[derive(Debug, Clone, Default)]
pub struct MaterialData {
    pub passes: Vec<MaterialPass>,
}

impl MaterialData {
    /// Parses a material file.
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        let text = String::from_utf8_lossy(bytes);
        let root: Value =
            serde_json::from_str(strip_bom(&text)).map_err(|e| FormatError::json("material", e))?;
        Self::from_json(&root)
    }

    pub fn from_json(root: &Value) -> Result<Self, FormatError> {
        let mut passes = Vec::new();
        if let Some(arr) = root.get("passes").and_then(|v| v.as_array()) {
            passes.reserve(arr.len());
            for item in arr {
                let Some(pobj) = item.as_object() else {
                    continue;
                };
                passes.push(MaterialPass {
                    shader: pobj
                        .get("shader")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    blending: pobj
                        .get("blending")
                        .and_then(|v| v.as_str())
                        .unwrap_or("normal")
                        .to_string(),
                    cullmode: pobj
                        .get("cullmode")
                        .and_then(|v| v.as_str())
                        .unwrap_or("nocull")
                        .to_string(),
                    depthtest: pobj
                        .get("depthtest")
                        .and_then(|v| v.as_str())
                        .unwrap_or("disabled")
                        .to_string(),
                    depthwrite: pobj
                        .get("depthwrite")
                        .and_then(|v| v.as_str())
                        .unwrap_or("disabled")
                        .to_string(),
                    alphawriting: pobj
                        .get("alphawriting")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    textures: pobj
                        .get("textures")
                        .and_then(|v| v.as_array())
                        .map(|a| parse_texture_slots(a))
                        .unwrap_or_default(),
                    usertextures: pobj
                        .get("usertextures")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .map(|x| if x.is_null() { None } else { Some(x.clone()) })
                                .collect()
                        })
                        .unwrap_or_default(),
                    combos: parse_combos(pobj.get("combos")),
                    constantshadervalues: parse_shader_constants(pobj.get("constantshadervalues")),
                    usershadervalues: pobj
                        .get("usershadervalues")
                        .and_then(|v| v.as_object())
                        .map(|o| {
                            o.iter()
                                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            }
        }
        Ok(Self { passes })
    }
}

/// Offscreen FBO declaration in `effects/*/effect.json`.
#[derive(Debug, Clone)]
pub struct EffectFbo {
    pub name: String,
    pub scale: f32,
    pub format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fit: Option<f32>,
    pub unique: bool,
}

impl Default for EffectFbo {
    fn default() -> Self {
        Self {
            name: String::new(),
            scale: 1.0,
            format: "rgba8888".to_string(),
            width: None,
            height: None,
            fit: None,
            unique: false,
        }
    }
}

/// Texture/FBO binding on an effect pass (`bind: [{ name, index }]`).
#[derive(Debug, Clone)]
pub struct EffectBind {
    pub name: String,
    pub index: usize,
}

/// A single pass inside `effects/*/effect.json`.
#[derive(Debug, Clone, Default)]
pub struct EffectPass {
    pub material: Option<String>,
    pub bind: Vec<EffectBind>,
    pub command: Option<String>,
    pub source: Option<String>,
    pub target: Option<String>,
    pub compose: bool,
    pub combos: HashMap<String, i32>,
    pub constantshadervalues: HashMap<String, DynamicVal<ShaderValue>>,
    pub textures: Vec<Option<String>>,
    pub usertextures: Vec<Option<Value>>,
}

/// Parsed Wallpaper Engine effect definition (`effects/*/effect.json`).
#[derive(Debug, Clone, Default)]
pub struct EffectData {
    pub name: String,
    pub fbos: Vec<EffectFbo>,
    pub passes: Vec<EffectPass>,
    pub dependencies: Vec<String>,
}

impl EffectData {
    /// Parses a effect file.
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        let text = String::from_utf8_lossy(bytes);
        let root: Value =
            serde_json::from_str(strip_bom(&text)).map_err(|e| FormatError::json("effect", e))?;
        Self::from_json(&root)
    }

    pub fn from_json(root: &Value) -> Result<Self, FormatError> {
        let obj = root
            .as_object()
            .ok_or_else(|| FormatError::corrupt("effect", "the top level is not an object"))?;
        let name = obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let mut fbos = Vec::new();
        if let Some(arr) = obj.get("fbos").and_then(|v| v.as_array()) {
            for item in arr {
                let Some(fo) = item.as_object() else {
                    continue;
                };
                fbos.push(EffectFbo {
                    name: fo
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    scale: fo
                        .get("scale")
                        .map(|v| f32::from_json_value(v, 1.0))
                        .unwrap_or(1.0),
                    format: fo
                        .get("format")
                        .and_then(|v| v.as_str())
                        .unwrap_or("rgba8888")
                        .to_string(),
                    width: fo.get("width").and_then(|v| v.as_u64()).map(|n| n as u32),
                    height: fo.get("height").and_then(|v| v.as_u64()).map(|n| n as u32),
                    fit: fo.get("fit").and_then(|v| v.as_f64()).map(|n| n as f32),
                    unique: fo
                        .get("unique")
                        .map(|v| bool::from_json_value(v, false))
                        .unwrap_or(false),
                });
            }
        }

        let mut passes = Vec::new();
        if let Some(arr) = obj.get("passes").and_then(|v| v.as_array()) {
            for item in arr {
                let Some(po) = item.as_object() else {
                    continue;
                };
                let mut bind = Vec::new();
                if let Some(barr) = po.get("bind").and_then(|v| v.as_array()) {
                    for bitem in barr {
                        if let Some(bo) = bitem.as_object() {
                            let bname = bo
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let bindex = bo
                                .get("index")
                                .map(|v| i32::from_json_value(v, 0).max(0) as usize)
                                .unwrap_or(0);
                            bind.push(EffectBind {
                                name: bname,
                                index: bindex,
                            });
                        }
                    }
                }
                passes.push(EffectPass {
                    material: po
                        .get("material")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                    bind,
                    command: po
                        .get("command")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                    source: po
                        .get("source")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                    target: po
                        .get("target")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                    compose: po
                        .get("compose")
                        .map(|v| bool::from_json_value(v, false))
                        .unwrap_or(false),
                    combos: parse_combos(po.get("combos")),
                    constantshadervalues: parse_shader_constants(po.get("constantshadervalues")),
                    textures: po
                        .get("textures")
                        .and_then(|v| v.as_array())
                        .map(|a| parse_texture_slots(a))
                        .unwrap_or_default(),
                    usertextures: po
                        .get("usertextures")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .map(|x| if x.is_null() { None } else { Some(x.clone()) })
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            }
        }

        let dependencies = obj
            .get("dependencies")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        Ok(Self {
            name,
            fbos,
            passes,
            dependencies,
        })
    }
}
