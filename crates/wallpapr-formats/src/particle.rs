// Ported from kabe crates/wpe-formats/src/particle.rs at d78c5a2, with defaults from anima src/render/we_particle.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Particle system files. Where kabe's default for a missing field differs
//! from the one anima's `src/render/we_particle.rs` uses, anima's is taken,
//! so Wallpapr's particles match anima's reference renders.

use glam::{Vec2, Vec3};
use serde_json::{Map, Value};

use crate::error::FormatError;
use crate::util::strip_bom;
use crate::value::FromWeValue;

/// Box-shaped random particle emitter (`boxrandom`).
#[derive(Debug, Clone)]
pub struct BoxRandomEmitter {
    pub id: i32,
    pub rate: f32,
    pub instantaneous: u32,
    pub origin: Vec3,
    pub directions: Vec3,
    pub distancemin: Vec3,
    pub distancemax: Vec3,
    pub speedmin: f32,
    pub speedmax: f32,
    pub duration: f32,
    pub controlpoint: i32,
    pub audio_mode: u32,
    pub audio_bounds: Vec2,
}

impl Default for BoxRandomEmitter {
    fn default() -> Self {
        Self {
            id: 0,
            rate: 5.0, // kabe's default; Wallpaper Engine's own files do not settle it
            instantaneous: 0,
            origin: Vec3::ZERO,
            directions: Vec3::ONE,
            distancemin: Vec3::ZERO,
            distancemax: Vec3::splat(256.0),
            speedmin: 0.0,
            speedmax: 0.0,
            duration: 0.0,
            controlpoint: 0,
            audio_mode: 0,
            audio_bounds: Vec2::new(0.0, 1.0),
        }
    }
}

/// Sphere-shaped random particle emitter (`sphererandom`).
#[derive(Debug, Clone)]
pub struct SphereRandomEmitter {
    pub id: i32,
    pub rate: f32,
    pub instantaneous: u32,
    pub origin: Vec3,
    pub directions: Vec3,
    pub distancemin: Vec3,
    pub distancemax: Vec3,
    pub speedmin: f32,
    pub speedmax: f32,
    pub duration: f32,
    pub controlpoint: i32,
    pub sign: Vec3,
    pub flags: u32,
    pub audio_mode: u32,
    pub audio_bounds: Vec2,
}

impl Default for SphereRandomEmitter {
    fn default() -> Self {
        Self {
            id: 0,
            rate: 5.0, // kabe's default; Wallpaper Engine's own files do not settle it
            instantaneous: 0,
            origin: Vec3::ZERO,
            directions: Vec3::ONE,
            distancemin: Vec3::ZERO,
            distancemax: Vec3::splat(256.0),
            speedmin: 0.0,
            speedmax: 0.0,
            duration: 0.0,
            controlpoint: 0,
            sign: Vec3::ZERO,
            flags: 0,
            audio_mode: 0,
            audio_bounds: Vec2::new(0.0, 1.0),
        }
    }
}

/// Particle emitter specification.
#[derive(Debug, Clone)]
pub enum ParticleEmitter {
    BoxRandom(BoxRandomEmitter),
    SphereRandom(SphereRandomEmitter),
    Unknown { name: String, raw: Value },
}

/// Particle initializer specification.
#[derive(Debug, Clone)]
pub enum ParticleInitializer {
    LifetimeRandom {
        min: f32,
        max: f32,
        exponent: f32,
    },
    SizeRandom {
        min: f32,
        max: f32,
        exponent: f32,
    },
    AlphaRandom {
        min: f32,
        max: f32,
        exponent: f32,
    },
    /// Normalized `0.0..=1.0` RGB min/max bounds (auto-scaled from WE's `0..255` representation).
    ColorRandom {
        min: Vec3,
        max: Vec3,
        exponent: f32,
    },
    VelocityRandom {
        min: Vec3,
        max: Vec3,
    },
    RotationRandom {
        min: Vec3,
        max: Vec3,
    },
    AngularVelocityRandom {
        min: Vec3,
        max: Vec3,
    },
    TurbulentVelocityRandom {
        speedmin: f32,
        speedmax: f32,
        scale: f32,
        timescale: f32,
        offset: f32,
        phasemax: f32,
        forward: Vec3,
        up: Vec3,
    },
    MapSequenceAroundControlPoint {
        count: u32,
        controlpoint: i32,
        speedmin: Vec3,
        speedmax: Vec3,
    },
    MapSequenceBetweenControlPoints {
        count: u32,
        start_cp: i32,
        end_cp: i32,
    },
    Unknown {
        name: String,
        raw: Value,
    },
}

