//! The wallpapers in the library folders.

use std::path::{Path, PathBuf};

use wallpapr_formats::{Project, WallpaperKind};
use wallpapr_ipc::LibraryEntry;

fn entry(dir: &Path) -> LibraryEntry {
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
                options: Vec::new(),
                effects: Vec::new(),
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
    found: &[PathBuf],
) -> Vec<PathBuf> {
    // Compared by where they really are, so a folder reached through a
    // link (Steam's ~/.steam/steam, say) is not scanned twice.
    let real = |p: &PathBuf| p.canonicalize().unwrap_or_else(|_| p.clone());
    let mut out = configured.to_vec();
    let mut seen: Vec<PathBuf> = out.iter().map(real).collect();
    let own = data_home.join("wallpapr/library");
    for f in std::iter::once(&own).chain(found) {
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
/// direct subfolders.
pub fn scan(folders: &[PathBuf]) -> Vec<LibraryEntry> {
    let mut out: Vec<LibraryEntry> = Vec::new();
    for folder in folders {
        if folder.join("project.json").is_file() {
            out.push(entry(folder));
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
            if !out.iter().any(|e| e.path == s) {
                out.push(entry(&s));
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
        return playable(&entry(as_path));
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
