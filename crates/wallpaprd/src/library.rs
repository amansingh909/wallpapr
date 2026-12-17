//! The wallpapers in the library folders.

use std::path::{Path, PathBuf};

use wallpapr_formats::reads::{SceneReads, wallpaper_reads};
use wallpapr_formats::{Project, PropertyType, UserPropValue, UserProperties, WallpaperKind};
use wallpapr_ipc::{LibraryEntry, OptionChoice, OptionInfo, OptionKind};

/// An option label as plain words: HTML tags and entities removed, and
/// Wallpaper Engine's own label keys (`ui_browse_properties_scheme_color`)
/// turned into a phrase ("Scheme color").
pub fn display_label(raw: &str) -> String {
    let mut text = String::new();
    let mut rest = raw;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        match rest[start..].find('>') {
            Some(end) => {
                let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
                if tag.starts_with("br") {
                    text.push(' ');
                }
                rest = &rest[start + end + 1..];
            }
            None => {
                rest = &rest[start..];
                break;
            }
        }
    }
    text.push_str(rest);
    let text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    let trimmed = text.trim();
    let key = ["ui_browse_properties_", "ui_editor_properties_", "ui_"]
        .iter()
        .find_map(|p| trimmed.strip_prefix(p))
        .filter(|k| !k.contains(char::is_whitespace));
    let words = match key {
        Some(k) => k.replace('_', " ").to_lowercase(),
        None => trimmed.to_string(),
    };
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) if key.is_some() => first.to_uppercase().chain(chars).collect(),
        _ => words,
    }
}

/// Rounds away float noise so values compare and print cleanly.
pub(crate) fn tidy(x: f64, places: i32) -> f64 {
    let m = 10f64.powi(places);
    (x * m).round() / m
}

