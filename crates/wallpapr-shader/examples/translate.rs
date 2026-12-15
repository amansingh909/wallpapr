//! Prints a shader's GLSL ES translation, for debugging the translator.
//! Usage: translate <shaders dir> <name> [vert|frag] [COMBO=value ...]

use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&args[1]);
    let name = &args[2];
    let stage = args.get(3).map(String::as_str).unwrap_or("frag");
    let read = |p: &str| std::fs::read_to_string(dir.join(p)).ok();
    let vert = read(&format!("{name}.vert")).expect("vertex shader");
    let frag = read(&format!("{name}.frag")).expect("fragment shader");
    let src = wallpapr_shader::ShaderSource {
        name,
        vertex: &vert,
        fragment: &frag,
    };
    let include = |n: &str| read(n);
    let refl = wallpapr_shader::reflect(&src, &include).expect("reflect");
    let mut combos: BTreeMap<String, i32> = refl.combo_defaults.clone();
    for kv in args.iter().skip(4) {
        if let Some((k, v)) = kv.split_once('=') {
            combos.insert(k.to_string(), v.parse().unwrap_or(0));
        }
    }
    let (v, f) = wallpapr_shader::translate(&src, &combos, &include).expect("translate");
    let text = if stage == "vert" { v } else { f };
    for (i, line) in text.lines().enumerate() {
        println!("{:4} {line}", i + 1);
    }
}
