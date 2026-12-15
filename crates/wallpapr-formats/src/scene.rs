// Ported from kabe crates/wpe-formats/src/scene.rs at d78c5a2 (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! The scene file: camera, general settings and the object list.

use std::collections::HashMap;

use glam::{Vec2, Vec3};
use serde_json::{Map, Value};

use crate::error::FormatError;
use crate::util::strip_bom;
use crate::value::{
    DynamicVal, FromWeValue, ShaderValue, parse_combos, parse_shader_constants, parse_texture_slots,
};

#[derive(Debug, Clone)]
pub struct SceneCamera {
    pub center: Vec3,
    pub eye: Vec3,
    pub up: Vec3,
}

impl Default for SceneCamera {
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            eye: Vec3::new(0.0, 0.0, 1.0),
            up: Vec3::Y,
        }
    }
}

/// Orthogonal projection settings in `scene.json`.
#[derive(Debug, Clone, Copy)]
pub struct OrthogonalProjection {
    pub width: f32,
    pub height: f32,
    pub auto: bool,
}

impl Default for OrthogonalProjection {
    fn default() -> Self {
        Self {
            width: 1920.0,
            height: 1080.0,
            auto: true,
        }
    }
}

/// General scene settings in `scene.json`.
#[derive(Debug, Clone)]
pub struct SceneGeneral {
    pub clear_color: DynamicVal<Vec3>,
    pub ambient_color: DynamicVal<Vec3>,
    pub skylight_color: DynamicVal<Vec3>,
    pub clear_enabled: bool,
    pub bloom: DynamicVal<bool>,
    pub bloom_strength: DynamicVal<f32>,
    pub bloom_threshold: DynamicVal<f32>,
    pub bloom_tint: DynamicVal<Vec3>,
    pub hdr: bool,
    pub camera_parallax: DynamicVal<bool>,
    pub camera_parallax_amount: DynamicVal<f32>,
    pub camera_parallax_delay: DynamicVal<f32>,
    pub camera_parallax_mouse_influence: DynamicVal<f32>,
    pub camera_shake: DynamicVal<bool>,
    pub camera_shake_amplitude: DynamicVal<f32>,
    pub camera_shake_roughness: DynamicVal<f32>,
    pub camera_shake_speed: DynamicVal<f32>,
    pub orthogonal_projection: OrthogonalProjection,
    pub fov: f32,
    pub nearz: f32,
    pub farz: f32,
    pub zoom: f32,
}

impl Default for SceneGeneral {
    fn default() -> Self {
        Self {
            clear_color: DynamicVal::constant(Vec3::ZERO),
            ambient_color: DynamicVal::constant(Vec3::splat(0.2)),
            skylight_color: DynamicVal::constant(Vec3::splat(0.3)),
            clear_enabled: true,
            bloom: DynamicVal::constant(false),
            bloom_strength: DynamicVal::constant(2.0),
            bloom_threshold: DynamicVal::constant(0.65),
            bloom_tint: DynamicVal::constant(Vec3::ONE),
            hdr: false,
            camera_parallax: DynamicVal::constant(false),
            camera_parallax_amount: DynamicVal::constant(0.5),
            camera_parallax_delay: DynamicVal::constant(0.1),
            camera_parallax_mouse_influence: DynamicVal::constant(1.0),
            camera_shake: DynamicVal::constant(false),
            camera_shake_amplitude: DynamicVal::constant(0.5),
            camera_shake_roughness: DynamicVal::constant(1.0),
            camera_shake_speed: DynamicVal::constant(3.0),
            orthogonal_projection: OrthogonalProjection::default(),
            fov: 50.0,
            nearz: 0.01,
            farz: 10000.0,
            zoom: 1.0,
        }
    }
}

/// Per-pass override stored inside an object's `effects[]` entry in `scene.json`.
#[derive(Debug, Clone, Default)]
pub struct ObjectEffectPassOverride {
    pub id: i32,
    pub combos: HashMap<String, i32>,
    pub constant_shader_values: HashMap<String, DynamicVal<ShaderValue>>,
    pub textures: Vec<Option<String>>,
    pub user_textures: Vec<Option<Value>>,
}