/// Particle per-frame simulation operator.
#[derive(Debug, Clone)]
pub enum ParticleOperator {
    Movement {
        drag: f32,
        gravity: Vec3,
    },
    AngularMovement {
        drag: f32,
        force: Vec3,
    },
    AlphaFade {
        fadeintime: f32,
        fadeouttime: f32,
    },
    AlphaChange {
        starttime: f32,
        endtime: f32,
        startvalue: f32,
        endvalue: f32,
    },
    SizeChange {
        starttime: f32,
        endtime: f32,
        startvalue: f32,
        endvalue: f32,
    },
    ColorChange {
        starttime: f32,
        endtime: f32,
        startvalue: Vec3,
        endvalue: Vec3,
    },
    OscillateAlpha {
        frequencymin: f32,
        frequencymax: f32,
        scalemin: f32,
        scalemax: f32,
        phasemin: f32,
        phasemax: f32,
    },
    OscillateSize {
        frequencymin: f32,
        frequencymax: f32,
        scalemin: f32,
        scalemax: f32,
        phasemin: f32,
        phasemax: f32,
    },
    OscillatePosition {
        frequencymin: f32,
        frequencymax: f32,
        scalemin: f32,
        scalemax: f32,
        phasemin: f32,
        phasemax: f32,
        mask: Vec3,
    },
    Turbulence {
        scale: f32,
        timescale: f32,
        speedmin: f32,
        speedmax: f32,
        phasemin: f32,
        phasemax: f32,
        mask: Vec3,
    },
    Vortex {
        axis: Vec3,
        offset: Vec3,
        controlpoint: i32,
        distancemin: f32,
        distancemax: f32,
        speedmin: f32,
        speedmax: f32,
        ring_radius: f32,
        ring_width: f32,
        ring_pull_force: f32,
        flags: u32,
    },
    ControlPointAttract {
        controlpoint: i32,
        origin: Vec3,
        scale: f32,
        threshold: f32,
    },
    CollisionBounds {
        bounce: f32,
        behavior: String,
    },
    CollisionPlane {
        bounce: f32,
        distance: f32,
        plane: Vec3,
        behavior: String,
    },
    Unknown {
        name: String,
        raw: Value,
    },
}

/// Particle renderer specification.
#[derive(Debug, Clone)]
pub enum ParticleRenderer {
    Sprite {
        orientation: String,
        flags: u32,
    },
    SpriteTrail {
        length: f32,
        minlength: f32,
        maxlength: f32,
    },
    Rope {
        subdivision: u32,
    },
    RopeTrail {
        length: f32,
        subdivision: u32,
    },
    Unknown {
        name: String,
        raw: Value,
    },
}

/// Particle control point definition.
#[derive(Debug, Clone)]
pub struct ParticleControlPoint {
    pub id: i32,
    pub flags: u32,
    pub offset: Vec3,
    pub lock_offset: bool,
}

impl Default for ParticleControlPoint {
    fn default() -> Self {
        Self {
            id: 0,
            flags: 0,
            offset: Vec3::ZERO,
            lock_offset: false,
        }
    }
}

/// Child particle system reference.
#[derive(Debug, Clone)]
pub struct ParticleChild {
    pub name: String,
    pub kind: String,
    pub maxcount: u32,
    pub controlpoint_start_index: i32,
    pub probability: f32,
    pub origin: Vec3,
    pub scale: Vec3,
    pub angles: Vec3,
}

/// Fully parsed Wallpaper Engine particle system definition (`particles/*.json`).
#[derive(Debug, Clone)]
pub struct ParticleDef {
    pub material: String,
    pub animationmode: String,
    pub sequencemultiplier: f32,
    pub max_count: u32,
    pub starttime: f32,
    pub flags: u32,
    pub emitters: Vec<ParticleEmitter>,
    pub initializers: Vec<ParticleInitializer>,
    pub operators: Vec<ParticleOperator>,
    pub renderers: Vec<ParticleRenderer>,
    pub control_points: Vec<ParticleControlPoint>,
    pub children: Vec<ParticleChild>,
    /// The file's JSON as written.
    pub raw: Value,
}

