//! What a scene uses, found without loading it: which user options its
//! drawn objects read, and its particle effects by name.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

use crate::error::FormatError;
use crate::project::Project;
use crate::value::parse_user_binding;

/// The options a scene reads and the names of its particle effects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SceneReads {
    /// User option keys read by the scene's settings or its drawn objects.
    pub keys: BTreeSet<String>,
    /// Particle effect names, each once, in scene order.
    pub effects: Vec<String>,
}

/// A particle effect's name as people see it: the object's name, else its
/// particle file's name without folder or extension.
pub fn effect_name(name: &str, particle_file: Option<&str>) -> String {
    let name = name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    particle_file
        .and_then(|f| Path::new(f).file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Particles".to_string())
}

/// Every user option key bound anywhere inside `v`.
fn collect(v: &Value, keys: &mut BTreeSet<String>) {
    match v {
        Value::Object(map) => {
            for (k, inner) in map {
                if k == "user"
                    && let Some(b) = parse_user_binding(inner)
                {
                    keys.insert(b.name);
                } else if k == "usershadervalues"
                    && let Some(bound) = inner.as_object()
                {
                    // Material passes map option keys to shader inputs.
                    keys.extend(bound.keys().cloned());
                } else {
                    collect(inner, keys);
                }
            }
        }
        Value::Array(list) => list.iter().for_each(|i| collect(i, keys)),
        _ => {}
    }
}

/// What `scene` (a parsed scene file) reads. Objects Wallpapr does not draw
/// (text and sound) do not count, so options that only drive them are not
/// counted as read.
pub fn scene_reads(scene: &Value) -> SceneReads {
    let mut out = SceneReads::default();
    if let Some(g) = scene.get("general") {
        collect(g, &mut out.keys);
    }
    let objects = scene.get("objects").and_then(|o| o.as_array());
    for obj in objects.into_iter().flatten() {
        let has = |k: &str| obj.get(k).is_some_and(|v| !v.is_null());
        let drawn = has("image") || has("particle") || has("model");
        if !drawn && (has("text") || has("sound")) {
            continue;
        }
        collect(obj, &mut out.keys);
        if has("particle") {
            let name = effect_name(
                obj.get("name").and_then(|n| n.as_str()).unwrap_or(""),
                obj.get("particle").and_then(|p| p.as_str()),
            );
            if !out.effects.contains(&name) {
                out.effects.push(name);
            }
        }
    }
    out
}

/// The project's scene file: the loose file in its folder when there is
/// one, else the entry from each package in the folder, `scene.pkg` first.
/// Only that file is read, never a whole package.
pub fn read_scene_file(project: &Project) -> Result<Vec<u8>, FormatError> {
    let dir = &project.dir;
    let loose = dir.join(&project.file);
    if loose.is_file() {
        return std::fs::read(&loose).map_err(|e| FormatError::io(loose.display().to_string(), e));
    }
    let mut pkgs: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| FormatError::io(dir.display().to_string(), e))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("pkg"))
        })
        .collect();
    pkgs.sort_by_key(|p| (p.file_name().is_none_or(|n| n != "scene.pkg"), p.clone()));
    for p in pkgs {
        if let Some(data) = crate::pkg::read_entry(&p, &project.file)? {
            return Ok(data);
        }
    }
    Err(FormatError::io(
        loose.display().to_string(),
        std::io::Error::from(std::io::ErrorKind::NotFound),
    ))
}

/// The most JSON files read per wallpaper besides its scene file.
const MAX_JSON_FILES: usize = 400;
/// The largest JSON file read.
const MAX_JSON_BYTES: u64 = 512 * 1024;
/// How deep loose folders are searched.
const MAX_DEPTH: usize = 6;

fn loose_json(dir: &Path, depth: usize, skip: &[std::path::PathBuf], out: &mut Vec<Vec<u8>>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<std::path::PathBuf> = rd.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if out.len() >= MAX_JSON_FILES {
            return;
        }
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() {
            loose_json(&p, depth + 1, skip, out);
        } else if meta.is_file()
            && meta.len() <= MAX_JSON_BYTES
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            && !skip.contains(&p)
            && let Ok(bytes) = std::fs::read(&p)
        {
            out.push(bytes);
        }
    }
}

/// What a wallpaper reads: its scene file's objects (see [`scene_reads`])
/// plus every option bound in its other JSON files (materials, models,
/// effects and particles), loose or packed. Packages are read entry by
/// entry, small JSON entries only, never whole.
pub fn wallpaper_reads(project: &Project) -> Result<SceneReads, FormatError> {
    let scene: Value = serde_json::from_slice(&read_scene_file(project)?)
        .map_err(|e| FormatError::corrupt(project.file.clone(), e.to_string()))?;
    let mut out = scene_reads(&scene);
    let dir = &project.dir;
    let mut files = Vec::new();
    let skip = [dir.join("project.json"), dir.join(&project.file)];
    loose_json(dir, 0, &skip, &mut files);
    let scene_name = crate::util::normalize_path(&project.file).to_ascii_lowercase();
    let pkgs = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("pkg"))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    for pkg in pkgs {
        let Ok(names) = crate::pkg::entry_names(&pkg) else {
            continue;
        };
        for (name, size) in names {
            if files.len() >= MAX_JSON_FILES {
                break;
            }
            let lower = name.to_ascii_lowercase();
            if size <= MAX_JSON_BYTES
                && lower.ends_with(".json")
                && lower != scene_name
                && let Ok(Some(bytes)) = crate::pkg::read_entry(&pkg, &name)
            {
                files.push(bytes);
            }
        }
    }
    for bytes in files {
        if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
            collect(&v, &mut out.keys);
        }
    }
    Ok(out)
}
