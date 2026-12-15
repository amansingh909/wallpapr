use std::collections::BTreeMap;

use wallpapr_formats::material::MaterialData;
use wallpapr_formats::{Project, Vfs};
use wallpapr_shader::{ShaderError, ShaderSource, reflect, translate};
use wallpapr_testdata::{PHASE1, assets, require, wallpaper};

const VERT: &str =
    "attribute vec3 a_Position;\nvoid main() { gl_Position = vec4(a_Position, 1.0); }\n";

#[test]
fn missing_include_is_error() {
    let frag = "#include \"nope.h\"\nvoid main() { gl_FragColor = vec4(1.0); }\n";
    let src = ShaderSource {
        name: "t",
        vertex: VERT,
        fragment: frag,
    };
    let none = |_: &str| None;
    assert!(
        matches!(translate(&src, &BTreeMap::new(), &none), Err(ShaderError::MissingInclude(n)) if n == "nope.h")
    );
    assert!(matches!(reflect(&src, &none), Err(ShaderError::MissingInclude(n)) if n == "nope.h"));
}

#[test]
fn includes_come_from_the_resolver() {
    let frag = "#include \"common.h\"\nvoid main() { gl_FragColor = vec4(HALF); }\n";
    let src = ShaderSource {
        name: "t",
        vertex: VERT,
        fragment: frag,
    };
    let inc = |n: &str| (n == "common.h").then(|| "#define HALF 0.5\n".to_string());
    let (v, f) = translate(&src, &BTreeMap::new(), &inc).unwrap();
    assert!(v.starts_with("#version 300 es"));
    assert!(f.starts_with("#version 300 es"));
    assert!(f.contains("#define HALF 0.5"));
    assert!(f.contains("precision highp float;"));
}

#[test]
fn reflection_reads_uniforms_textures_and_combos() {
    let frag = r#"
// [COMBO] {"material":"ui_editor_properties_mask","combo":"MASK","type":"options","default":0}
// [COMBO] {"material":"x","combo":"MODE","type":"options","default":2}
uniform sampler2D g_Texture0; // {"material":"framebuffer","label":"ui_editor_properties_framebuffer","hidden":true}
uniform sampler2D g_Texture1; // {"combo":"MASK","default":"util/white","material":"mask"}
uniform float g_Speed; // {"material":"speed","default":2.5}
uniform vec2 g_Dir; // {"material":"direction","default":"1 0.5"}
uniform float g_Arr[4];
void main() { gl_FragColor = texture2D(g_Texture1, vec2(g_Speed) * g_Dir); }
"#;
    let src = ShaderSource {
        name: "t",
        vertex: VERT,
        fragment: frag,
    };
    let r = reflect(&src, &|_: &str| None).unwrap();
    assert_eq!(r.combo_defaults.get("MASK"), Some(&0));
    assert_eq!(r.combo_defaults.get("MODE"), Some(&2));
    let t1 = r.textures.iter().find(|t| t.index == 1).unwrap();
    assert_eq!(t1.combo.as_deref(), Some("MASK"));
    assert_eq!(t1.default.as_deref(), Some("util/white"));
    assert!(
        r.textures
            .iter()
            .any(|t| t.index == 0 && t.default.is_none())
    );
    let speed = r.uniforms.iter().find(|u| u.name == "g_Speed").unwrap();
    assert_eq!(speed.glsl_type, "float");
    assert_eq!(speed.material_key.as_deref(), Some("speed"));
    assert_eq!(speed.default, Some(vec![2.5]));
    let dir = r.uniforms.iter().find(|u| u.name == "g_Dir").unwrap();
    assert_eq!(dir.default, Some(vec![1.0, 0.5]));
    let arr = r.uniforms.iter().find(|u| u.name == "g_Arr").unwrap();
    assert_eq!(arr.array_len, Some(4));
}

fn shader_names(name: &str, vfs: &Vfs) -> Vec<String> {
    // Every material in the wallpaper, plus the effect pass materials it uses.
    let mut out = std::collections::BTreeSet::new();
    let dir = wallpaper(name).unwrap();
    let mut mats: Vec<String> = Vec::new();
    for entry in walk(&dir) {
        if entry.starts_with("materials/") && entry.ends_with(".json") {
            mats.push(entry);
        }
    }
    if let Ok(pkg) = wallpapr_formats::PkgArchive::open(&dir.join("scene.pkg")) {
        mats.extend(
            pkg.names()
                .filter(|n| n.starts_with("materials/") && n.ends_with(".json"))
                .map(String::from),
        );
    }
    for m in mats {
        if let Ok(mat) = MaterialData::parse(&vfs.read(&m).unwrap()) {
            for p in mat.passes {
                out.insert(p.shader);
            }
        }
    }
    out.into_iter().collect()
}

fn walk(dir: &std::path::Path) -> Vec<String> {
    fn go(base: &std::path::Path, d: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                go(base, &p, out);
            } else {
                out.push(
                    p.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut out = Vec::new();
    go(dir, dir, &mut out);
    out
}

#[test]
fn phase1_shaders_translate() {
    let assets_dir = require!(assets());
    let mut count = 0;
    for name in PHASE1 {
        let project = Project::load(&require!(wallpaper(name))).unwrap();
        let vfs = Vfs::new(&project, Some(assets_dir.clone())).unwrap();
        let mut names = shader_names(name, &vfs);
        // Effect pass shaders live with the effects in the assets folder.
        if name == "gtr" {
            names.extend(
                [
                    "effects/waterripple",
                    "effects/shake",
                    "effects/blur_downsample4",
                    "effects/blur_gaussian",
                    "effects/blur_combine",
                ]
                .map(String::from),
            );
        }
        for shader in names {
            let vert = vfs.read_string(&format!("shaders/{shader}.vert")).unwrap();
            let frag = vfs.read_string(&format!("shaders/{shader}.frag")).unwrap();
            let src = ShaderSource {
                name: &shader,
                vertex: &vert,
                fragment: &frag,
            };
            let include = |n: &str| vfs.read_string(&format!("shaders/{n}")).ok();
            let refl = reflect(&src, &include).unwrap_or_else(|e| panic!("{name} {shader}: {e}"));
            let combos: BTreeMap<String, i32> = refl.combo_defaults.clone();
            let (v, f) = translate(&src, &combos, &include)
                .unwrap_or_else(|e| panic!("{name} {shader}: {e}"));
            assert!(v.starts_with("#version 300 es") && f.starts_with("#version 300 es"));
            assert!(
                !v.contains("#include") && !f.contains("#include"),
                "{shader}"
            );
            count += 1;
        }
    }
    println!("{count} shaders translated");
}