impl Default for ParticleDef {
    fn default() -> Self {
        Self {
            material: String::new(),
            animationmode: "sequence".to_string(),
            sequencemultiplier: 1.0,
            max_count: 60, // default from anima we_particle.rs
            starttime: 0.0,
            flags: 0,
            emitters: Vec::new(),
            initializers: Vec::new(),
            operators: Vec::new(),
            renderers: Vec::new(),
            control_points: Vec::new(),
            children: Vec::new(),
            raw: Value::Null,
        }
    }
}

impl ParticleDef {
    /// Parses a particle file.
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        let text = String::from_utf8_lossy(bytes);
        let root: Value =
            serde_json::from_str(strip_bom(&text)).map_err(|e| FormatError::json("particle", e))?;
        Self::from_json(&root)
    }

    pub fn from_json(root: &Value) -> Result<Self, FormatError> {
        let obj = root
            .as_object()
            .ok_or_else(|| FormatError::corrupt("particle", "the top level is not an object"))?;

        let material = obj
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let animationmode = obj
            .get("animationmode")
            .and_then(|v| v.as_str())
            .unwrap_or("sequence")
            .to_string();
        let sequencemultiplier = get_f32(obj, "sequencemultiplier", 1.0);
        let max_count = get_i32(obj, "maxcount", 60).max(0) as u32; // default from anima we_particle.rs
        let starttime = get_f32(obj, "starttime", 0.0);
        let flags = get_u32(obj, "flags", 0);

        let emitters = obj
            .get("emitter")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(parse_emitter).collect())
            .unwrap_or_default();

        let initializers = obj
            .get("initializer")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(parse_initializer).collect())
            .unwrap_or_default();

        let operators = obj
            .get("operator")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(parse_operator).collect())
            .unwrap_or_default();

        let mut renderers: Vec<ParticleRenderer> = obj
            .get("renderer")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(parse_renderer).collect())
            .unwrap_or_default();
        if renderers.is_empty() {
            renderers.push(ParticleRenderer::Sprite {
                orientation: "screen".to_string(),
                flags: 0,
            });
        }

        let control_points = obj
            .get("controlpoint")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(parse_controlpoint).collect())
            .unwrap_or_default();

        let children = obj
            .get("children")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(parse_child).collect())
            .unwrap_or_default();

        Ok(Self {
            material,
            animationmode,
            sequencemultiplier,
            max_count,
            starttime,
            flags,
            emitters,
            initializers,
            operators,
            renderers,
            control_points,
            children,
            raw: root.clone(),
        })
    }
}

fn get_f32(obj: &Map<String, Value>, key: &str, default: f32) -> f32 {
    obj.get(key)
        .filter(|v| !v.is_null())
        .map(|v| f32::from_json_value(v, default))
        .unwrap_or(default)
}

fn get_i32(obj: &Map<String, Value>, key: &str, default: i32) -> i32 {
    obj.get(key)
        .filter(|v| !v.is_null())
        .map(|v| i32::from_json_value(v, default))
        .unwrap_or(default)
}

fn get_u32(obj: &Map<String, Value>, key: &str, default: u32) -> u32 {
    obj.get(key)
        .filter(|v| !v.is_null())
        .map(|v| i32::from_json_value(v, default as i32).max(0) as u32)
        .unwrap_or(default)
}

fn get_vec2(obj: &Map<String, Value>, key: &str, default: Vec2) -> Vec2 {
    obj.get(key)
        .filter(|v| !v.is_null())
        .map(|v| Vec2::from_json_value(v, default))
        .unwrap_or(default)
}

fn get_vec3(obj: &Map<String, Value>, key: &str, default: Vec3) -> Vec3 {
    obj.get(key)
        .filter(|v| !v.is_null())
        .map(|v| Vec3::from_json_value(v, default))
        .unwrap_or(default)
}

