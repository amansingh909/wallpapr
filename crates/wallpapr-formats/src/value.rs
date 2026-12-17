// Ported from kabe crates/wpe-formats/src/scene.rs at d78c5a2 (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Values in scene, material and effect files that can be constants, bound
//! to a user property, driven by a script or animated on a timeline.

use std::collections::HashMap;

use glam::{Vec2, Vec3, Vec4};
use serde_json::{Map, Value};

use crate::props::{UserPropValue, UserProperties};
use crate::util::{parse_vec2, parse_vec3, parse_vec4};

/// User-property binding on a dynamic Wallpaper Engine scene/material value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserBinding {
    pub name: String,
    pub condition: Option<String>,
}

/// SceneScript binding on a dynamic Wallpaper Engine value.
#[derive(Debug, Clone)]
pub struct ScriptBinding {
    pub source: String,
    pub properties: Map<String, Value>,
}

/// Typed shader uniform constant value (float, vec2, vec3, vec4, or int).
#[derive(Debug, Clone, PartialEq)]
pub enum ShaderValue {
    Float(f32),
    Vec2(Vec2),
    Vec3(Vec3),
    Vec4(Vec4),
    Int(i32),
}

impl ShaderValue {
    pub fn as_f32(&self) -> f32 {
        match *self {
            Self::Float(v) => v,
            Self::Int(v) => v as f32,
            Self::Vec2(v) => v.x,
            Self::Vec3(v) => v.x,
            Self::Vec4(v) => v.x,
        }
    }

    pub fn as_vec2(&self) -> Vec2 {
        match *self {
            Self::Vec2(v) => v,
            Self::Vec3(v) => v.truncate(),
            Self::Vec4(v) => Vec2::new(v.x, v.y),
            Self::Float(v) => Vec2::splat(v),
            Self::Int(v) => Vec2::splat(v as f32),
        }
    }

    pub fn as_vec3(&self) -> Vec3 {
        match *self {
            Self::Vec3(v) => v,
            Self::Vec4(v) => v.truncate(),
            Self::Vec2(v) => v.extend(0.0),
            Self::Float(v) => Vec3::splat(v),
            Self::Int(v) => Vec3::splat(v as f32),
        }
    }

    pub fn as_vec4(&self) -> Vec4 {
        match *self {
            Self::Vec4(v) => v,
            Self::Vec3(v) => v.extend(1.0),
            Self::Vec2(v) => Vec4::new(v.x, v.y, 0.0, 1.0),
            Self::Float(v) => Vec4::splat(v),
            Self::Int(v) => Vec4::splat(v as f32),
        }
    }
}

/// Trait for parsing Wallpaper Engine JSON values and `UserPropValue` into strongly-typed Rust values.
pub trait FromWeValue: Sized + Clone {
    fn from_json_value(v: &Value, fallback: Self) -> Self;
    fn from_user_prop(v: &UserPropValue, fallback: Self) -> Self;

    /// Optional override for resolving a `UserBinding` (used by `bool` for condition matching).
    fn resolve_user_binding(binding: &UserBinding, props: &UserProperties, default: &Self) -> Self {
        if let Some(cond) = binding.condition.as_deref()
            && !cond.is_empty()
            && !props.matches_condition(&binding.name, Some(cond))
        {
            return default.clone();
        }
        match props.get(&binding.name) {
            Some(pv) => Self::from_user_prop(pv, default.clone()),
            None => default.clone(),
        }
    }
}

impl FromWeValue for bool {
    fn from_json_value(v: &Value, fallback: Self) -> Self {
        if let Some(b) = v.as_bool() {
            b
        } else if let Some(n) = v.as_i64() {
            n != 0
        } else if let Some(f) = v.as_f64() {
            f != 0.0
        } else if let Some(s) = v.as_str() {
            match s.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" => true,
                "0" | "false" | "no" => false,
                _ => fallback,
            }
        } else {
            fallback
        }
    }

    fn from_user_prop(v: &UserPropValue, _fallback: Self) -> Self {
        v.as_bool()
    }

    fn resolve_user_binding(binding: &UserBinding, props: &UserProperties, default: &Self) -> Self {
        if let Some(cond) = binding.condition.as_deref()
            && !cond.is_empty()
        {
            return props.matches_condition(&binding.name, Some(cond));
        }
        match props.get(&binding.name) {
            Some(pv) => pv.as_bool(),
            None => *default,
        }
    }
}

