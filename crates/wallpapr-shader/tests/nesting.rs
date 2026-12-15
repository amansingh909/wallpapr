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