/// A vector field: `absent` when the key is missing, otherwise parsed with
/// `parts` filling missing components.
fn get_vec3_parts(obj: &Map<String, Value>, key: &str, absent: Vec3, parts: Vec3) -> Vec3 {
    obj.get(key)
        .filter(|v| !v.is_null())
        .map(|v| Vec3::from_json_value(v, parts))
        .unwrap_or(absent)
}

/// anima's color parsing: a `{"value": ..}` wrapper is unwrapped, and when
/// any part is above 1 every part is divided by 255 and clamped.
fn anima_color(v: &Value, default: Vec3) -> Vec3 {
    if let Some(inner) = v.as_object().and_then(|o| o.get("value")) {
        return anima_color(inner, default);
    }
    let c = Vec3::from_json_value(v, default);
    if c.max_element() > 1.0 {
        (c / 255.0).clamp(Vec3::ZERO, Vec3::ONE)
    } else {
        c
    }
}

fn get_str(obj: &Map<String, Value>, key: &str, default: &str) -> String {
    obj.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or(default)
        .to_string()
}

fn parse_emitter(v: &Value) -> Option<ParticleEmitter> {
    let obj = v.as_object()?;
    let name = get_str(obj, "name", "");
    match name.to_ascii_lowercase().as_str() {
        "boxrandom" => Some(ParticleEmitter::BoxRandom(BoxRandomEmitter {
            id: get_i32(obj, "id", 0),
            rate: get_f32(obj, "rate", 5.0), // kabe's default; Wallpaper Engine's own files do not settle it
            instantaneous: get_u32(obj, "instantaneous", 0),
            origin: get_vec3(obj, "origin", Vec3::ZERO),
            directions: get_vec3(obj, "directions", Vec3::ONE),
            distancemin: get_vec3(obj, "distancemin", Vec3::ZERO),
            distancemax: get_vec3(obj, "distancemax", Vec3::splat(256.0)),
            speedmin: get_f32(obj, "speedmin", 0.0),
            speedmax: get_f32(obj, "speedmax", get_f32(obj, "speedmin", 0.0)), // default from anima we_particle.rs
            duration: get_f32(obj, "duration", 0.0),
            controlpoint: get_i32(obj, "controlpoint", 0),
            audio_mode: get_u32(obj, "audioprocessingmode", 0),
            audio_bounds: get_vec2(obj, "audioprocessingbounds", Vec2::new(0.0, 1.0)),
        })),
        "sphererandom" => Some(ParticleEmitter::SphereRandom(SphereRandomEmitter {
            id: get_i32(obj, "id", 0),
            rate: get_f32(obj, "rate", 5.0), // kabe's default; Wallpaper Engine's own files do not settle it
            instantaneous: get_u32(obj, "instantaneous", 0),
            origin: get_vec3(obj, "origin", Vec3::ZERO),
            directions: get_vec3(obj, "directions", Vec3::ONE),
            distancemin: get_vec3(obj, "distancemin", Vec3::ZERO),
            distancemax: get_vec3(obj, "distancemax", Vec3::splat(256.0)),
            speedmin: get_f32(obj, "speedmin", 0.0),
            speedmax: get_f32(obj, "speedmax", get_f32(obj, "speedmin", 0.0)), // default from anima we_particle.rs
            duration: get_f32(obj, "duration", 0.0),
            controlpoint: get_i32(obj, "controlpoint", 0),
            sign: get_vec3(obj, "sign", Vec3::ZERO),
            flags: get_u32(obj, "flags", 0),
            audio_mode: get_u32(obj, "audioprocessingmode", 0),
            audio_bounds: get_vec2(obj, "audioprocessingbounds", Vec2::new(0.0, 1.0)),
        })),
        _ => Some(ParticleEmitter::Unknown {
            name,
            raw: v.clone(),
        }),
    }
}