impl FromWeValue for f32 {
    fn from_json_value(v: &Value, fallback: Self) -> Self {
        if let Some(f) = v.as_f64() {
            f as f32
        } else if let Some(i) = v.as_i64() {
            i as f32
        } else if let Some(b) = v.as_bool() {
            if b { 1.0 } else { 0.0 }
        } else if let Some(s) = v.as_str() {
            s.trim().parse::<f32>().unwrap_or(fallback)
        } else {
            fallback
        }
    }

    fn from_user_prop(v: &UserPropValue, _fallback: Self) -> Self {
        v.as_f32()
    }
}

impl FromWeValue for i32 {
    fn from_json_value(v: &Value, fallback: Self) -> Self {
        if let Some(i) = v.as_i64() {
            i as i32
        } else if let Some(f) = v.as_f64() {
            f as i32
        } else if let Some(b) = v.as_bool() {
            if b { 1 } else { 0 }
        } else if let Some(s) = v.as_str() {
            s.trim().parse::<i32>().unwrap_or_else(|_| {
                s.trim()
                    .parse::<f32>()
                    .map(|f| f as i32)
                    .unwrap_or(fallback)
            })
        } else {
            fallback
        }
    }

    fn from_user_prop(v: &UserPropValue, _fallback: Self) -> Self {
        v.as_i32()
    }
}

impl FromWeValue for Vec2 {
    fn from_json_value(v: &Value, fallback: Self) -> Self {
        if let Some(s) = v.as_str() {
            parse_vec2(s, fallback)
        } else if let Some(f) = v.as_f64() {
            Vec2::splat(f as f32)
        } else if let Some(arr) = v.as_array() {
            let x = arr
                .first()
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(fallback.x);
            let y = arr
                .get(1)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(fallback.y);
            Vec2::new(x, y)
        } else {
            fallback
        }
    }

    fn from_user_prop(v: &UserPropValue, _fallback: Self) -> Self {
        v.as_vec2()
    }
}

impl FromWeValue for Vec3 {
    fn from_json_value(v: &Value, fallback: Self) -> Self {
        if let Some(s) = v.as_str() {
            parse_vec3(s, fallback)
        } else if let Some(f) = v.as_f64() {
            Vec3::splat(f as f32)
        } else if let Some(arr) = v.as_array() {
            let x = arr
                .first()
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(fallback.x);
            let y = arr
                .get(1)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(fallback.y);
            let z = arr
                .get(2)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(fallback.z);
            Vec3::new(x, y, z)
        } else {
            fallback
        }
    }

    fn from_user_prop(v: &UserPropValue, _fallback: Self) -> Self {
        v.as_vec3()
    }
}

impl FromWeValue for Vec4 {
    fn from_json_value(v: &Value, fallback: Self) -> Self {
        if let Some(s) = v.as_str() {
            parse_vec4(s, fallback)
        } else if let Some(f) = v.as_f64() {
            Vec4::splat(f as f32)
        } else if let Some(arr) = v.as_array() {
            let x = arr
                .first()
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(fallback.x);
            let y = arr
                .get(1)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(fallback.y);
            let z = arr
                .get(2)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(fallback.z);
            let w = arr
                .get(3)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(fallback.w);
            Vec4::new(x, y, z, w)
        } else {
            fallback
        }
    }

    fn from_user_prop(v: &UserPropValue, _fallback: Self) -> Self {
        match v {
            UserPropValue::String(s) => parse_vec4(s, Vec4::ONE),
            UserPropValue::Color(c) => c.extend(1.0),
            UserPropValue::Float(f) => Vec4::splat(*f),
            UserPropValue::Int(i) => Vec4::splat(*i as f32),
            UserPropValue::Bool(b) => Vec4::splat(if *b { 1.0 } else { 0.0 }),
        }
    }
}

impl FromWeValue for String {
    fn from_json_value(v: &Value, fallback: Self) -> Self {
        if let Some(s) = v.as_str() {
            s.to_string()
        } else if let Some(b) = v.as_bool() {
            if b { "true".into() } else { "false".into() }
        } else if let Some(i) = v.as_i64() {
            i.to_string()
        } else if let Some(f) = v.as_f64() {
            f.to_string()
        } else {
            fallback
        }
    }

    fn from_user_prop(v: &UserPropValue, _fallback: Self) -> Self {
        v.as_string()
    }
}