/// A color as Wallpaper Engine writes it: "r g b", each 0 to 1.
pub(crate) fn color_text(c: [f64; 3]) -> String {
    c.iter()
        .map(|v| format!("{}", tidy(v.clamp(0.0, 1.0), 4)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// An option's creator value as JSON: a bool, a number, or text.
pub(crate) fn default_json(kind: &PropertyType, v: &UserPropValue) -> serde_json::Value {
    use serde_json::json;
    match kind {
        PropertyType::Bool => json!(v.as_bool()),
        PropertyType::Slider => json!(tidy(v.as_f32() as f64, 6)),
        PropertyType::Color => {
            let c = v.as_vec3();
            json!(color_text([c.x as f64, c.y as f64, c.z as f64]))
        }
        PropertyType::Combo | PropertyType::Text | PropertyType::TextInput => json!(v.as_string()),
        _ => serde_json::Value::Null,
    }
}

/// A wallpaper's options in the creator's order. Options are `shown` when
/// something Wallpapr draws reads them; headings and text when a shown
/// option follows them before the next heading.
pub fn option_infos(props: &UserProperties, reads: &SceneReads) -> Vec<OptionInfo> {
    let mut defs: Vec<_> = props.defs.values().collect();
    defs.sort_by(|a, b| (a.order, &a.key).cmp(&(b.order, &b.key)));
    let mut out: Vec<OptionInfo> = defs
        .iter()
        .map(|d| {
            let kind = match d.kind {
                PropertyType::Bool => OptionKind::Switch,
                PropertyType::Slider => OptionKind::Slider,
                PropertyType::Color => OptionKind::Color,
                PropertyType::Combo => OptionKind::Choice,
                PropertyType::TextInput => OptionKind::TextEntry,
                PropertyType::Text => OptionKind::Label,
                PropertyType::Group => OptionKind::Group,
                PropertyType::File | PropertyType::Unknown(_) => OptionKind::Unsupported,
            };
            let mut label = display_label(&d.text);
            if kind == OptionKind::Unsupported {
                label = format!("{label} (not supported yet)");
            }
            OptionInfo {
                key: d.key.clone(),
                kind,
                label,
                default: default_json(&d.kind, &d.default_value),
                min: d.min,
                max: d.max,
                step: d.step,
                choices: d
                    .choices
                    .iter()
                    .map(|c| OptionChoice {
                        label: display_label(&c.label),
                        value: c.value.clone(),
                    })
                    .collect(),
                condition: d.condition.clone(),
                shown: !matches!(kind, OptionKind::Label | OptionKind::Group)
                    && reads.keys.contains(&d.key),
            }
        })
        .collect();
    for i in 0..out.len() {
        if matches!(out[i].kind, OptionKind::Label | OptionKind::Group) {
            let shown = out[i + 1..]
                .iter()
                .take_while(|o| o.kind != OptionKind::Group)
                .any(|o| o.shown && o.kind != OptionKind::Label);
            out[i].shown = shown;
        }
    }
    out
}

/// What a wallpaper reads; nothing when its scene file cannot be read.
fn reads_of(p: &Project) -> SceneReads {
    match wallpaper_reads(p) {
        Ok(reads) => reads,
        Err(e) => {
            tracing::debug!("{}: options not listed: {e}", p.dir.display());
            SceneReads::default()
        }
    }
}

/// One wallpaper's entry; `details` also reads its options and effects.
fn entry(dir: &Path, details: bool) -> LibraryEntry {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    match Project::load(dir) {
        Ok(p) => {
            let (kind, reason) = match &p.kind {
                WallpaperKind::Scene => ("scene".to_string(), None),
                WallpaperKind::Video => (
                    "video".to_string(),
                    Some("video wallpapers are not supported yet".to_string()),
                ),
                WallpaperKind::Web => (
                    "web".to_string(),
                    Some("web wallpapers are not supported yet".to_string()),
                ),
                WallpaperKind::Application => (
                    "application".to_string(),
                    Some("application wallpapers are Windows programs and cannot play".to_string()),
                ),
                WallpaperKind::Other(t) => {
                    (t.clone(), Some(format!("unknown wallpaper type: {t}")))
                }
            };
            let preview = p.preview.as_deref().and_then(|f| inside(dir, f));
            let (options, effects) = if details && p.kind == WallpaperKind::Scene {
                let reads = reads_of(&p);
                (option_infos(&p.properties, &reads), reads.effects)
            } else {
                (Vec::new(), Vec::new())
            };
            LibraryEntry {
                path: dir.to_path_buf(),
                name,
                title: p.title.clone(),
                kind,
                playable: reason.is_none(),
                reason,
                preview,
                screens: Vec::new(),
                own: Default::default(),
                options,
                effects,
                presets: Vec::new(),
            }
        }
        Err(e) => LibraryEntry {
            path: dir.to_path_buf(),
            title: name.clone(),
            name,
            kind: "unknown".to_string(),
            playable: false,
            reason: Some(format!("cannot read project.json: {e}")),
            preview: None,
            screens: Vec::new(),
            own: Default::default(),
            options: Vec::new(),
            effects: Vec::new(),
            presets: Vec::new(),
        },
    }
}

/// The library folders: the configured ones, `<data home>/wallpapr/library`,
/// then `found` (see [`steam_folders`]), each once.
pub fn library_folders(
    configured: &[PathBuf],
    data_home: &Path,
    data_dirs: &[PathBuf],
    found: &[PathBuf],
) -> Vec<PathBuf> {
    // Compared by where they really are, so a folder reached through a
    // link (Steam's ~/.steam/steam, say) is not scanned twice.
    let real = |p: &PathBuf| p.canonicalize().unwrap_or_else(|_| p.clone());
    let mut out = configured.to_vec();
    let mut seen: Vec<PathBuf> = out.iter().map(real).collect();
    // Then the person's own library and the scenes that come with Wallpapr:
    // installed for this person first, then for everyone.
    let own: Vec<PathBuf> = [data_home.join("wallpapr/library")]
        .into_iter()
        .chain(
            std::iter::once(data_home)
                .chain(data_dirs.iter().map(PathBuf::as_path))
                .map(|d| d.join("wallpapr/scenes")),
        )
        .collect();
    for f in own.iter().chain(found) {
        let r = real(f);
        if !seen.contains(&r) {
            seen.push(r);
            out.push(f.clone());
        }
    }
    out
}

/// Wallpaper Engine's folders that hold wallpapers, where they exist: the
/// Steam Workshop downloads in each usual Steam install, then the sample
/// projects beside `assets`. Each folder once, even when Steam's folders
/// are links to one another.
pub fn steam_folders(home: &Path, assets: Option<&Path>) -> Vec<PathBuf> {
    const WORKSHOP: [&str; 3] = [
        ".steam/steam/steamapps/workshop/content/431960",
        ".local/share/Steam/steamapps/workshop/content/431960",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/workshop/content/431960",
    ];
    let samples = assets
        .and_then(Path::parent)
        .map(|we| we.join("projects/defaultprojects"));
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in WORKSHOP.iter().map(|p| home.join(p)).chain(samples) {
        if let Ok(real) = dir.canonicalize()
            && real.is_dir()
            && !out.contains(&real)
        {
            out.push(real);
        }
    }
    out
}

/// Every folder with a `project.json`: each library folder itself and its
/// direct subfolders, with their options and effects.
pub fn scan(folders: &[PathBuf]) -> Vec<LibraryEntry> {
    scan_with(folders, true)
}

/// Like [`scan`] without reading options and effects: for finding a
/// wallpaper, not for listing it.
pub fn scan_light(folders: &[PathBuf]) -> Vec<LibraryEntry> {
    scan_with(folders, false)
}

fn scan_with(folders: &[PathBuf], details: bool) -> Vec<LibraryEntry> {
    let mut out: Vec<LibraryEntry> = Vec::new();
    // Scenes that come with Wallpapr, by folder name: a copy installed for
    // this person hides the one installed for everyone.
    let mut bundled: std::collections::HashSet<std::ffi::OsString> = Default::default();
    for folder in folders {
        let scenes_folder = folder.ends_with("wallpapr/scenes");
        if folder.join("project.json").is_file() {
            out.push(entry(folder, details));
        }
        let Ok(dir) = std::fs::read_dir(folder) else {
            continue;
        };
        let mut subs: Vec<PathBuf> = dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("project.json").is_file())
            .collect();
        subs.sort();
        for s in subs {
            if scenes_folder
                && let Some(name) = s.file_name()
                && !bundled.insert(name.to_os_string())
            {
                continue;
            }
            if !out.iter().any(|e| e.path == s) {
                out.push(entry(&s, details));
            }
        }
    }
    out
}

fn playable(e: &LibraryEntry) -> Result<PathBuf, String> {
    if e.playable {
        Ok(e.path.clone())
    } else {
        Err(format!(
            "{}: {}",
            e.title,
            e.reason.as_deref().unwrap_or("cannot play")
        ))
    }
}

/// Finds the wallpaper a query names: an absolute folder path, a folder
/// name or title (ignoring case), or a unique part of a title.
pub fn resolve(query: &str, entries: &[LibraryEntry]) -> Result<PathBuf, String> {
    let q = query.trim();
    let as_path = Path::new(q);
    if as_path.is_absolute() {
        if !as_path.join("project.json").is_file() {
            return Err(format!("{q} is not a wallpaper folder (no project.json)"));
        }
        return playable(&entry(as_path, false));
    }
    let lower = q.to_lowercase();
    let exact: Vec<&LibraryEntry> = entries
        .iter()
        .filter(|e| e.name.to_lowercase() == lower || e.title.to_lowercase() == lower)
        .collect();
    let found = if exact.is_empty() {
        entries
            .iter()
            .filter(|e| {
                e.title.to_lowercase().contains(&lower) || e.name.to_lowercase().contains(&lower)
            })
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [] => Err(format!("no wallpaper called \"{q}\" in the library")),
        [one] => playable(one),
        many => {
            let names: Vec<String> = many
                .iter()
                .take(5)
                .map(|e| format!("{} ({})", e.title, e.name))
                .collect();
            Err(format!(
                "\"{q}\" matches {} wallpapers: {}",
                many.len(),
                names.join(", ")
            ))
        }
    }
}

/// `rel` under `dir`, when it names a file that really is inside `dir`:
/// no absolute paths, no `..`, and no links that lead out. Wallpaper folders
/// come from the internet, and the app opens what this returns.
fn inside(dir: &Path, rel: &str) -> Option<PathBuf> {
    use std::path::Component;
    let rel = Path::new(rel);
    if !rel
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return None;
    }
    let path = dir.join(rel);
    let real = path.canonicalize().ok()?;
    let root = dir.canonicalize().ok()?;
    (real.starts_with(&root) && real.is_file()).then_some(path)
}
