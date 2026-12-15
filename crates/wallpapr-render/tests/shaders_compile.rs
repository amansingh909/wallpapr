//! Every material pass the test scenes use translates and links.

use std::collections::{BTreeMap, HashMap};

use wallpapr_formats::material::{EffectData, MaterialData, MaterialPass, ModelData};
use wallpapr_formats::particle::ParticleDef;
use wallpapr_formats::scene::{ObjectKind, Scene};
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::Program;
use wallpapr_render::material::{build_combos, load_shader_source};
use wallpapr_shader::{ShaderSource, reflect, translate};
use wallpapr_testdata::{PHASE1, PHASE2, assets, require, wallpaper};

/// One pass to compile: the material pass and the combo maps layered on top.
struct Job {
    what: String,
    pass: MaterialPass,
    extra_combos: Vec<HashMap<String, i32>>,
    extra_textures: Vec<Option<String>>,
}

fn jobs(name: &str) -> Option<(Vfs, Vec<Job>)> {
    let project = Project::load(&wallpaper(name)?).ok()?;
    let vfs = Vfs::new(&project, Some(assets()?)).ok()?;
    let scene = Scene::parse(&vfs.read(&project.file).ok()?).ok()?;
    let mut out = Vec::new();
    let push_material = |out: &mut Vec<Job>,
                         what: String,
                         path: &str,
                         combos: Vec<HashMap<String, i32>>,
                         textures: Vec<Option<String>>| {
        match vfs
            .read(path)
            .ok()
            .and_then(|b| MaterialData::parse(&b).ok())
        {
            Some(mat) => {
                for (i, pass) in mat.passes.into_iter().enumerate() {
                    out.push(Job {
                        what: format!("{what} pass {i}"),
                        pass,
                        extra_combos: combos.clone(),
                        extra_textures: textures.clone(),
                    });
                }
            }
            None => println!("  {name}: cannot read material {path}"),
        }
    };
    for obj in &scene.objects {
        match &obj.kind {
            ObjectKind::Image(img) => {
                let Some(model) = vfs
                    .read(&img.model_path)
                    .ok()
                    .and_then(|b| ModelData::parse(&b).ok())
                else {
                    continue;
                };
                push_material(
                    &mut out,
                    format!("{} image", obj.name),
                    &model.material,
                    vec![],
                    img.instance_textures.clone(),
                );
                for (ei, effect) in img.effects.iter().enumerate() {
                    let Some(data) = vfs
                        .read(&effect.file)
                        .ok()
                        .and_then(|b| EffectData::parse(&b).ok())
                    else {
                        continue;
                    };
                    for (pi, pass) in data.passes.iter().enumerate() {
                        let Some(m) = &pass.material else { continue };
                        let mut combos = vec![pass.combos.clone()];
                        let mut textures = pass.textures.clone();
                        if let Some(ov) = effect.passes.get(pi) {
                            combos.push(ov.combos.clone());
                            for (i, t) in ov.textures.iter().enumerate() {
                                if t.is_some() {
                                    if textures.len() <= i {
                                        textures.resize(i + 1, None);
                                    }
                                    textures[i] = t.clone();
                                }
                            }
                        }
                        push_material(
                            &mut out,
                            format!("{} effect {ei} {}", obj.name, effect.file),
                            m,
                            combos,
                            textures,
                        );
                    }
                }
            }
            ObjectKind::Particle(p) => {
                let Some(path) = &p.particle_path else {
                    continue;
                };
                let Some(def) = vfs
                    .read(path)
                    .ok()
                    .and_then(|b| ParticleDef::parse(&b).ok())
                else {
                    continue;
                };
                push_material(
                    &mut out,
                    format!("{} particle", obj.name),
                    &def.material,
                    vec![],
                    vec![],
                );
            }
            _ => {}
        }
    }
    Some((vfs, out))
}

fn compile(gl: &HeadlessGl, vfs: &Vfs, job: &Job) -> Result<(), String> {
    let (vert, frag) = load_shader_source(vfs, &job.pass.shader).map_err(|e| e.to_string())?;
    let src = ShaderSource {
        name: &job.pass.shader,
        vertex: &vert,
        fragment: &frag,
    };
    let include = |n: &str| vfs.read_string(&format!("shaders/{n}")).ok();
    let refl = reflect(&src, &include).map_err(|e| e.to_string())?;
    let layers: Vec<&HashMap<String, i32>> = job.extra_combos.iter().collect();
    let bound = |slot: u32| {
        let s = slot as usize;
        job.extra_textures.get(s).is_some_and(Option::is_some)
            || job.pass.textures.get(s).is_some_and(Option::is_some)
    };
    let combos: BTreeMap<String, i32> = build_combos(&refl, &job.pass.combos, &layers, &bound);
    let (v, f) = translate(&src, &combos, &include).map_err(|e| e.to_string())?;
    let program = Program::new(gl.gl(), &v, &f)?;
    program.destroy(gl.gl());
    Ok(())
}

#[test]
fn shaders_compile() {
    require!(assets());
    let gl = match HeadlessGl::new(None) {
        Ok(g) => g,
        Err(e) => {
            println!("skipped: no GL context ({e})");
            return;
        }
    };
    let mut failures = Vec::new();
    let mut total = 0;
    for name in PHASE1 {
        let (vfs, jobs) = require!(jobs(name));
        for job in &jobs {
            total += 1;
            if let Err(e) = compile(&gl, &vfs, job) {
                failures.push(format!(
                    "{name} {} ({}): {}",
                    job.what,
                    job.pass.shader,
                    e.lines().take(4).collect::<Vec<_>>().join(" | ")
                ));
            }
        }
    }
    println!("phase 1: {total} passes, {} failed", failures.len());
    for name in PHASE2 {
        let Some((vfs, jobs)) = jobs(name) else {
            continue;
        };
        let failed: Vec<String> = jobs
            .iter()
            .filter_map(|j| {
                compile(&gl, &vfs, j).err().map(|e| {
                    format!(
                        "{} ({}): {}",
                        j.what,
                        j.pass.shader,
                        e.lines().next().unwrap_or("")
                    )
                })
            })
            .collect();
        println!(
            "phase 2 {name}: {} passes, {} failed",
            jobs.len(),
            failed.len()
        );
        for f in failed {
            println!("    {f}");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
