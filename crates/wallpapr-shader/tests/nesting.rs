use std::collections::BTreeMap;

use wallpapr_shader::{ShaderError, ShaderSource, reflect, translate};

#[test]
fn deep_nesting_is_refused() {
    let deep = format!("{}1.0{}", "(".repeat(20_000), ")".repeat(20_000));
    let frag = format!("void main() {{ float x = {deep}; gl_FragColor = vec4(x); }}\n");
    let vert = "void main() { gl_Position = vec4(0.0); }\n";
    let src = ShaderSource {
        name: "deep",
        vertex: vert,
        fragment: &frag,
    };
    let none = |_: &str| None;
    assert!(matches!(
        translate(&src, &BTreeMap::new(), &none),
        Err(ShaderError::Syntax { .. })
    ));
    assert!(matches!(
        reflect(&src, &none),
        Err(ShaderError::Syntax { .. })
    ));
}

#[test]
fn normal_nesting_is_fine() {
    let frag = "void main() { float x = ((((1.0)))); gl_FragColor = vec4(x); }\n";
    let vert = "void main() { gl_Position = vec4(0.0); }\n";
    let src = ShaderSource {
        name: "ok",
        vertex: vert,
        fragment: frag,
    };
    assert!(translate(&src, &BTreeMap::new(), &|_: &str| None).is_ok());
}

#[test]
fn mixed_brackets_cannot_bypass_the_limit() {
    // Each `]` would undo a naive bracket count while the parens still nest.
    let deep = format!("{}1.0{}", "(]".repeat(20_000), ")".repeat(20_000));
    let frag = format!("void main() {{ float x = {deep}; gl_FragColor = vec4(x); }}\n");
    let vert = "void main() { gl_Position = vec4(0.0); }\n";
    let src = ShaderSource {
        name: "mixed",
        vertex: vert,
        fragment: &frag,
    };
    let none = |_: &str| None;
    // Either answer is fine; reaching here without a stack overflow is the test.
    let _ = translate(&src, &BTreeMap::new(), &none);
    let _ = reflect(&src, &none);
}

#[test]
fn many_statements_on_one_line_are_safe() {
    let line = "a.x = 1.0; ".repeat(50_000);
    let frag = format!("void main() {{ vec4 a = vec4(0.0); {line} gl_FragColor = a; }}\n");
    let vert = "void main() { gl_Position = vec4(0.0); }\n";
    let src = ShaderSource {
        name: "long",
        vertex: vert,
        fragment: &frag,
    };
    let _ = translate(&src, &BTreeMap::new(), &|_: &str| None);
}

fn run_body(body: &str) {
    let frag = format!(
        "float f(float v) {{ return v; }}\nvoid main() {{ {body} gl_FragColor = vec4(1.0); }}\n"
    );
    let vert = "void main() { gl_Position = vec4(0.0); }\n";
    let src = ShaderSource {
        name: "p",
        vertex: vert,
        fragment: &frag,
    };
    // Either answer is fine; returning without a stack overflow is the test.
    let _ = translate(&src, &BTreeMap::new(), &|_: &str| None);
    let _ = reflect(&src, &|_: &str| None);
}

#[test]
fn nested_calls_with_stray_brackets_are_safe() {
    run_body(&format!(
        "float x = {}1.0{};",
        "f(]".repeat(5000),
        ")".repeat(5000)
    ));
}

#[test]
fn nested_constructors_with_stray_brackets_are_safe() {
    run_body(&format!(
        "vec2 x; x = {}1.0{};",
        "vec2(]".repeat(5000),
        ")".repeat(5000)
    ));
}

#[test]
fn deep_negation_in_conditions_is_safe() {
    let frag = format!(
        "#if {}FOO\nuniform float g_X;\n#endif\nvoid main() {{ gl_FragColor = vec4(1.0); }}\n",
        "!".repeat(100_000)
    );
    let vert = "void main() { gl_Position = vec4(0.0); }\n";
    let src = ShaderSource {
        name: "neg",
        vertex: vert,
        fragment: &frag,
    };
    let _ = reflect(&src, &|_: &str| None);
}