impl FromWeValue for ShaderValue {
    fn from_json_value(v: &Value, fallback: Self) -> Self {
        if let Some(f) = v.as_f64() {
            return Self::Float(f as f32);
        }
        if let Some(b) = v.as_bool() {
            return Self::Float(if b { 1.0 } else { 0.0 });
        }
        if let Some(s) = v.as_str() {
            let parts: Vec<f32> = s
                .split(|c: char| c.is_ascii_whitespace() || c == ',')
                .filter(|p| !p.is_empty())
                .filter_map(|p| p.parse::<f32>().ok())
                .collect();
            return match parts.len() {
                1 => Self::Float(parts[0]),
                2 => Self::Vec2(Vec2::new(parts[0], parts[1])),
                3 => Self::Vec3(Vec3::new(parts[0], parts[1], parts[2])),
                4.. => Self::Vec4(Vec4::new(parts[0], parts[1], parts[2], parts[3])),
                _ => fallback,
            };
        }
        if let Some(arr) = v.as_array() {
            let parts: Vec<f32> = arr
                .iter()
                .filter_map(|x| x.as_f64().map(|f| f as f32))
                .collect();
            return match parts.len() {
                1 => Self::Float(parts[0]),
                2 => Self::Vec2(Vec2::new(parts[0], parts[1])),
                3 => Self::Vec3(Vec3::new(parts[0], parts[1], parts[2])),
                4.. => Self::Vec4(Vec4::new(parts[0], parts[1], parts[2], parts[3])),
                _ => fallback,
            };
        }
        fallback
    }

    fn from_user_prop(v: &UserPropValue, fallback: Self) -> Self {
        match v {
            UserPropValue::Float(f) => Self::Float(*f),
            UserPropValue::Int(i) => Self::Int(*i as i32),
            UserPropValue::Bool(b) => Self::Float(if *b { 1.0 } else { 0.0 }),
            UserPropValue::Color(c) => Self::Vec3(*c),
            UserPropValue::String(s) => Self::from_json_value(&Value::String(s.clone()), fallback),
        }
    }
}

/// A single keyframe on a Wallpaper Engine property timeline animation channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineKeyframe {
    pub frame: f32,
    pub value: f32,
}

/// Property timeline keyframe animation (`"animation": { "c0": [...], "options": { "fps", "length", "mode" } }`).
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineAnim {
    pub fps: f32,
    pub length: f32,
    pub mode: String,
    pub relative: bool,
    pub channels: Vec<Vec<TimelineKeyframe>>,
}

impl TimelineAnim {
    /// Sample animation channel `ch` (`0 = c0`, `1 = c1`, `2 = c2`, `3 = c3`) at `time_sec`.
    /// Supports `"loop"`, `"mirror"`, and `"single"` (clamped at `length`) wrapping modes
    /// with smooth/linear interpolation between sorted keyframes.
    pub fn sample_channel(&self, ch: usize, time_sec: f32) -> Option<f32> {
        let kfs = self.channels.get(ch)?;
        if kfs.is_empty() {
            return None;
        }
        if kfs.len() == 1 {
            return Some(kfs[0].value);
        }

        let fps = if self.fps.is_finite() && self.fps > 0.0 {
            self.fps
        } else {
            30.0
        };
        let last_kf_frame = kfs.last().map(|k| k.frame).unwrap_or(0.0);
        let length = if self.length.is_finite() && self.length > 0.0 {
            self.length
        } else {
            last_kf_frame.max(0.0)
        };

        let raw_frame = if time_sec.is_finite() {
            time_sec.max(0.0) * fps
        } else {
            0.0
        };

        let frame = match self.mode.trim().to_ascii_lowercase().as_str() {
            "single" => {
                if length > 0.0 {
                    raw_frame.min(length)
                } else {
                    raw_frame
                }
            }
            "mirror" => {
                if length > 0.0 {
                    let period = length * 2.0;
                    let m = raw_frame.rem_euclid(period);
                    if m <= length { m } else { period - m }
                } else {
                    0.0
                }
            }
            _ => {
                // "loop" (default)
                if length > 0.0 {
                    raw_frame.rem_euclid(length)
                } else {
                    0.0
                }
            }
        };

        if frame <= kfs[0].frame {
            return Some(kfs[0].value);
        }
        let last = kfs[kfs.len() - 1];
        if frame >= last.frame {
            return Some(last.value);
        }

        // Binary search for the first keyframe with `kf.frame > frame`
        let hi = kfs.partition_point(|k| k.frame <= frame);
        let lo = hi.saturating_sub(1);
        let k0 = kfs[lo];
        let k1 = kfs[hi.min(kfs.len() - 1)];
        let span = k1.frame - k0.frame;
        if span <= 1e-6 {
            return Some(k1.value);
        }
        let t = ((frame - k0.frame) / span).clamp(0.0, 1.0);
        Some(k0.value + (k1.value - k0.value) * t)
    }
}

