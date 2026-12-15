use std::collections::BTreeSet;

use wallpapr_formats::material::{EffectData, MaterialData, ModelData};
use wallpapr_formats::scene::{ObjectKind, Scene};
use wallpapr_formats::{Project, Vfs};
use wallpapr_testdata::{PHASE1, assets, require, wallpaper};

fn open(name: &str) -> Option<(Project, Vfs)> {
    let project = Project::load(&wallpaper(name)?).unwrap();
    let vfs = Vfs::new(&project, Some(assets()?)).unwrap();
    Some((project, vfs))
}

#[test]
fn gtr_scene_shape() {
    let (project, vfs) = require!(open("gtr"));
    let scene = Scene::parse(&vfs.read(&project.file).unwrap()).unwrap();
    assert_eq!(scene.objects.len(), 8);
    let count = |f: fn(&ObjectKind) -> bool| scene.objects.iter().filter(|o| f(&o.kind)).count();
    assert_eq!(count(|k| matches!(k, ObjectKind::Image(_))), 1);
    assert_eq!(count(|k| matches!(k, ObjectKind::Particle(_))), 6);
    assert_eq!(count(|k| matches!(k, ObjectKind::Sound(_))), 1);
    let ortho = scene.general.orthogonal_projection;
    assert_eq!((ortho.width, ortho.height), (2560.0, 1080.0));
    let image = scene
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Image(i) => Some(i),
            _ => None,
        })
        .unwrap();
    let files: Vec<&str> = image.effects.iter().map(|e| e.file.as_str()).collect();
    assert_eq!(
        files,
        [
            "effects/waterripple/effect.json",
            "effects/shake/effect.json",
            "effects/blur/effect.json"
        ]
    );
    assert!(scene.objects.iter().all(|o| o.raw.is_object()));
}

fn material_shaders(vfs: &Vfs, path: &str, out: &mut BTreeSet<String>) {
    let mat =
        MaterialData::parse(&vfs.read(path).unwrap()).unwrap_or_else(|e| panic!("{path}: {e}"));
    for pass in mat.passes {
        out.insert(pass.shader);
    }
}

fn scene_shaders(name: &str) -> Option<BTreeSet<String>> {
    let (project, vfs) = open(name)?;
    let scene = Scene::parse(&vfs.read(&project.file).unwrap()).unwrap();
    let mut out = BTreeSet::new();
    for obj in &scene.objects {
        match &obj.kind {
            ObjectKind::Image(img) => {
                let model = ModelData::parse(&vfs.read(&img.model_path).unwrap()).unwrap();
                material_shaders(&vfs, &model.material, &mut out);
                for effect in &img.effects {
                    let data = EffectData::parse(&vfs.read(&effect.file).unwrap()).unwrap();
                    for pass in &data.passes {
                        if let Some(m) = &pass.material {
                            material_shaders(&vfs, m, &mut out);
                        }
                    }
                }
            }
            ObjectKind::Particle(p) => {
                let path = p.particle_path.as_deref().expect("particle file");
                let json: serde_json::Value =
                    serde_json::from_slice(&vfs.read(path).unwrap()).unwrap();
                material_shaders(&vfs, json["material"].as_str().unwrap(), &mut out);
            }
            _ => {}
        }
    }
    Some(out)
}

#[test]
fn phase1_shader_names() {
    require!(assets());
    let expected: [(&str, &[&str]); 5] = [
        (
            "gtr",
            &[
                "genericimage2",
                "genericparticle",
                "effects/waterripple",
                "effects/shake",
                "effects/blur_downsample4",
                "effects/blur_gaussian",
                "effects/blur_combine",
            ],
        ),
        ("itachi_old", &["genericimage2", "genericparticle"]),
        ("beach", &["genericimage", "flowimage", "swayimage"]),
        ("deep_space", &["genericimage", "flowimage"]),
        ("eagleflag", &["flag"]),
    ];
    assert_eq!(expected.map(|e| e.0), PHASE1);
    for (name, shaders) in expected {
        let got = require!(scene_shaders(name));
        let want: BTreeSet<String> = shaders.iter().map(|s| s.to_string()).collect();
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn user_shader_values_parse() {
    let m = MaterialData::parse(
        br#"{"passes":[{"shader":"flag","usershadervalues":{"flagcolor1":"color2"}}]}"#,
    )
    .unwrap();
    assert_eq!(
        m.passes[0]
            .usershadervalues
            .get("flagcolor1")
            .map(String::as_str),
        Some("color2")
    );
}