/// An effect attached to a scene object (image or text).
#[derive(Debug, Clone)]
pub struct ObjectEffect {
    pub id: i32,
    pub name: String,
    pub file: String,
    pub visible: DynamicVal<bool>,
    pub passes: Vec<ObjectEffectPassOverride>,
}

/// Puppet animation layer attached to an image object in `scene.json`.
#[derive(Debug, Clone)]
pub struct AnimationLayer {
    pub id: i32,
    pub animation: i32,
    pub name: String,
    pub rate: DynamicVal<f32>,
    pub blend: DynamicVal<f32>,
    pub additive: bool,
    pub visible: DynamicVal<bool>,
}

/// Image / puppet mesh object in `scene.json`.
#[derive(Debug, Clone)]
pub struct ImageObject {
    pub model_path: String,
    pub alpha: DynamicVal<f32>,
    pub color: DynamicVal<Vec3>,
    pub brightness: DynamicVal<f32>,
    pub color_blend_mode: i32,
    pub alignment: String,
    pub size: Vec2,
    pub copy_background: bool,
    pub clamp_uvs: bool,
    pub perspective: bool,
    pub solid: bool,
    pub instance_textures: Vec<Option<String>>,
    pub instance_override: Option<Value>,
    pub effects: Vec<ObjectEffect>,
    pub animation_layers: Vec<AnimationLayer>,
}

/// Per-instance particle overrides in `scene.json`.
#[derive(Debug, Clone, Default)]
pub struct ParticleInstanceOverride {
    pub alpha: Option<DynamicVal<f32>>,
    pub color: Option<DynamicVal<Vec3>>,
    pub colorn: Option<DynamicVal<Vec3>>,
    pub count: Option<DynamicVal<f32>>,
    pub lifetime: Option<DynamicVal<f32>>,
    pub rate: Option<DynamicVal<f32>>,
    pub size: Option<DynamicVal<f32>>,
    pub speed: Option<DynamicVal<f32>>,
    pub override_texture: Option<String>,
    pub raw: Option<Value>,
}

/// Particle system instance in `scene.json`.
#[derive(Debug, Clone)]
pub struct ParticleObject {
    pub particle_path: Option<String>,
    pub inline_particle: Option<Value>,
    pub instance_override: ParticleInstanceOverride,
}

/// Text layer object in `scene.json`.
#[derive(Debug, Clone)]
pub struct TextObject {
    pub text: DynamicVal<String>,
    pub font: String,
    pub pointsize: DynamicVal<f32>,
    pub size: Vec2,
    pub color: DynamicVal<Vec3>,
    pub alpha: DynamicVal<f32>,
    pub brightness: DynamicVal<f32>,
    pub horizontal_align: String,
    pub vertical_align: String,
    pub padding: f32,
    pub padding_xy: Vec2,
    pub limit_width: bool,
    pub max_width: f32,
    pub background_color: Vec3,
    pub opaque_background: bool,
    pub effects: Vec<ObjectEffect>,
}

/// Audio/sound object in `scene.json`.
#[derive(Debug, Clone)]
pub struct SoundObject {
    pub sounds: Vec<String>,
    pub playback_mode: String,
    pub volume: DynamicVal<f32>,
    pub min_time: f32,
    pub max_time: f32,
    pub start_silent: bool,
}

/// Specialized payload for a `SceneObject`.
// A scene holds tens of objects, so variant size does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum ObjectKind {
    Image(ImageObject),
    Particle(ParticleObject),
    Text(TextObject),
    Sound(SoundObject),
    /// Anything else: groups, lights, models and unknown kinds.
    Other,
}

/// A single scene graph node in `scene.json`.
#[derive(Debug, Clone)]
pub struct SceneObject {
    pub id: i64,
    pub name: String,
    pub parent: Option<i64>,
    pub attachment: Option<String>,
    pub dependencies: Vec<i64>,
    pub origin: DynamicVal<Vec3>,
    pub scale: DynamicVal<Vec3>,
    pub angles: DynamicVal<Vec3>,
    pub visible: DynamicVal<bool>,
    pub parallax_depth: DynamicVal<Vec2>,
    pub lock_transforms: bool,
    pub kind: ObjectKind,
    /// The object's JSON as written, for parts later phases read.
    pub raw: Value,
}