/// A Wallpaper Engine property value that may be static, bound to a user property, driven by a SceneScript,
/// or animated via a property timeline keyframe animation.
#[derive(Debug, Clone)]
pub struct DynamicVal<T> {
    pub default: T,
    pub user: Option<UserBinding>,
    pub script: Option<ScriptBinding>,
    pub animation: Option<TimelineAnim>,
}

impl<T> DynamicVal<T> {
    pub fn constant(default: T) -> Self {
        Self {
            default,
            user: None,
            script: None,
            animation: None,
        }
    }

    pub fn is_scripted(&self) -> bool {
        self.script.is_some()
    }

    pub fn has_animation(&self) -> bool {
        self.animation.is_some()
    }
}

impl<T: FromWeValue> DynamicVal<T> {
    /// Parse a WE field that may be a primitive, string, or
    /// `{ "value": ..., "user": ..., "script": ..., "scriptproperties": ..., "animation": ... }`.
    pub fn parse_json(val: Option<&Value>, fallback: T) -> Self {
        let Some(v) = val else {
            return Self::constant(fallback);
        };
        if v.is_null() {
            return Self::constant(fallback);
        }
        if let Some(obj) = v.as_object() {
            let has_wrapper = obj.contains_key("value")
                || obj.contains_key("user")
                || obj.contains_key("script")
                || obj.contains_key("animation");
            if has_wrapper {
                let default = obj
                    .get("value")
                    .map(|inner| T::from_json_value(inner, fallback.clone()))
                    .unwrap_or(fallback);

                let user = obj.get("user").and_then(parse_user_binding);

                let script = obj.get("script").and_then(|s| s.as_str()).map(|src| {
                    let properties = obj
                        .get("scriptproperties")
                        .and_then(|p| p.as_object())
                        .cloned()
                        .unwrap_or_default();
                    ScriptBinding {
                        source: src.to_string(),
                        properties,
                    }
                });

                let animation = obj.get("animation").and_then(parse_timeline_anim);

                return Self {
                    default,
                    user,
                    script,
                    animation,
                };
            }
        }
        Self::constant(T::from_json_value(v, fallback))
    }

    /// Resolve the value using the active `UserProperties` (falls back to `self.default`).
    pub fn resolve(&self, props: &UserProperties) -> T {
        if let Some(ref binding) = self.user {
            T::resolve_user_binding(binding, props, &self.default)
        } else {
            self.default.clone()
        }
    }
}

impl DynamicVal<f32> {
    /// Resolve the value at `time_sec`, evaluating any attached `TimelineAnim` if present.
    pub fn resolve_at(&self, props: &UserProperties, time_sec: f32) -> f32 {
        let base = self.resolve(props);
        if let Some(ref anim) = self.animation
            && let Some(v) = anim.sample_channel(0, time_sec)
        {
            return if anim.relative { base + v } else { v };
        }
        base
    }
}

impl DynamicVal<Vec2> {
    /// Resolve the `Vec2` value at `time_sec`, evaluating any attached `TimelineAnim` if present.
    pub fn resolve_at(&self, props: &UserProperties, time_sec: f32) -> Vec2 {
        let base = self.resolve(props);
        let Some(ref anim) = self.animation else {
            return base;
        };
        let x = anim
            .sample_channel(0, time_sec)
            .map(|v| if anim.relative { base.x + v } else { v })
            .unwrap_or(base.x);
        let y = anim
            .sample_channel(1, time_sec)
            .map(|v| if anim.relative { base.y + v } else { v })
            .unwrap_or(base.y);
        Vec2::new(x, y)
    }
}

impl DynamicVal<Vec3> {
    /// Resolve the `Vec3` value at `time_sec`, evaluating any attached `TimelineAnim` if present.
    pub fn resolve_at(&self, props: &UserProperties, time_sec: f32) -> Vec3 {
        let base = self.resolve(props);
        let Some(ref anim) = self.animation else {
            return base;
        };
        let x = anim
            .sample_channel(0, time_sec)
            .map(|v| if anim.relative { base.x + v } else { v })
            .unwrap_or(base.x);
        let y = anim
            .sample_channel(1, time_sec)
            .map(|v| if anim.relative { base.y + v } else { v })
            .unwrap_or(base.y);
        let z = anim
            .sample_channel(2, time_sec)
            .map(|v| if anim.relative { base.z + v } else { v })
            .unwrap_or(base.z);
        Vec3::new(x, y, z)
    }
}