fn parse_initializer(v: &Value) -> Option<ParticleInitializer> {
    let obj = v.as_object()?;
    let name = get_str(obj, "name", "");
    match name.to_ascii_lowercase().as_str() {
        // defaults from anima we_particle.rs
        "lifetimerandom" => Some(ParticleInitializer::LifetimeRandom {
            min: get_f32(obj, "min", 4.0),
            max: get_f32(obj, "max", 6.0),
            exponent: get_f32(obj, "exponent", 1.0),
        }),
        "sizerandom" => Some(ParticleInitializer::SizeRandom {
            min: get_f32(obj, "min", 24.0), // default from anima we_particle.rs
            max: get_f32(obj, "max", 36.0),
            exponent: get_f32(obj, "exponent", 1.0),
        }),
        "alpharandom" => Some(ParticleInitializer::AlphaRandom {
            min: get_f32(obj, "min", 0.6), // default from anima we_particle.rs
            max: get_f32(obj, "max", 1.0),
            exponent: get_f32(obj, "exponent", 1.0),
        }),
        "colorrandom" => {
            // Color rules from anima: each bound is scaled from 0..255 on its own,
            // and a missing max copies min.
            let min = obj
                .get("min")
                .map(|v| anima_color(v, Vec3::ONE))
                .unwrap_or(Vec3::ONE);
            let max = obj.get("max").map(|v| anima_color(v, min)).unwrap_or(min);
            Some(ParticleInitializer::ColorRandom {
                min,
                max,
                exponent: get_f32(obj, "exponent", 1.0),
            })
        }
        "velocityrandom" => Some(ParticleInitializer::VelocityRandom {
            min: get_vec3(obj, "min", Vec3::ZERO),
            max: get_vec3(obj, "max", Vec3::ZERO),
        }),
        "rotationrandom" => {
            // Rules from anima: no bounds spins freely around z; a min alone fixes
            // the rotation; a max alone starts from zero.
            let min = get_vec3(obj, "min", Vec3::ZERO);
            let max = match (obj.contains_key("min"), obj.contains_key("max")) {
                (_, true) => get_vec3(obj, "max", Vec3::new(0.0, 0.0, std::f32::consts::TAU)),
                (true, false) => min,
                (false, false) => Vec3::new(0.0, 0.0, std::f32::consts::TAU),
            };
            Some(ParticleInitializer::RotationRandom { min, max })
        }
        "angularvelocityrandom" => Some(ParticleInitializer::AngularVelocityRandom {
            // A missing bound is zero; missing parts of a given bound default as in anima.
            min: get_vec3_parts(obj, "min", Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0)),
            max: get_vec3_parts(obj, "max", Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0)),
        }),
        "turbulentvelocityrandom" => Some(ParticleInitializer::TurbulentVelocityRandom {
            speedmin: get_f32(obj, "speedmin", 100.0),
            speedmax: get_f32(obj, "speedmax", 250.0),
            scale: get_f32(obj, "scale", 1.0),
            timescale: get_f32(obj, "timescale", 1.0),
            offset: get_f32(obj, "offset", 0.0),
            phasemax: get_f32(obj, "phasemax", 0.0),
            forward: get_vec3(obj, "forward", Vec3::new(0.0, -1.0, 0.0)), // default from anima we_particle.rs
            up: get_vec3(obj, "up", Vec3::new(0.0, 0.0, 1.0)),
        }),
        "mapsequencearoundcontrolpoint" => {
            Some(ParticleInitializer::MapSequenceAroundControlPoint {
                count: get_u32(obj, "count", 10),
                controlpoint: get_i32(obj, "controlpoint", 0),
                speedmin: get_vec3(obj, "speedmin", Vec3::ZERO),
                speedmax: get_vec3(obj, "speedmax", Vec3::ZERO),
            })
        }
        "mapsequencebetweencontrolpoints" => {
            Some(ParticleInitializer::MapSequenceBetweenControlPoints {
                count: get_u32(obj, "count", 10),
                start_cp: get_i32(obj, "controlpointstartindex", 0),
                end_cp: get_i32(obj, "controlpointendindex", 1),
            })
        }
        _ => Some(ParticleInitializer::Unknown {
            name,
            raw: v.clone(),
        }),
    }
}