/// A parsed scene file.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub camera: SceneCamera,
    pub general: SceneGeneral,
    pub objects: Vec<SceneObject>,
}

impl Scene {
    /// Parses a scene file. Objects that are not JSON objects are skipped.
    pub fn parse(bytes: &[u8]) -> Result<Scene, FormatError> {
        let text = String::from_utf8_lossy(bytes);
        let root: Value =
            serde_json::from_str(strip_bom(&text)).map_err(|e| FormatError::json("scene", e))?;
        if !root.is_object() {
            return Err(FormatError::corrupt(
                "scene",
                "the top level is not an object",
            ));
        }
        let camera = parse_camera(root.get("camera"));
        let general = parse_general(root.get("general"));
        let objects = root
            .get("objects")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .map(parse_scene_object)
            .collect();
        Ok(Scene {
            camera,
            general,
            objects,
        })
    }
}

fn parse_camera(v: Option<&Value>) -> SceneCamera {
    let Some(obj) = v.and_then(|x| x.as_object()) else {
        return SceneCamera::default();
    };
    let d = SceneCamera::default();
    SceneCamera {
        center: obj
            .get("center")
            .map(|c| Vec3::from_json_value(c, d.center))
            .unwrap_or(d.center),
        eye: obj
            .get("eye")
            .map(|c| Vec3::from_json_value(c, d.eye))
            .unwrap_or(d.eye),
        up: obj
            .get("up")
            .map(|c| Vec3::from_json_value(c, d.up))
            .unwrap_or(d.up),
    }
}

fn parse_general(v: Option<&Value>) -> SceneGeneral {
    let mut g = SceneGeneral::default();
    let Some(obj) = v.and_then(|x| x.as_object()) else {
        return g;
    };

    g.clear_color = DynamicVal::parse_json(obj.get("clearcolor"), Vec3::ZERO);
    g.ambient_color = DynamicVal::parse_json(obj.get("ambientcolor"), Vec3::splat(0.2));
    g.skylight_color = DynamicVal::parse_json(obj.get("skylightcolor"), Vec3::splat(0.3));
    g.clear_enabled = obj
        .get("clearenabled")
        .map(|v| bool::from_json_value(v, true))
        .unwrap_or(true);
    g.bloom = DynamicVal::parse_json(obj.get("bloom"), false);
    g.bloom_strength = DynamicVal::parse_json(obj.get("bloomstrength"), 2.0);
    g.bloom_threshold = DynamicVal::parse_json(obj.get("bloomthreshold"), 0.65);
    g.bloom_tint = DynamicVal::parse_json(obj.get("bloomtint"), Vec3::ONE);
    g.hdr = obj
        .get("hdr")
        .map(|v| bool::from_json_value(v, false))
        .unwrap_or(false);

    g.camera_parallax = DynamicVal::parse_json(obj.get("cameraparallax"), false);
    g.camera_parallax_amount = DynamicVal::parse_json(obj.get("cameraparallaxamount"), 0.5);
    g.camera_parallax_delay = DynamicVal::parse_json(obj.get("cameraparallaxdelay"), 0.1);
    g.camera_parallax_mouse_influence =
        DynamicVal::parse_json(obj.get("cameraparallaxmouseinfluence"), 1.0);

    g.camera_shake = DynamicVal::parse_json(obj.get("camerashake"), false);
    g.camera_shake_amplitude = DynamicVal::parse_json(obj.get("camerashakeamplitude"), 0.5);
    g.camera_shake_roughness = DynamicVal::parse_json(obj.get("camerashakeroughness"), 1.0);
    g.camera_shake_speed = DynamicVal::parse_json(obj.get("camerashakespeed"), 3.0);

    if let Some(op) = obj.get("orthogonalprojection").and_then(|x| x.as_object()) {
        g.orthogonal_projection = OrthogonalProjection {
            width: op
                .get("width")
                .map(|v| f32::from_json_value(v, 1920.0))
                .unwrap_or(1920.0),
            height: op
                .get("height")
                .map(|v| f32::from_json_value(v, 1080.0))
                .unwrap_or(1080.0),
            auto: op
                .get("auto")
                .map(|v| bool::from_json_value(v, false))
                .unwrap_or(false),
        };
    } else if let Some(b) = obj.get("orthogonalprojection").and_then(|x| x.as_bool()) {
        g.orthogonal_projection.auto = b;
    }

    g.fov = obj
        .get("fov")
        .map(|v| f32::from_json_value(v, 50.0))
        .unwrap_or(50.0);
    g.nearz = obj
        .get("nearz")
        .map(|v| f32::from_json_value(v, 0.01))
        .unwrap_or(0.01);
    g.farz = obj
        .get("farz")
        .map(|v| f32::from_json_value(v, 10000.0))
        .unwrap_or(10000.0);
    g.zoom = obj
        .get("zoom")
        .map(|v| f32::from_json_value(v, 1.0))
        .unwrap_or(1.0);

    g
}

