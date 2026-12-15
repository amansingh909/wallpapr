// Ported from anima src/render/scene.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! The JSON value helpers and 2D affine math anima's particle code uses.

#![allow(dead_code)]

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Affine {
    pub fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        }
    }
    pub fn translate(x: f32, y: f32) -> Self {
        Self {
            tx: x,
            ty: y,
            ..Self::identity()
        }
    }
    #[cfg(test)]
    pub fn rotate(r: f32) -> Self {
        let (s, c) = r.sin_cos();
        Self {
            a: c,
            b: s,
            c: -s,
            d: c,
            tx: 0.0,
            ty: 0.0,
        }
    }
    #[cfg(test)]
    pub fn scale(x: f32, y: f32) -> Self {
        Self {
            a: x,
            b: 0.0,
            c: 0.0,
            d: y,
            tx: 0.0,
            ty: 0.0,
        }
    }
    /// `self * rhs`: apply `rhs` first, then `self`.
    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            tx: self.a * rhs.tx + self.c * rhs.ty + self.tx,
            ty: self.b * rhs.tx + self.d * rhs.ty + self.ty,
        }
    }
    pub fn apply(self, p: [f32; 2]) -> [f32; 2] {
        [
            self.a * p[0] + self.c * p[1] + self.tx,
            self.b * p[0] + self.d * p[1] + self.ty,
        ]
    }
    pub fn apply_vec(self, v: [f32; 2]) -> [f32; 2] {
        [self.a * v[0] + self.c * v[1], self.b * v[0] + self.d * v[1]]
    }
    pub fn invert_point(self, p: [f32; 2]) -> Option<[f32; 2]> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-6 {
            return None;
        }
        let dx = p[0] - self.tx;
        let dy = p[1] - self.ty;
        Some([
            (self.d * dx - self.c * dy) / det,
            (-self.b * dx + self.a * dy) / det,
        ])
    }
}

pub fn matches_condition(actual: &serde_json::Value, condition: &str) -> bool {
    let s_actual = value_to_string(actual);
    let a_trim = s_actual.trim();
    let c_trim = condition.trim();
    if a_trim == c_trim {
        return true;
    }
    if let (Ok(na), Ok(nc)) = (a_trim.parse::<f64>(), c_trim.parse::<f64>()) {
        return (na - nc).abs() < 1e-6;
    }
    false
}

pub fn prop_get<'a>(
    props: &'a HashMap<String, serde_json::Value>,
    name: &str,
) -> Option<&'a serde_json::Value> {
    props.get(name).or_else(|| {
        props
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v)
    })
}

pub fn resolve_prop(
    v: &serde_json::Value,
    props: &HashMap<String, serde_json::Value>,
) -> serde_json::Value {
    if let Some(obj) = v.as_object() {
        if let Some(user) = obj.get("user") {
            match user {
                serde_json::Value::String(name) => {
                    if let Some(actual) = prop_get(props, name) {
                        return actual.clone();
                    }
                }
                serde_json::Value::Object(uobj) => {
                    if let Some(name) = uobj.get("name").and_then(|n| n.as_str()) {
                        if let Some(actual) = prop_get(props, name) {
                            if let Some(cond) = uobj.get("condition").and_then(|c| c.as_str()) {
                                return serde_json::Value::Bool(matches_condition(actual, cond));
                            }
                            return actual.clone();
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(inner) = obj.get("value") {
            if inner.is_object() {
                let resolved_inner = resolve_prop(inner, props);
                let mut out = obj.clone();
                out.insert("value".to_string(), resolved_inner);
                return serde_json::Value::Object(out);
            }
        }
    }
    v.clone()
}

pub fn value_bool(v: &serde_json::Value) -> Option<bool> {
    match v {
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::Number(n) => Some(n.as_f64().unwrap_or(0.0) != 0.0),
        serde_json::Value::String(s) => {
            Some(s.eq_ignore_ascii_case("true") || s == "1" || s.eq_ignore_ascii_case("on"))
        }
        serde_json::Value::Object(o) => o.get("value").and_then(value_bool),
        _ => None,
    }
}

pub fn value_f32(v: &serde_json::Value) -> Option<f32> {
    match v {
        serde_json::Value::Number(n) => n.as_f64().map(|f| f as f32),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        serde_json::Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        serde_json::Value::Object(o) => o.get("value").and_then(value_f32),
        _ => None,
    }
}

pub fn value_vec(v: &serde_json::Value, n: usize, default: [f32; 3]) -> [f32; 3] {
    match v {
        serde_json::Value::String(s) => parse_vec_str_n(s, n, default),
        serde_json::Value::Array(a) => {
            let mut out = default;
            for (i, item) in a.iter().take(3).enumerate() {
                out[i] = value_f32(item).unwrap_or(default[i]);
            }
            out
        }
        serde_json::Value::Object(o) => o
            .get("value")
            .map(|inner| value_vec(inner, n, default))
            .unwrap_or(default),
        _ => default,
    }
}

pub fn parse_vec_str_n(s: &str, n: usize, default: [f32; 3]) -> [f32; 3] {
    let mut out = default;
    let mut count = 0;
    for part in s
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
    {
        if count >= n || count >= 3 {
            break;
        }
        if let Ok(v) = part.parse::<f32>() {
            out[count] = v;
            count += 1;
        }
    }
    out
}

pub fn parse_color(v: &serde_json::Value, default: [f32; 3]) -> [f32; 3] {
    if let serde_json::Value::String(s) = v {
        if s.trim().starts_with('#') {
            return parse_vec3_str(s, default);
        }
    }
    if let serde_json::Value::Object(o) = v {
        if let Some(inner) = o.get("value") {
            return parse_color(inner, default);
        }
    }
    let mut c = value_vec(v, 3, default);
    if c.iter().any(|x| *x > 1.0) {
        for x in &mut c {
            *x = (*x / 255.0).clamp(0.0, 1.0);
        }
    }
    c
}

pub fn parse_vec3_str(s: &str, default: [f32; 3]) -> [f32; 3] {
    let trimmed = s.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        if hex.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            ) {
                return [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
            }
        }
    }
    let mut vals: Vec<f32> = trimmed
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse::<f32>().ok())
        .collect();
    if vals.len() >= 3 {
        if vals.iter().any(|&x| x > 1.0) {
            for x in &mut vals {
                *x = (*x / 255.0).clamp(0.0, 1.0);
            }
        }
        [vals[0], vals[1], vals[2]]
    } else {
        default
    }
}
pub fn value_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Object(o) => o.get("value").map(value_to_string).unwrap_or_default(),
        _ => String::new(),
    }
}
