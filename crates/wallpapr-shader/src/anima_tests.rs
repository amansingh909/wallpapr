// Tests ported from anima src/render/we_effect.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md).
use crate::preprocess::{PRELUDE, preprocess};
use crate::reflect::filter_active_lines;

#[test]
fn clipping_mask_arithmetic_coerces_vec4_to_vec2() {
    let frag = r#"
uniform vec4 g_Texture0Resolution;
uniform vec4 g_Texture1Resolution;
uniform vec2 u_textureOffset;
uniform vec2 u_textureScale;
uniform vec2 u_texScaleCenter;
varying vec4 v_TexCoord;
#define ratioDiff_0 (g_Texture0Resolution.x / g_Texture0Resolution.y)
#define ratioDiff_1 (g_Texture1Resolution.x / g_Texture1Resolution.y)
#define ratioDiff vec2(ratioDiff_1, ratioDiff_0)
#define texScaleCenter (u_texScaleCenter * 2.0 - 1.0)
void main() {
vec2 uvTex = ((v_TexCoord * 2.0 - 1.0 - texScaleCenter) / ratioDiff / u_textureScale + 1.0 + texScaleCenter) / 2.0 - u_textureOffset;
}
"#;
    let out = preprocess(frag, false, &[]);
    let out_line = out.lines().find(|l| l.contains("uvTex")).unwrap_or("");
    assert!(
        out_line.contains("(v_TexCoord * 2.0 - 1.0).xy - texScaleCenter"),
        "unexpected uvTex coercion: {out_line}"
    );
}

#[test]
fn preserves_multiple_statements_on_declaration_line() {
    let frag = r#"
void main() {
vec3 p = vec3(1.0);
vec3 a = p; a.z = frac(a.z) - 0.5;
float x = 1.0; x = x + 2.0;
gl_FragColor = vec4(a.z, x, 0.0, 1.0);
}
"#;
    let out = preprocess(frag, false, &[]);
    assert!(
        out.contains("a.z = frac(a.z) - 0.5;"),
        "lost trailing stmt: {out}"
    );
    assert!(
        out.contains("x = x + 2.0;"),
        "lost trailing scalar stmt: {out}"
    );
}

#[test]
fn preamble_uses_row_major_mat_vec_mul_and_nan_guards() {
    let out = preprocess("void main() {}", false, &[]);
    assert!(out.contains("vec4 mmul(mat4 m, vec4 v) { return v * m; }"));
    assert!(out.contains("vec3 mmul(mat3 m, vec3 v) { return v * m; }"));
    assert!(out.contains("vec2 mmul(mat2 m, vec2 v) { return v * m; }"));
    // HLSL matrices are row-major: GLSL storage is the transpose, so
    // composing A*B has to come out as b * a.
    assert!(out.contains("mat4 mmul(mat4 a, mat4 b) { return b * a; }"));
    assert!(out.contains("mat3 mmul(mat3 a, mat3 b) { return b * a; }"));
    assert!(out.contains("mat2 mmul(mat2 a, mat2 b) { return b * a; }"));
    assert!(out.contains("float we_pow(float a, float b) { return pow(max(a, 1e-6), b); }"));
    assert!(
        out.contains("vec4 we_pow(vec4 a, float b) { return pow(max(a, vec4(1e-6)), vec4(b)); }")
    );
    assert!(out.contains("float we_distance(vec2 a, vec2 b) { return distance(clamp(a, -1e6, 1e6), clamp(b, -1e6, 1e6)); }"));
    assert!(out.contains("#define distance(a, b) we_distance(a, b)"));
}

#[test]
fn comparison_group_as_ternary_operand_is_cast_not_condition() {
    let frag = r#"
uniform float u_threshold;
void main() {
float luma = 0.5;
vec4 lightMap = vec4(0.0);
vec4 sample_ = vec4(1.0);
lightMap = luma > (u_threshold != 0.0) ? lightMap + sample_ : lightMap;
}
"#;
    let out = preprocess(frag, false, &[]);
    let line = out
        .lines()
        .find(|l| l.contains("u_threshold !="))
        .unwrap_or("");
    assert!(
        line.contains("luma > float((u_threshold != 0.0)) ?"),
        "boolean operand was not cast: {line}"
    );
}