fn parse_scene_object(obj: &Map<String, Value>) -> SceneObject {
    let id = obj
        .get("id")
        .map(|v| i32::from_json_value(v, 0))
        .unwrap_or(0) as i64;
    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let parent = obj
        .get("parent")
        .and_then(|v| {
            if v.is_null() {
                None
            } else {
                Some(i32::from_json_value(v, -1) as i64)
            }
        })
        .filter(|&p| p >= 0);
    let attachment = obj
        .get("attachment")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let dependencies = obj
        .get("dependencies")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|x| x.as_i64()).collect())
        .unwrap_or_default();

    let origin = DynamicVal::parse_json(obj.get("origin"), Vec3::ZERO);
    let scale = DynamicVal::parse_json(obj.get("scale"), Vec3::ONE);
    let angles = DynamicVal::parse_json(obj.get("angles"), Vec3::ZERO);
    let visible = DynamicVal::parse_json(obj.get("visible"), true);
    let parallax_depth = DynamicVal::parse_json(obj.get("parallaxDepth"), Vec2::ONE);
    let lock_transforms = obj
        .get("locktransforms")
        .map(|v| bool::from_json_value(v, false))
        .unwrap_or(false);

    let has_text = obj.get("text").is_some_and(|v| !v.is_null());
    let image_model = obj
        .get("image")
        .or_else(|| obj.get("model"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let has_particle = obj.get("particle").is_some_and(|v| !v.is_null());
    let has_sound = obj.get("sound").is_some_and(|v| !v.is_null());

    let kind = if has_text {
        ObjectKind::Text(parse_text_object(obj))
    } else if let Some(model_path) = image_model {
        ObjectKind::Image(parse_image_object(obj, model_path))
    } else if has_particle {
        ObjectKind::Particle(parse_particle_object(obj))
    } else if has_sound {
        ObjectKind::Sound(parse_sound_object(obj))
    } else {
        ObjectKind::Other
    };

    SceneObject {
        id,
        name,
        parent,
        attachment,
        dependencies,
        origin,
        scale,
        angles,
        visible,
        parallax_depth,
        lock_transforms,
        kind,
        raw: Value::Object(obj.clone()),
    }
}

fn parse_image_object(obj: &Map<String, Value>, model_path: &str) -> ImageObject {
    let alpha = DynamicVal::parse_json(obj.get("alpha"), 1.0);
    let color = DynamicVal::parse_json(obj.get("color"), Vec3::ONE);
    let brightness = DynamicVal::parse_json(obj.get("brightness"), 1.0);
    let color_blend_mode = obj
        .get("colorBlendMode")
        .map(|v| i32::from_json_value(v, 0))
        .unwrap_or(0);
    let alignment = obj
        .get("alignment")
        .and_then(|v| v.as_str())
        .unwrap_or("center")
        .to_string();
    let size = obj
        .get("size")
        .map(|v| Vec2::from_json_value(v, Vec2::ZERO))
        .unwrap_or(Vec2::ZERO);
    let copy_background = obj
        .get("copybackground")
        .map(|v| bool::from_json_value(v, false))
        .unwrap_or(false);
    let clamp_uvs = obj
        .get("clampuvs")
        .map(|v| bool::from_json_value(v, false))
        .unwrap_or(false);
    let perspective = obj
        .get("perspective")
        .map(|v| bool::from_json_value(v, false))
        .unwrap_or(false);
    let solid = obj
        .get("solid")
        .map(|v| bool::from_json_value(v, false))
        .unwrap_or(false);

    let instance_override = obj.get("instanceoverride").cloned();
    let mut instance_textures = Vec::new();
    if let Some(tex_arr) = obj
        .get("instanceoverride")
        .and_then(|v| v.get("textures"))
        .and_then(|v| v.as_array())
    {
        instance_textures = parse_texture_slots(tex_arr);
    } else if let Some(tex_arr) = obj
        .get("config")
        .and_then(|v| v.get("textures"))
        .and_then(|v| v.as_array())
    {
        instance_textures = parse_texture_slots(tex_arr);
    }

    let effects = parse_object_effects(obj.get("effects"));
    let animation_layers = parse_animation_layers(obj.get("animationlayers"));

    ImageObject {
        model_path: model_path.to_string(),
        alpha,
        color,
        brightness,
        color_blend_mode,
        alignment,
        size,
        copy_background,
        clamp_uvs,
        perspective,
        solid,
        instance_textures,
        instance_override,
        effects,
        animation_layers,
    }
}

fn parse_particle_object(obj: &Map<String, Value>) -> ParticleObject {
    let (particle_path, inline_particle) = match obj.get("particle") {
        Some(Value::String(s)) => (Some(s.clone()), None),
        Some(v) if v.is_object() => (None, Some(v.clone())),
        _ => (None, None),
    };

    let mut inst = ParticleInstanceOverride::default();
    if let Some(ov) = obj.get("instanceoverride").and_then(|v| v.as_object()) {
        if let Some(v) = ov.get("alpha") {
            inst.alpha = Some(DynamicVal::parse_json(Some(v), 1.0));
        }
        if let Some(v) = ov.get("color") {
            inst.color = Some(DynamicVal::parse_json(Some(v), Vec3::ONE));
        }
        if let Some(v) = ov.get("colorn") {
            inst.colorn = Some(DynamicVal::parse_json(Some(v), Vec3::ONE));
        }
        if let Some(v) = ov.get("count") {
            inst.count = Some(DynamicVal::parse_json(Some(v), 1.0));
        }
        if let Some(v) = ov.get("lifetime") {
            inst.lifetime = Some(DynamicVal::parse_json(Some(v), 1.0));
        }
        if let Some(v) = ov.get("rate") {
            inst.rate = Some(DynamicVal::parse_json(Some(v), 1.0));
        }
        if let Some(v) = ov.get("size") {
            inst.size = Some(DynamicVal::parse_json(Some(v), 1.0));
        }
        if let Some(v) = ov.get("speed") {
            inst.speed = Some(DynamicVal::parse_json(Some(v), 1.0));
        }
        inst.override_texture = ov
            .get("overridetexture")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        inst.raw = obj.get("instanceoverride").cloned();
    }

    ParticleObject {
        particle_path,
        inline_particle,
        instance_override: inst,
    }
}

fn parse_text_object(obj: &Map<String, Value>) -> TextObject {
    let padding_xy = obj
        .get("padding")
        .map(|v| Vec2::from_json_value(v, Vec2::ZERO))
        .unwrap_or(Vec2::ZERO);
    TextObject {
        text: DynamicVal::parse_json(obj.get("text"), String::new()),
        font: obj
            .get("font")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        pointsize: DynamicVal::parse_json(obj.get("pointsize"), 24.0),
        size: obj
            .get("size")
            .map(|v| Vec2::from_json_value(v, Vec2::ZERO))
            .unwrap_or(Vec2::ZERO),
        color: DynamicVal::parse_json(obj.get("color"), Vec3::ONE),
        alpha: DynamicVal::parse_json(obj.get("alpha"), 1.0),
        brightness: DynamicVal::parse_json(obj.get("brightness"), 1.0),
        horizontal_align: obj
            .get("horizontalalign")
            .and_then(|v| v.as_str())
            .unwrap_or("center")
            .to_string(),
        vertical_align: obj
            .get("verticalalign")
            .and_then(|v| v.as_str())
            .unwrap_or("center")
            .to_string(),
        padding: padding_xy.x,
        padding_xy,
        limit_width: obj
            .get("limitwidth")
            .map(|v| bool::from_json_value(v, false))
            .unwrap_or(false),
        max_width: obj
            .get("maxwidth")
            .map(|v| f32::from_json_value(v, 0.0))
            .unwrap_or(0.0),
        background_color: obj
            .get("backgroundcolor")
            .map(|v| Vec3::from_json_value(v, Vec3::ZERO))
            .unwrap_or(Vec3::ZERO),
        opaque_background: obj
            .get("opaquebackground")
            .map(|v| bool::from_json_value(v, false))
            .unwrap_or(false),
        effects: parse_object_effects(obj.get("effects")),
    }
}

fn parse_sound_object(obj: &Map<String, Value>) -> SoundObject {
    let sounds = obj
        .get("sound")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    SoundObject {
        sounds,
        playback_mode: obj
            .get("playbackmode")
            .and_then(|v| v.as_str())
            .unwrap_or("loop")
            .to_string(),
        volume: DynamicVal::parse_json(obj.get("volume"), 1.0),
        min_time: obj
            .get("mintime")
            .map(|v| f32::from_json_value(v, 0.0))
            .unwrap_or(0.0),
        max_time: obj
            .get("maxtime")
            .map(|v| f32::from_json_value(v, 0.0))
            .unwrap_or(0.0),
        start_silent: obj
            .get("startsilent")
            .map(|v| bool::from_json_value(v, false))
            .unwrap_or(false),
    }
}

fn parse_object_effects(v: Option<&Value>) -> Vec<ObjectEffect> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let file = obj
            .get("file")
            .and_then(|f| f.as_str())
            .unwrap_or("")
            .to_string();
        let name = obj
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("")
            .to_string();
        let id = obj
            .get("id")
            .map(|x| i32::from_json_value(x, 0))
            .unwrap_or(0);
        let visible = DynamicVal::parse_json(obj.get("visible"), true);

        let mut passes = Vec::new();
        if let Some(parr) = obj.get("passes").and_then(|p| p.as_array()) {
            for pitem in parr {
                let Some(pobj) = pitem.as_object() else {
                    continue;
                };
                passes.push(ObjectEffectPassOverride {
                    id: pobj
                        .get("id")
                        .map(|x| i32::from_json_value(x, 0))
                        .unwrap_or(0),
                    combos: parse_combos(pobj.get("combos")),
                    constant_shader_values: parse_shader_constants(
                        pobj.get("constantshadervalues"),
                    ),
                    textures: pobj
                        .get("textures")
                        .and_then(|t| t.as_array())
                        .map(|a| parse_texture_slots(a))
                        .unwrap_or_default(),
                    user_textures: pobj
                        .get("usertextures")
                        .and_then(|t| t.as_array())
                        .map(|a| {
                            a.iter()
                                .map(|x| if x.is_null() { None } else { Some(x.clone()) })
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            }
        }

        out.push(ObjectEffect {
            id,
            name,
            file,
            visible,
            passes,
        });
    }
    out
}

fn parse_animation_layers(v: Option<&Value>) -> Vec<AnimationLayer> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        out.push(AnimationLayer {
            id: obj
                .get("id")
                .map(|x| i32::from_json_value(x, 0))
                .unwrap_or(0),
            animation: obj
                .get("animation")
                .map(|x| i32::from_json_value(x, -1))
                .unwrap_or(-1),
            name: obj
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .to_string(),
            rate: DynamicVal::parse_json(obj.get("rate"), 1.0),
            blend: DynamicVal::parse_json(obj.get("blend"), 1.0),
            additive: obj
                .get("additive")
                .map(|x| bool::from_json_value(x, false))
                .unwrap_or(false),
            visible: DynamicVal::parse_json(obj.get("visible"), true),
        });
    }
    out
}