impl DynamicVal<Vec4> {
    /// Resolve the `Vec4` value at `time_sec`, evaluating any attached `TimelineAnim` if present.
    pub fn resolve_at(&self, props: &UserProperties, time_sec: f32) -> Vec4 {
        let base = self.resolve(props);
        let Some(ref anim) = self.animation else {
            return base;
        };
        let x = anim
            .sample_channel(0, time_sec)
            .map(|v| if anim.relative { base.x + v } else { v })
            .unwrap_or(base.x);
        let y = anim
            .sample_channel(1, time_sec)
            .map(|v| if anim.relative { base.y + v } else { v })
            .unwrap_or(base.y);
        let z = anim
            .sample_channel(2, time_sec)
            .map(|v| if anim.relative { base.z + v } else { v })
            .unwrap_or(base.z);
        let w = anim
            .sample_channel(3, time_sec)
            .map(|v| if anim.relative { base.w + v } else { v })
            .unwrap_or(base.w);
        Vec4::new(x, y, z, w)
    }
}

impl DynamicVal<ShaderValue> {
    /// Resolve the `ShaderValue` at `time_sec`, evaluating any attached `TimelineAnim` if present.
    pub fn resolve_at(&self, props: &UserProperties, time_sec: f32) -> ShaderValue {
        let base = self.resolve(props);
        let Some(ref anim) = self.animation else {
            return base;
        };
        let apply = |ch: usize, b: f32| -> f32 {
            anim.sample_channel(ch, time_sec)
                .map(|v| if anim.relative { b + v } else { v })
                .unwrap_or(b)
        };
        let ch_count = anim.channels.len();
        match base {
            ShaderValue::Vec4(v) => ShaderValue::Vec4(Vec4::new(
                apply(0, v.x),
                apply(1, v.y),
                apply(2, v.z),
                apply(3, v.w),
            )),
            ShaderValue::Vec3(v) => {
                ShaderValue::Vec3(Vec3::new(apply(0, v.x), apply(1, v.y), apply(2, v.z)))
            }
            ShaderValue::Vec2(v) => ShaderValue::Vec2(Vec2::new(apply(0, v.x), apply(1, v.y))),
            ShaderValue::Float(v) => match ch_count {
                2 => ShaderValue::Vec2(Vec2::new(apply(0, v), apply(1, v))),
                3 => ShaderValue::Vec3(Vec3::new(apply(0, v), apply(1, v), apply(2, v))),
                4 => ShaderValue::Vec4(Vec4::new(
                    apply(0, v),
                    apply(1, v),
                    apply(2, v),
                    apply(3, v),
                )),
                _ => ShaderValue::Float(apply(0, v)),
            },
            ShaderValue::Int(i) => ShaderValue::Float(apply(0, i as f32)),
        }
    }
}

