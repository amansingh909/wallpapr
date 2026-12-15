// Ported from anima src/render/we_effect.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Include expansion and the HLSL flavored to GLSL ES 3.00 rewrite.

use std::collections::HashSet;

use crate::ShaderError;
use crate::typefix::*;

pub(crate) const PRELUDE: &str = r#"
#define M_PI 3.14159265359
#define M_PI_HALF 1.57079632679
#define M_PI_2 6.28318530718
#define SQRT_2 1.41421356237
#define SQRT_3 1.73205080756
#define CAST2(x) vec2(x)
#define CAST3(x) vec3(x)
#define CAST4(x) vec4(x)
#define CAST3X3(x) mat3(x)
#define CASTF(x) float(x)
#define CASTI(x) int(x)
#define CASTU(x) uint(x)
#define texSample2D(t, uv) texture(t, (uv).xy)
#define texSample2DLod(t, uv, l) textureLod(t, (uv).xy, float(l))
#define frac(x) fract(x)
#define fmod(x, y) mod(x, y)
#define lerp(a, b, t) we_mix(a, b, t)
#define atan2(y, x) atan(y, x)
#define ddx(x) dFdx(x)
#define ddy(x) dFdy(x)
#define log10(x) (log2(x) * 0.3010299956639812)
#define TEX0FORMAT 0
#define TEX1FORMAT 0
#define TEX2FORMAT 0
#define TEX3FORMAT 0
#define TEX4FORMAT 0
#define TEX5FORMAT 0
#define TEX6FORMAT 0
#define TEX7FORMAT 0

float saturate(float x) { return clamp(x, 0.0, 1.0); }
vec2 saturate(vec2 x) { return clamp(x, 0.0, 1.0); }
vec3 saturate(vec3 x) { return clamp(x, 0.0, 1.0); }
vec4 saturate(vec4 x) { return clamp(x, 0.0, 1.0); }

// HLSL implicitly converts between vector sizes in `mix`; GLSL ES neither
// allows implicit conversion nor overloading a built-in name, so route every
// call through our own helper.
vec2 we_mix(vec2 a, vec2 b, float t) { return mix(a, b, t); }
vec3 we_mix(vec3 a, vec3 b, float t) { return mix(a, b, t); }
vec4 we_mix(vec4 a, vec4 b, float t) { return mix(a, b, t); }
float we_mix(float a, float b, float t) { return mix(a, b, t); }
vec2 we_mix(vec2 a, vec2 b, vec2 t) { return mix(a, b, t); }
vec3 we_mix(vec3 a, vec3 b, vec3 t) { return mix(a, b, t); }
vec4 we_mix(vec4 a, vec4 b, vec4 t) { return mix(a, b, t); }
vec3 we_mix(vec4 a, vec3 b, float t) { return mix(a.rgb, b, t); }
vec3 we_mix(vec3 a, vec4 b, float t) { return mix(a, b.rgb, t); }
vec3 we_mix(vec4 a, vec3 b, vec3 t) { return mix(a.rgb, b, t); }
vec3 we_mix(vec3 a, vec4 b, vec3 t) { return mix(a, b.rgb, t); }
vec4 we_mix(vec4 a, float b, float t) { return mix(a, vec4(b), t); }
vec3 we_mix(vec3 a, float b, float t) { return mix(a, vec3(b), t); }
vec2 we_mix(vec2 a, float b, float t) { return mix(a, vec2(b), t); }
vec4 we_mix(float a, vec4 b, float t) { return mix(vec4(a), b, t); }
vec3 we_mix(float a, vec3 b, float t) { return mix(vec3(a), b, t); }
vec2 we_mix(float a, vec2 b, float t) { return mix(vec2(a), b, t); }
vec4 we_mix(float a, vec4 b, vec4 t) { return mix(vec4(a), b, t); }
vec3 we_mix(float a, vec3 b, vec3 t) { return mix(vec3(a), b, t); }
vec2 we_mix(float a, vec2 b, vec2 t) { return mix(vec2(a), b, t); }
vec4 we_mix(vec4 a, float b, vec4 t) { return mix(a, vec4(b), t); }
vec3 we_mix(vec3 a, float b, vec3 t) { return mix(a, vec3(b), t); }
vec2 we_mix(vec2 a, float b, vec2 t) { return mix(a, vec2(b), t); }
#define mix(a, b, t) we_mix(a, b, t)

