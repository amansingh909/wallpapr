// Ported from anima src/render/we_effect.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Uniform, texture and combo metadata from shader comments.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum UniformKind {
    Float,
    Int,
    Bool,
    Vec2,
    Vec3,
    Vec4,
    Mat3,
    Mat4,
    Sampler,
    FloatArray(usize),
    Other,
}

#[derive(Debug, Clone)]
pub(crate) struct RawUniform {
    pub(crate) name: String,
    pub(crate) kind: UniformKind,
    pub(crate) material: Option<String>,
    pub(crate) alt_materials: Vec<String>,
    pub(crate) label: Option<String>,
    pub(crate) default: Option<Value>,
    pub(crate) default_tex: Option<String>,
    pub(crate) slot: Option<usize>,
    /// For a sampler, the combo to set when a texture is bound.
    pub(crate) combo: Option<String>,
}

/// Evaluate simple `#if` / `#elif` / `#else` / `#endif` combo blocks so
/// uniform metadata from inactive shader branches (such as `#if MODE == 1` in
/// `foliagesway.vert` when `MODE == 0`) does not shadow active declarations.
pub(crate) fn filter_active_lines(src: &str, combos: &[(String, i32)]) -> String {
    let lookup = |name: &str| -> i32 {
        combos
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| *v)
            .unwrap_or(0)
    };
    fn strip_outer_parens(mut s: &str) -> &str {
        loop {
            s = s.trim();
            if !(s.starts_with('(') && s.ends_with(')')) {
                return s;
            }
            let mut depth = 0i32;
            let mut wraps_all = true;
            for (idx, b) in s.bytes().enumerate() {
                match b {
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 && idx + 1 < s.len() {
                            wraps_all = false;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if wraps_all && depth == 0 {
                s = &s[1..s.len() - 1];
            } else {
                return s;
            }
        }
    }
    fn eval_atom(expr: &str, lookup: &dyn Fn(&str) -> i32) -> i32 {
        let Some(_depth) = crate::typefix::DepthGuard::enter() else {
            return 0;
        };
        let e = strip_outer_parens(expr);
        if let Some(rest) = e.strip_prefix('!') {
            return i32::from(eval_atom(rest, lookup) == 0);
        }
        if let Some(rest) = e.strip_prefix("defined") {
            let after = rest.trim_start();
            if let Some(inner) = after.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
                return i32::from(lookup(inner.trim()) != 0);
            }
            if (rest.starts_with(char::is_whitespace) || rest.starts_with('('))
                && !after.is_empty()
                && after
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return i32::from(lookup(after) != 0);
            }
        }
        let operand = |s: &str| -> i32 {
            let s = strip_outer_parens(s);
            s.parse::<i32>().unwrap_or_else(|_| lookup(s))
        };
        if let Some((a, b)) = e.split_once("==") {
            return i32::from(operand(a) == operand(b));
        }
        if let Some((a, b)) = e.split_once("!=") {
            return i32::from(operand(a) != operand(b));
        }
        if let Some((a, b)) = e.split_once(">=") {
            return i32::from(operand(a) >= operand(b));
        }
        if let Some((a, b)) = e.split_once("<=") {
            return i32::from(operand(a) <= operand(b));
        }
        if let Some((a, b)) = e.split_once('>') {
            return i32::from(operand(a) > operand(b));
        }
        if let Some((a, b)) = e.split_once('<') {
            return i32::from(operand(a) < operand(b));
        }
        operand(e)
    }
    fn eval_cond(expr: &str, lookup: &dyn Fn(&str) -> i32) -> bool {
        let clean = expr.split("//").next().unwrap_or(expr).trim();
        clean.split("||").any(|or_part| {
            or_part
                .split("&&")
                .all(|and_part| eval_atom(and_part, lookup) != 0)
        })
    }

    // Stack of (parent_active, branch_active, matched_any_branch)
    let mut stack: Vec<(bool, bool, bool)> = Vec::new();
    let mut out = String::with_capacity(src.len());
    for line in src.lines() {
        let t = line.trim_start();
        let parent_active = stack.last().map(|&(_, a, _)| a).unwrap_or(true);
        if let Some(rest) = t.strip_prefix("#ifdef ") {
            let name = rest.split_whitespace().next().unwrap_or("");
            let cond = parent_active && lookup(name) != 0;
            stack.push((parent_active, cond, cond));
            continue;
        }
        if let Some(rest) = t.strip_prefix("#ifndef ") {
            let name = rest.split_whitespace().next().unwrap_or("");
            let cond = parent_active && lookup(name) == 0;
            stack.push((parent_active, cond, cond));
            continue;
        }
        if let Some(rest) = t.strip_prefix("#if ") {
            let cond = parent_active && eval_cond(rest, &lookup);
            stack.push((parent_active, cond, cond));
            continue;
        }
        if let Some(rest) = t.strip_prefix("#elif ") {
            if let Some((p_act, b_act, seen)) = stack.last_mut() {
                if *p_act && !*seen && eval_cond(rest, &lookup) {
                    *b_act = true;
                    *seen = true;
                } else {
                    *b_act = false;
                }
            }
            continue;
        }
        if t.starts_with("#else") {
            if let Some((p_act, b_act, seen)) = stack.last_mut() {
                *b_act = *p_act && !*seen;
                *seen = true;
            }
            continue;
        }
        if t.starts_with("#endif") {
            stack.pop();
            continue;
        }
        if parent_active {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

pub(crate) fn parse_uniforms(src: &str) -> Vec<RawUniform> {
    let mut out = Vec::new();
    for raw_line in src.lines() {
        let line = raw_line.trim();
        if !line.starts_with("uniform ") {
            continue;
        }
        let rest = &line["uniform ".len()..];
        let rest = rest.split(';').next().unwrap_or(rest).trim();
        let mut parts = rest.split_whitespace();
        let Some(ty) = parts.next() else { continue };
        let Some(name_part) = parts.next() else {
            continue;
        };
        let name = name_part
            .split('[')
            .next()
            .unwrap_or(name_part)
            .trim()
            .to_string();
        if name.is_empty() {
            continue;
        }
        let kind = match ty {
            "float" => {
                if let Some(len) = name_part.split('[').nth(1) {
                    let n = len.trim_end_matches(']').parse().unwrap_or(0);
                    UniformKind::FloatArray(n)
                } else {
                    UniformKind::Float
                }
            }
            "int" => UniformKind::Int,
            "bool" => UniformKind::Bool,
            "vec2" => UniformKind::Vec2,
            "vec3" => UniformKind::Vec3,
            "vec4" => UniformKind::Vec4,
            "mat3" => UniformKind::Mat3,
            "mat4" => UniformKind::Mat4,
            "sampler2D" => UniformKind::Sampler,
            _ => UniformKind::Other,
        };
        let meta = line
            .split_once("//")
            .and_then(|(_, c)| serde_json::from_str::<Value>(c.trim()).ok());
        let material = meta
            .as_ref()
            .and_then(|m| m.get("material"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let label = meta
            .as_ref()
            .and_then(|m| m.get("label"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let default = meta.as_ref().and_then(|m| m.get("default")).cloned();
        let default_tex = meta
            .as_ref()
            .and_then(|m| m.get("default"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let slot = if matches!(kind, UniformKind::Sampler) {
            name.strip_prefix("g_Texture")
                .and_then(|s| s.parse::<usize>().ok())
        } else {
            None
        };
        out.push(RawUniform {
            name,
            kind,
            material,
            alt_materials: Vec::new(),
            label,
            default,
            default_tex,
            slot,
            combo: meta
                .as_ref()
                .and_then(|m| m.get("combo"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Effect definitions
// ---------------------------------------------------------------------------

pub(crate) fn parse_combo_defaults(src: &str) -> Vec<(String, i32)> {
    let mut out = Vec::new();
    for line in src.lines() {
        let Some((_, tail)) = line.split_once("[COMBO") else {
            continue;
        };
        let Ok(meta) = serde_json::from_str::<Value>(tail.trim_start_matches(']').trim()) else {
            continue;
        };
        let Some(name) = meta.get("combo").and_then(|v| v.as_str()) else {
            continue;
        };
        let value = meta.get("default").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        out.push((name.to_string(), value));
    }
    out
}
