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