float we_pow(float a, float b) { return pow(max(a, 1e-6), b); }
vec2 we_pow(vec2 a, vec2 b) { return pow(max(a, vec2(1e-6)), b); }
vec3 we_pow(vec3 a, vec3 b) { return pow(max(a, vec3(1e-6)), b); }
vec4 we_pow(vec4 a, vec4 b) { return pow(max(a, vec4(1e-6)), b); }
vec2 we_pow(vec2 a, float b) { return pow(max(a, vec2(1e-6)), vec2(b)); }
vec3 we_pow(vec3 a, float b) { return pow(max(a, vec3(1e-6)), vec3(b)); }
vec4 we_pow(vec4 a, float b) { return pow(max(a, vec4(1e-6)), vec4(b)); }
#define pow(a, b) we_pow(a, b)
float we_distance(float a, float b) { return distance(clamp(a, -1e6, 1e6), clamp(b, -1e6, 1e6)); }
float we_distance(vec2 a, vec2 b) { return distance(clamp(a, -1e6, 1e6), clamp(b, -1e6, 1e6)); }
float we_distance(vec3 a, vec3 b) { return distance(clamp(a, -1e6, 1e6), clamp(b, -1e6, 1e6)); }
float we_distance(vec4 a, vec4 b) { return distance(clamp(a, -1e6, 1e6), clamp(b, -1e6, 1e6)); }
#define distance(a, b) we_distance(a, b)

float we_max(float a, float b) { return max(a, b); }
vec2 we_max(vec2 a, vec2 b) { return max(a, b); }
vec3 we_max(vec3 a, vec3 b) { return max(a, b); }
vec4 we_max(vec4 a, vec4 b) { return max(a, b); }
vec2 we_max(vec2 a, float b) { return max(a, vec2(b)); }
vec3 we_max(vec3 a, float b) { return max(a, vec3(b)); }
vec4 we_max(vec4 a, float b) { return max(a, vec4(b)); }
vec2 we_max(float a, vec2 b) { return max(vec2(a), b); }
vec3 we_max(float a, vec3 b) { return max(vec3(a), b); }
vec4 we_max(float a, vec4 b) { return max(vec4(a), b); }
#define max(a, b) we_max(a, b)