fn parse_operator(v: &Value) -> Option<ParticleOperator> {
    let obj = v.as_object()?;
    let name = get_str(obj, "name", "");
    match name.to_ascii_lowercase().as_str() {
        "movement" => Some(ParticleOperator::Movement {
            drag: get_f32(obj, "drag", 0.0),
            gravity: get_vec3(obj, "gravity", Vec3::ZERO),
        }),
        "angularmovement" => Some(ParticleOperator::AngularMovement {
            drag: get_f32(obj, "drag", 0.0),
            force: get_vec3(obj, "force", Vec3::ZERO),
        }),
        "alphafade" => Some(ParticleOperator::AlphaFade {
            fadeintime: get_f32(obj, "fadeintime", 0.5),
            fadeouttime: get_f32(obj, "fadeouttime", 0.5),
        }),
        "alphachange" => Some(ParticleOperator::AlphaChange {
            starttime: get_f32(obj, "starttime", 0.0),
            endtime: get_f32(obj, "endtime", 1.0),
            startvalue: get_f32(obj, "startvalue", 1.0),
            endvalue: get_f32(obj, "endvalue", 0.0),
        }),
        "sizechange" => Some(ParticleOperator::SizeChange {
            starttime: get_f32(obj, "starttime", 0.0),
            endtime: get_f32(obj, "endtime", 1.0),
            startvalue: get_f32(obj, "startvalue", 1.0),
            endvalue: get_f32(obj, "endvalue", 1.0), // default from anima we_particle.rs
        }),
        "colorchange" => {
            // Color rules from anima: 0..255 values are scaled, a missing end copies the start.
            let start = obj
                .get("startvalue")
                .map(|v| anima_color(v, Vec3::ONE))
                .unwrap_or(Vec3::ONE);
            Some(ParticleOperator::ColorChange {
                starttime: get_f32(obj, "starttime", 0.0),
                endtime: get_f32(obj, "endtime", 1.0),
                startvalue: start,
                endvalue: obj
                    .get("endvalue")
                    .map(|v| anima_color(v, start))
                    .unwrap_or(start),
            })
        }
        "oscillatealpha" => Some(ParticleOperator::OscillateAlpha {
            // defaults from anima we_particle.rs parse_osc
            frequencymin: get_f32(obj, "frequencymin", 1.0),
            frequencymax: get_f32(
                obj,
                "frequencymax",
                get_f32(obj, "frequencymin", 1.0).max(2.0),
            )
            .max(get_f32(obj, "frequencymin", 1.0)),
            scalemin: get_f32(obj, "scalemin", 0.5),
            scalemax: get_f32(obj, "scalemax", 1.0),
            phasemin: get_f32(obj, "phasemin", 0.0),
            phasemax: get_f32(obj, "phasemax", std::f32::consts::TAU)
                .max(get_f32(obj, "phasemin", 0.0)),
        }),
        "oscillatesize" => Some(ParticleOperator::OscillateSize {
            // defaults from anima we_particle.rs parse_osc
            frequencymin: get_f32(obj, "frequencymin", 1.0),
            frequencymax: get_f32(
                obj,
                "frequencymax",
                get_f32(obj, "frequencymin", 1.0).max(2.0),
            )
            .max(get_f32(obj, "frequencymin", 1.0)),
            scalemin: get_f32(obj, "scalemin", 0.8),
            scalemax: get_f32(obj, "scalemax", 1.2),
            phasemin: get_f32(obj, "phasemin", 0.0),
            phasemax: get_f32(obj, "phasemax", std::f32::consts::TAU)
                .max(get_f32(obj, "phasemin", 0.0)),
        }),
        "oscillateposition" => Some(ParticleOperator::OscillatePosition {
            // defaults from anima we_particle.rs parse_osc
            frequencymin: get_f32(obj, "frequencymin", 1.0),
            frequencymax: get_f32(
                obj,
                "frequencymax",
                get_f32(obj, "frequencymin", 1.0).max(1.5),
            )
            .max(get_f32(obj, "frequencymin", 1.0)),
            scalemin: get_f32(obj, "scalemin", 5.0),
            scalemax: get_f32(obj, "scalemax", 8.0),
            phasemin: get_f32(obj, "phasemin", 0.0),
            phasemax: get_f32(obj, "phasemax", std::f32::consts::TAU)
                .max(get_f32(obj, "phasemin", 0.0)),
            mask: get_vec3(obj, "mask", Vec3::ONE),
        }),
        "turbulence" => Some(ParticleOperator::Turbulence {
            scale: get_f32(obj, "scale", 0.01),
            timescale: get_f32(obj, "timescale", 1.0),
            // defaults from anima we_particle.rs
            speedmin: get_f32(obj, "speedmin", 20.0),
            speedmax: get_f32(obj, "speedmax", 50.0),
            phasemin: get_f32(obj, "phasemin", 0.0),
            phasemax: get_f32(obj, "phasemax", std::f32::consts::TAU),
            mask: get_vec3(obj, "mask", Vec3::ONE),
        }),
        "vortex" => Some(ParticleOperator::Vortex {
            axis: get_vec3(obj, "axis", Vec3::Z),
            offset: get_vec3(obj, "offset", Vec3::ZERO),
            controlpoint: get_i32(obj, "controlpoint", 0),
            distancemin: get_f32(obj, "distanceinner", get_f32(obj, "distancemin", 0.0)),
            distancemax: get_f32(obj, "distanceouter", get_f32(obj, "distancemax", 500.0)),
            speedmin: get_f32(obj, "speedinner", get_f32(obj, "speedmin", 100.0)),
            speedmax: get_f32(obj, "speedouter", get_f32(obj, "speedmax", 100.0)),
            ring_radius: get_f32(obj, "ringradius", 0.0),
            ring_width: get_f32(obj, "ringwidth", 0.0),
            ring_pull_force: get_f32(obj, "ringpullforce", 0.0),
            flags: get_u32(obj, "flags", 0),
        }),
        "controlpointattract" => Some(ParticleOperator::ControlPointAttract {
            controlpoint: get_i32(obj, "controlpoint", 0),
            origin: get_vec3(obj, "origin", Vec3::ZERO),
            scale: get_f32(obj, "scale", 512.0), // default from anima we_particle.rs
            threshold: get_f32(obj, "threshold", 256.0),
        }),
        "collisionbounds" => Some(ParticleOperator::CollisionBounds {
            bounce: get_f32(obj, "bouncefactor", 1.0),
            behavior: get_str(obj, "behavior", "bounce"),
        }),
        "collisionplane" => Some(ParticleOperator::CollisionPlane {
            bounce: get_f32(obj, "bouncefactor", 1.0),
            distance: get_f32(obj, "distance", 0.0),
            plane: get_vec3(obj, "plane", Vec3::Y),
            behavior: get_str(obj, "behavior", "bounce"),
        }),
        _ => Some(ParticleOperator::Unknown {
            name,
            raw: v.clone(),
        }),
    }
}