#[test]
fn ternary_condition_keeps_comparison_operand_unwrapped() {
    let frag = r#"
uniform float u_threshold;
void main() {
float luma = 0.5;
float x = luma > u_threshold ? 1.0 : 0.0;
gl_FragColor = vec4(x);
}
"#;
    let out = preprocess(frag, false, &[]);
    let line = out
        .lines()
        .find(|l| l.contains("luma > u_threshold ?"))
        .unwrap_or("");
    assert!(
        line.contains("luma > u_threshold ? 1.0 : 0.0"),
        "comparison operand was wrapped as a condition: {line}"
    );
}

#[test]
fn swizzled_assignment_broadcasts_scalar_return() {
    let frag = r#"
float greyscale(vec3 color) { return color.g; }
void main() {
vec4 albedo = vec4(1.0);
albedo.rgb = greyscale(albedo.rgb);
gl_FragColor = albedo;
}
"#;
    let out = preprocess(frag, false, &[]);
    assert!(
        out.contains("albedo.rgb = vec3(greyscale(albedo.rgb));"),
        "scalar result was not broadcast: {out}"
    );
}

#[test]
fn uint_arithmetic_is_demoted_to_int() {
    let frag = r#"
#define RESOLUTION 64
void main() {
uint barFreq1 = uint(3.0);
uint barFreq2 = (barFreq1 + 1) % RESOLUTION;
gl_FragColor = vec4(float(barFreq2));
}
"#;
    let out = preprocess(frag, false, &[]);
    assert!(!out.contains("uint "), "uint survived: {out}");
    assert!(
        out.contains("int barFreq2 = (barFreq1 + 1) % RESOLUTION;"),
        "integer modulo was not demoted: {out}"
    );
}

#[test]
fn integer_variable_as_float_builtin_argument_is_cast() {
    let frag = r#"
void main() {
int nodeNum = 2;
float w = step(0.5, nodeNum);
gl_FragColor = vec4(w);
}
"#;
    let out = preprocess(frag, false, &[]);
    assert!(
        out.contains("step(0.5, float(nodeNum))"),
        "integer argument was not cast: {out}"
    );
}

#[test]
fn filter_active_lines_evaluates_defined_expressions() {
    let src = "\
#if defined(FOO) && BAR == 1
uniform float g_Both;
#endif
#if !defined(FOO)
uniform float g_NotFoo;
#endif
#if (defined(BAZ))
uniform float g_Baz;
#endif";
    let combos = vec![("FOO".to_string(), 1), ("BAR".to_string(), 1)];
    let active = filter_active_lines(src, &combos);
    assert!(active.contains("g_Both"), "got:\n{active}");
    assert!(!active.contains("g_NotFoo"), "got:\n{active}");
    assert!(!active.contains("g_Baz"), "got:\n{active}");
}

#[test]
fn prelude_smoothstep_uses_hermite_interpolation_without_edge_order_ub() {
    assert!(PRELUDE.contains("float t = clamp((x - a) / (b - a), 0.0, 1.0);"));
    assert!(!PRELUDE.contains(": smoothstep(a, b, x)"));
}

// Wallpapr's own tests for the same pipeline.

#[test]
fn undefined_condition_names_keep_ifdef_false() {
    let frag = "#if FOO\nuniform float g_A;\n#endif\n#ifdef FOO\nTHIS_WOULD_NOT_COMPILE\n#endif\n#if defined(FOO) || BAR\nALSO_BAD\n#endif\nvoid main() { gl_FragColor = vec4(1.0); }\n";
    let out = preprocess(frag, false, &[]);
    assert!(
        !out.contains("#define FOO"),
        "FOO must stay undefined for #ifdef: {out}"
    );
    assert!(
        out.contains("#if 0\n"),
        "a bare undefined name reads as 0: {out}"
    );
    assert!(out.contains("#ifdef FOO"), "{out}");
    assert!(out.contains("#if defined(FOO) || 0"), "{out}");
}

#[test]
fn int_assigned_to_frag_color_component_is_floatified() {
    let frag = "void main() {\n    gl_FragColor.rgb = vec3(1.0);\n    gl_FragColor.a = 1;\n}\n";
    let out = preprocess(frag, false, &[]);
    assert!(out.contains("fragColor.a = 1.0;"), "{out}");
    assert_eq!(out.matches("out vec4 fragColor;").count(), 1, "{out}");
}