// HLSL's smoothstep with equal edges behaves like a step (saturate(inf));
// GLSL leaves it undefined, which breaks audio `bounds` like "0.6 0.6".
float we_smoothstep(float a, float b, float x) {
    if (a == b) return step(a, x);
    float t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
vec2 we_smoothstep(float a, float b, vec2 x) {
    if (a == b) return step(vec2(a), x);
    vec2 t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
vec3 we_smoothstep(float a, float b, vec3 x) {
    if (a == b) return step(vec3(a), x);
    vec3 t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
vec4 we_smoothstep(float a, float b, vec4 x) {
    if (a == b) return step(vec4(a), x);
    vec4 t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
vec2 we_smoothstep(vec2 a, vec2 b, vec2 x) {
    vec2 eq = step(a, x);
    vec2 neq = vec2(notEqual(a, b));
    vec2 d = mix(vec2(1.0), b - a, neq);
    vec2 t = clamp((x - a) / d, 0.0, 1.0);
    return mix(eq, t * t * (3.0 - 2.0 * t), neq);
}
vec3 we_smoothstep(vec3 a, vec3 b, vec3 x) {
    vec3 eq = step(a, x);
    vec3 neq = vec3(notEqual(a, b));
    vec3 d = mix(vec3(1.0), b - a, neq);
    vec3 t = clamp((x - a) / d, 0.0, 1.0);
    return mix(eq, t * t * (3.0 - 2.0 * t), neq);
}
vec4 we_smoothstep(vec4 a, vec4 b, vec4 x) {
    vec4 eq = step(a, x);
    vec4 neq = vec4(notEqual(a, b));
    vec4 d = mix(vec4(1.0), b - a, neq);
    vec4 t = clamp((x - a) / d, 0.0, 1.0);
    return mix(eq, t * t * (3.0 - 2.0 * t), neq);
}
#define smoothstep(a, b, x) we_smoothstep(a, b, x)

vec4 mmul(vec4 v, mat4 m) { return m * v; }
vec4 mmul(mat4 m, vec4 v) { return v * m; }
vec3 mmul(vec3 v, mat3 m) { return m * v; }
vec3 mmul(mat3 m, vec3 v) { return v * m; }
vec2 mmul(vec2 v, mat2 m) { return m * v; }
vec2 mmul(mat2 m, vec2 v) { return v * m; }
mat4 mmul(mat4 a, mat4 b) { return b * a; }
mat3 mmul(mat3 a, mat3 b) { return b * a; }
mat2 mmul(mat2 a, mat2 b) { return b * a; }
#define mul(a, b) mmul(a, b)

vec2 modV2(vec2 x, vec2 y) { return mod(x, y); }
"#;

/// Inlines `#include "name"` lines using `include`, at most 8 deep, each
/// header once. `#require` lines are dropped. A `common_blur.h` include that
/// comes before `g_Texture0` is declared is moved after that declaration,
/// as anima does. A header the resolver cannot find is an error.
pub(crate) fn expand_includes(
    src: &str,
    include: &dyn Fn(&str) -> Option<String>,
) -> Result<String, ShaderError> {
    let mut included = HashSet::new();
    expand_includes_inner(src, 0, &mut included, include)
}

fn load_header(
    name: &str,
    include: &dyn Fn(&str) -> Option<String>,
) -> Result<String, ShaderError> {
    include(name).ok_or_else(|| ShaderError::MissingInclude(name.to_string()))
}

fn expand_includes_inner(
    src: &str,
    depth: usize,
    included: &mut HashSet<String>,
    include: &dyn Fn(&str) -> Option<String>,
) -> Result<String, ShaderError> {
    if depth > 8 {
        return Ok(src.to_string());
    }
    let mut out = String::with_capacity(src.len() + 2048);
    let mut deferred_blur = false;
    let mut g_tex0_seen = false;
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("#require") {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#include") {
            let name = rest
                .trim()
                .trim_start_matches('"')
                .trim_end_matches('"')
                .trim();
            if included.contains(name) {
                continue;
            }
            if name == "common_blur.h" && !g_tex0_seen {
                deferred_blur = true;
                continue;
            }
            let header = load_header(name, include)?;
            included.insert(name.to_string());
            out.push_str(&expand_includes_inner(
                &header,
                depth + 1,
                included,
                include,
            )?);
            out.push('\n');
            continue;
        }
        out.push_str(line);
        out.push('\n');
        if trimmed.starts_with("uniform sampler2D g_Texture0") {
            g_tex0_seen = true;
            if deferred_blur && !included.contains("common_blur.h") {
                let header = load_header("common_blur.h", include)?;
                included.insert("common_blur.h".to_string());
                out.push_str(&expand_includes_inner(
                    &header,
                    depth + 1,
                    included,
                    include,
                )?);
                out.push('\n');
                deferred_blur = false;
            }
        }
    }
    if deferred_blur && !included.contains("common_blur.h") {
        let header = load_header("common_blur.h", include)?;
        included.insert("common_blur.h".to_string());
        out.push_str(&expand_includes_inner(
            &header,
            depth + 1,
            included,
            include,
        )?);
        out.push('\n');
    }
    Ok(out)
}

/// Rewrites one stage, whose includes are already expanded, into GLSL ES
/// 3.00 with the combos defined at the top.
pub(crate) fn preprocess(src: &str, vertex: bool, combos: &[(String, i32)]) -> String {
    let mut src = src.replace("\r\n", "\n");
    src = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("#version"))
        .collect::<Vec<_>>()
        .join("\n");

    if vertex {
        src = replace_word(&src, "attribute", "in");
        src = replace_word(&src, "varying", "out");
    } else {
        src = replace_word(&src, "varying", "in");
        src = replace_word(&src, "attribute", "in");
        src = src.replace("gl_FragColor", "fragColor");
        // Declare the output up front so the type passes know it is a vec4.
        if !src.contains("out vec4 fragColor") && !src.contains("out highp vec4 fragColor") {
            src = format!("out vec4 fragColor;\n{src}");
        }
    }
    src = src.replace("texture2D(", "texture(");
    // `sample` and `input` are reserved words in GLSL ES 3.00 but common local
    // variable names in Wallpaper Engine's HLSL shaders.
    src = replace_word(&src, "sample", "sample_");
    src = replace_word(&src, "input", "input_");

    // Strip HLSL preprocessor trailing `;` on `#if`/`#elif` and accidental
    // swizzles on top-level `in`/`out` varying declarations (e.g. `in vec4 v_Size.xy;`).
    src = sanitize_preprocessor_and_varyings(&src);

    // Relax HLSL-style `const` on local runtime initializers and unsized arrays.
    src = src
        .replace("const vec2 ", "vec2 ")
        .replace("const vec3 ", "vec3 ")
        .replace("const vec4 ", "vec4 ")
        .replace("const float ", "float ")
        .replace("const int ", "int ")
        .replace("const mat3 ", "mat3 ")
        .replace("const mat4 ", "mat4 ")
        .replace("float weight[5] = float[](", "float weight[5] = float[5](")
        .replace("v_PointerUV * (", "v_PointerUV.xy * (")
        .replace("* v_PixelSize;", "* v_PixelSize.xy;");

    // HLSL numeric coercions: promote integer literals and wrap integer
    // variables used in float arithmetic (GLSL ES forbids both implicitly).
    src = demote_uint_types(&src);
    let float_names = float_identifiers(&src);
    src = src
        .lines()
        .map(|line| floatify_int_literals(line, &float_names))
        .collect::<Vec<_>>()
        .join("\n");
    let combo_names: Vec<String> = combos.iter().map(|(n, _)| n.clone()).collect();
    let mut int_like = combo_names.clone();
    for name in int_define_names(&src) {
        if !int_like.iter().any(|n| n == &name) {
            int_like.push(name);
        }
    }
    src = wrap_int_vars(&src, &int_like);

    // Repair common HLSL semantics that GLSL ES rejects: implicit vector
    // truncation/promotion, integer booleans, and non-constant global
    // initializers.
    src = rename_builtin_redefinitions(&src);
    src = coerce_bool_arithmetic(&src);
    let mut types = identifier_widths(&src);
    let functions = function_widths(&src);
    collect_define_widths(&src, &mut types, &functions);
    let params = function_params(&src, &types);
    let mut int_names = int_identifiers(&src);
    for name in &int_like {
        if !int_names.iter().any(|n| n == name) {
            int_names.push(name.clone());
        }
    }
    src = coerce_mixed_arithmetic(&src, &types, &functions);
    src = coerce_assignments(&src, &types, &functions, &int_names);
    src = coerce_call_args(&src, &types, &functions, &params, &int_names);
    src = coerce_for_headers(&src, &types);
    src = coerce_float_modulo(&src, &types, &functions);
    src = coerce_array_indices(&src, &types);
    src = coerce_return_values(&src, &types, &functions, &int_names);
    src = hoist_global_initializers(&src);
    let float_scalars: Vec<String> = types
        .iter()
        .filter(|&(k, &w)| w == 1 && !functions.contains_key(k))
        .map(|(k, _)| k.clone())
        .collect();
    src = coerce_bool_conditions(&src, &int_names, &float_scalars);

    // Balance stray `#endif` directives in custom Workshop shaders.
    let mut if_depth = 0i32;
    let mut balanced_lines = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        if t.starts_with("#if") {
            if_depth += 1;
            balanced_lines.push(line);
        } else if t.starts_with("#endif") {
            if if_depth > 0 {
                if_depth -= 1;
                balanced_lines.push(line);
            }
        } else {
            balanced_lines.push(line);
        }
    }
    src = balanced_lines.join("\n");
    for _ in 0..if_depth {
        src.push_str("\n#endif\n");
    }

    let mut out = String::with_capacity(src.len() + PRELUDE.len() + 512);
    out.push_str("#version 300 es\n");
    out.push_str("#extension GL_EXT_shader_implicit_conversions : enable\n");
    out.push_str("precision highp float;\nprecision highp int;\nprecision highp sampler2D;\n");
    let mut combos = combos.to_vec();
    combos.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, value) in &combos {
        out.push_str(&format!("#define {name} {value}\n"));
    }
    if !vertex && !src.contains("out vec4 fragColor") && !src.contains("out highp vec4 fragColor") {
        out.push_str("out vec4 fragColor;\n");
    }
    // Avoid duplicate `#define M_PI` if the shader/header already defines it.
    let prelude = if src.contains("#define M_PI") {
        PRELUDE.replace("#define M_PI 3.14159265359\n", "")
    } else {
        PRELUDE.to_string()
    };
    // A shader with its own `modV2` must not inherit our helper.
    let prelude = if src.contains("modV2") {
        prelude.replace("vec2 modV2(vec2 x, vec2 y) { return mod(x, y); }\n", "")
    } else {
        prelude
    };
    out.push_str(&prelude);
    // Wallpaper Engine relies on undefined #if identifiers evaluating to 0
    // (the OpenGL ES preprocessor instead rejects them).
    let mut defined: Vec<String> = combos.iter().map(|(n, _)| n.clone()).collect();
    for line in prelude.lines().chain(src.lines()) {
        if let Some(rest) = line.trim_start().strip_prefix("#define ") {
            if let Some(name) = rest.split(|c: char| c.is_whitespace() || c == '(').next() {
                if !name.is_empty() {
                    defined.push(name.to_string());
                }
            }
        }
    }
    // Rewriting the `#if` lines instead of defining the names keeps
    // `#ifdef NAME` and `defined(NAME)` false for them.
    let undefined: Vec<String> = condition_macros(&src)
        .into_iter()
        .filter(|name| !defined.iter().any(|n| n == name))
        .collect();
    if !undefined.is_empty() {
        src = src
            .lines()
            .map(|line| zero_undefined_names(line, &undefined))
            .collect::<Vec<_>>()
            .join("\n");
    }
    out.push_str(&src);
    out
}