fn parse_renderer(v: &Value) -> Option<ParticleRenderer> {
    let obj = v.as_object()?;
    let name = get_str(obj, "name", "sprite");
    match name.to_ascii_lowercase().as_str() {
        "sprite" => Some(ParticleRenderer::Sprite {
            orientation: get_str(obj, "orientation", "screen"),
            flags: get_u32(obj, "flags", 0),
        }),
        "spritetrail" => Some(ParticleRenderer::SpriteTrail {
            length: get_f32(obj, "length", 0.05),
            minlength: get_f32(obj, "minlength", 0.0),
            maxlength: get_f32(obj, "maxlength", 100.0), // default from anima we_particle.rs
        }),
        "rope" => Some(ParticleRenderer::Rope {
            subdivision: get_u32(obj, "subdivision", 4),
        }),
        "ropetrail" => Some(ParticleRenderer::RopeTrail {
            length: get_f32(obj, "length", 0.2).max(0.02), // default from anima we_particle.rs
            subdivision: get_u32(obj, "subdivision", 4),
        }),
        _ => Some(ParticleRenderer::Unknown {
            name,
            raw: v.clone(),
        }),
    }
}

fn parse_controlpoint(v: &Value) -> Option<ParticleControlPoint> {
    let obj = v.as_object()?;
    Some(ParticleControlPoint {
        id: get_i32(obj, "id", 0),
        flags: get_u32(obj, "flags", 0),
        offset: get_vec3(obj, "offset", Vec3::ZERO),
        lock_offset: obj
            .get("lockoffset")
            .map(|x| bool::from_json_value(x, false))
            .unwrap_or(false),
    })
}