fn parse_timeline_anim(v: &Value) -> Option<TimelineAnim> {
    let obj = v.as_object()?;
    let opts = obj.get("options").and_then(|o| o.as_object());
    let fps = opts
        .and_then(|o| o.get("fps"))
        .map(|f| f32::from_json_value(f, 30.0))
        .filter(|f| f.is_finite() && *f > 0.0)
        .unwrap_or(30.0);
    let mut length = opts
        .and_then(|o| o.get("length"))
        .map(|l| f32::from_json_value(l, 0.0))
        .filter(|l| l.is_finite() && *l >= 0.0)
        .unwrap_or(0.0);
    let mode = opts
        .and_then(|o| o.get("mode"))
        .and_then(|m| m.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("loop")
        .to_string();
    let relative = obj
        .get("relative")
        .map(|r| bool::from_json_value(r, false))
        .unwrap_or(false);

    let channel_keys = ["c0", "c1", "c2", "c3"];
    let mut channels: Vec<Vec<TimelineKeyframe>> = Vec::new();
    let mut last_non_empty = 0usize;
    let mut max_frame = 0.0f32;

    for (idx, key) in channel_keys.iter().enumerate() {
        let mut kfs = Vec::new();
        if let Some(arr) = obj.get(*key).and_then(|c| c.as_array()) {
            kfs.reserve(arr.len());
            for item in arr {
                if let Some(kobj) = item.as_object() {
                    let frame = kobj
                        .get("frame")
                        .map(|f| f32::from_json_value(f, 0.0))
                        .unwrap_or(0.0);
                    let value = kobj
                        .get("value")
                        .map(|val| f32::from_json_value(val, 0.0))
                        .unwrap_or(0.0);
                    if frame.is_finite() && value.is_finite() {
                        max_frame = max_frame.max(frame);
                        kfs.push(TimelineKeyframe { frame, value });
                    }
                }
            }
            kfs.sort_by(|a, b| a.frame.total_cmp(&b.frame));
        }
        if !kfs.is_empty() {
            last_non_empty = idx + 1;
        }
        channels.push(kfs);
    }

    if last_non_empty == 0 {
        return None;
    }
    channels.truncate(last_non_empty);
    if length <= 0.0 {
        length = max_frame;
    }

    Some(TimelineAnim {
        fps,
        length,
        mode,
        relative,
        channels,
    })
}

pub(crate) fn parse_user_binding(v: &Value) -> Option<UserBinding> {
    if let Some(name) = v.as_str() {
        if !name.is_empty() {
            return Some(UserBinding {
                name: name.to_string(),
                condition: None,
            });
        }
    } else if let Some(obj) = v.as_object() {
        let name = obj.get("name").and_then(|n| n.as_str())?;
        if !name.is_empty() {
            let condition = obj.get("condition").and_then(|c| {
                c.as_str()
                    .map(|s| s.to_string())
                    .or_else(|| c.as_i64().map(|i| i.to_string()))
                    .or_else(|| c.as_bool().map(|b| b.to_string()))
            });
            return Some(UserBinding {
                name: name.to_string(),
                condition,
            });
        }
    }
    None
}

pub(crate) fn parse_texture_slots(arr: &[Value]) -> Vec<Option<String>> {
    arr.iter()
        .map(|v| v.as_str().filter(|s| !s.is_empty()).map(|s| s.to_string()))
        .collect()
}

pub(crate) fn parse_combos(v: Option<&Value>) -> HashMap<String, i32> {
    let mut out = HashMap::new();
    if let Some(obj) = v.and_then(|x| x.as_object()) {
        for (k, val) in obj {
            let n = i32::from_json_value(val, 0);
            out.insert(k.clone(), n);
        }
    }
    out
}

pub(crate) fn parse_shader_constants(
    v: Option<&Value>,
) -> HashMap<String, DynamicVal<ShaderValue>> {
    let mut out = HashMap::new();
    if let Some(obj) = v.and_then(|x| x.as_object()) {
        for (k, val) in obj {
            let dv = DynamicVal::parse_json(Some(val), ShaderValue::Float(0.0));
            out.insert(k.clone(), dv);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(json: &str) -> UserProperties {
        UserProperties::from_project_json(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn dynamic_val_user_binding() {
        let v: Value = serde_json::from_str(r#"{"user":"speed","value":2.0}"#).unwrap();
        let dv = DynamicVal::<f32>::parse_json(Some(&v), 0.0);
        let with = props(r#"{"general":{"properties":{"speed":{"type":"slider","value":5}}}}"#);
        assert_eq!(dv.resolve(&with), 5.0);
        assert_eq!(dv.resolve(&UserProperties::default()), 2.0);

        let c: Value =
            serde_json::from_str(r#"{"user":{"name":"mode","condition":"3"},"value":2.0}"#)
                .unwrap();
        let dc = DynamicVal::<f32>::parse_json(Some(&c), 0.0);
        let mode = props(r#"{"general":{"properties":{"mode":{"type":"combo","value":1}}}}"#);
        assert_eq!(dc.resolve(&mode), 2.0);
    }

    #[test]
    fn timeline_loops() {
        let v: Value = serde_json::from_str(
            r#"{"value":0,"animation":{"c0":[{"frame":0,"value":0},{"frame":10,"value":10}],
                "options":{"fps":10,"length":10,"mode":"loop"}}}"#,
        )
        .unwrap();
        let dv = DynamicVal::<f32>::parse_json(Some(&v), 0.0);
        let p = UserProperties::default();
        assert_eq!(dv.resolve_at(&p, 0.5), 5.0);
        assert_eq!(dv.resolve_at(&p, 1.5), 5.0);
    }
}