/// In an `#if` or `#elif` line, replaces each of `names` with `0`, except
/// where it is the operand of `defined`.
fn zero_undefined_names(line: &str, names: &[String]) -> String {
    let t = line.trim_start();
    let Some(prefix_len) = ["#if ", "#elif "]
        .iter()
        .find(|p| t.starts_with(**p))
        .map(|p| p.len())
    else {
        return line.to_string();
    };
    let head = line.len() - t.len() + prefix_len;
    let (keep, expr) = line.split_at(head);
    let bytes = expr.as_bytes();
    let mut out = String::with_capacity(line.len());
    out.push_str(keep);
    let mut i = 0;
    let mut after_defined = false;
    while i < bytes.len() {
        if is_ident_start(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &expr[start..i];
            if word == "defined" {
                after_defined = true;
                out.push_str(word);
                continue;
            }
            if !after_defined && names.iter().any(|n| n == word) {
                out.push('0');
            } else {
                out.push_str(word);
            }
            after_defined = false;
        } else {
            let c = bytes[i] as char;
            if !(c == '(' || c.is_whitespace()) {
                after_defined = false;
            }
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Identifiers referenced by `#if` / `#elif` expressions.
pub(crate) fn condition_macros(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in src.lines() {
        let line_no_comment = line.split("//").next().unwrap_or(line);
        let trimmed = line_no_comment.trim_start();
        let expr = if let Some(rest) = trimmed.strip_prefix("#if ") {
            Some(rest)
        } else {
            trimmed.strip_prefix("#elif ")
        };
        let Some(expr) = expr else { continue };
        let bytes = expr.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if is_ident_start(bytes[i]) {
                let start = i;
                while i < bytes.len() && is_ident_char(bytes[i]) {
                    i += 1;
                }
                let word = &expr[start..i];
                if word != "defined" && !out.iter().any(|w| w == word) {
                    out.push(word.to_string());
                }
            } else {
                i += 1;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// HLSL -> GLSL numeric coercions
// ---------------------------------------------------------------------------