fn parse_child(v: &Value) -> Option<ParticleChild> {
    let obj = v.as_object()?;
    Some(ParticleChild {
        name: get_str(obj, "name", ""),
        kind: get_str(obj, "type", "static"),
        maxcount: get_u32(obj, "maxcount", 20),
        controlpoint_start_index: get_i32(obj, "controlpointstartindex", 0),
        probability: get_f32(obj, "probability", 1.0),
        origin: get_vec3(obj, "origin", Vec3::ZERO),
        scale: get_vec3(obj, "scale", Vec3::ONE),
        angles: get_vec3(obj, "angles", Vec3::ZERO),
    })
}

impl ParticleEmitter {
    /// The name as written in particle files.
    pub fn name(&self) -> &str {
        match self {
            Self::BoxRandom(_) => "boxrandom",
            Self::SphereRandom(_) => "sphererandom",
            Self::Unknown { name, .. } => name,
        }
    }
}

impl ParticleInitializer {
    /// The name as written in particle files.
    pub fn name(&self) -> &str {
        match self {
            Self::LifetimeRandom { .. } => "lifetimerandom",
            Self::SizeRandom { .. } => "sizerandom",
            Self::AlphaRandom { .. } => "alpharandom",
            Self::ColorRandom { .. } => "colorrandom",
            Self::VelocityRandom { .. } => "velocityrandom",
            Self::RotationRandom { .. } => "rotationrandom",
            Self::AngularVelocityRandom { .. } => "angularvelocityrandom",
            Self::TurbulentVelocityRandom { .. } => "turbulentvelocityrandom",
            Self::MapSequenceAroundControlPoint { .. } => "mapsequencearoundcontrolpoint",
            Self::MapSequenceBetweenControlPoints { .. } => "mapsequencebetweencontrolpoints",
            Self::Unknown { name, .. } => name,
        }
    }
}

impl ParticleOperator {
    /// The name as written in particle files.
    pub fn name(&self) -> &str {
        match self {
            Self::Movement { .. } => "movement",
            Self::AngularMovement { .. } => "angularmovement",
            Self::AlphaFade { .. } => "alphafade",
            Self::AlphaChange { .. } => "alphachange",
            Self::SizeChange { .. } => "sizechange",
            Self::ColorChange { .. } => "colorchange",
            Self::OscillateAlpha { .. } => "oscillatealpha",
            Self::OscillateSize { .. } => "oscillatesize",
            Self::OscillatePosition { .. } => "oscillateposition",
            Self::Turbulence { .. } => "turbulence",
            Self::Vortex { .. } => "vortex",
            Self::ControlPointAttract { .. } => "controlpointattract",
            Self::CollisionBounds { .. } => "collisionbounds",
            Self::CollisionPlane { .. } => "collisionplane",
            Self::Unknown { name, .. } => name,
        }
    }
}

impl ParticleRenderer {
    /// The name as written in particle files.
    pub fn name(&self) -> &str {
        match self {
            Self::Sprite { .. } => "sprite",
            Self::SpriteTrail { .. } => "spritetrail",
            Self::Rope { .. } => "rope",
            Self::RopeTrail { .. } => "ropetrail",
            Self::Unknown { name, .. } => name,
        }
    }
}

impl ParticleDef {
    /// Every emitter, initializer, operator and renderer this reader did not
    /// recognize, as `"<kind> <name>"`.
    pub fn unknown_pieces(&self) -> impl Iterator<Item = String> + '_ {
        let e = self
            .emitters
            .iter()
            .filter(|x| matches!(x, ParticleEmitter::Unknown { .. }))
            .map(|x| format!("emitter {}", x.name()));
        let i = self
            .initializers
            .iter()
            .filter(|x| matches!(x, ParticleInitializer::Unknown { .. }))
            .map(|x| format!("initializer {}", x.name()));
        let o = self
            .operators
            .iter()
            .filter(|x| matches!(x, ParticleOperator::Unknown { .. }))
            .map(|x| format!("operator {}", x.name()));
        let r = self
            .renderers
            .iter()
            .filter(|x| matches!(x, ParticleRenderer::Unknown { .. }))
            .map(|x| format!("renderer {}", x.name()));
        e.chain(i).chain(o).chain(r)
    }
}
