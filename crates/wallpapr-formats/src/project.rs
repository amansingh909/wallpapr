// Ported from kabe crates/wpe-core/src/project.rs at d78c5a2 (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! A wallpaper folder's `project.json`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::error::FormatError;
use crate::props::UserProperties;
use crate::util::strip_bom;

/// What kind of wallpaper a project is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WallpaperKind {
    Scene,
    Video,
    Web,
    Application,
    /// Anything else, holding the lowercased type or file extension.
    Other(String),
}

/// Works out the wallpaper kind. The `type` field wins (any letter case);
/// without it, the main file's extension decides.
pub fn infer_kind(type_field: Option<&str>, file: &str) -> WallpaperKind {
    if let Some(t) = type_field.map(str::trim).filter(|t| !t.is_empty()) {
        return match t.to_ascii_lowercase().as_str() {
            "scene" => WallpaperKind::Scene,
            "video" => WallpaperKind::Video,
            "web" => WallpaperKind::Web,
            "application" => WallpaperKind::Application,
            other => WallpaperKind::Other(other.to_string()),
        };
    }
    let ext = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "json" | "pkg" => WallpaperKind::Scene,
        "html" | "htm" => WallpaperKind::Web,
        "mp4" | "webm" | "mkv" | "avi" | "mov" | "m4v" => WallpaperKind::Video,
        "exe" => WallpaperKind::Application,
        _ => WallpaperKind::Other(ext),
    }
}

/// A loaded `project.json`.
#[derive(Debug, Clone)]
pub struct Project {
    /// The wallpaper folder.
    pub dir: PathBuf,
    pub title: String,
    pub kind: WallpaperKind,
    /// The main file, from the `file` field (for scenes, the scene JSON).
    pub file: String,
    pub preview: Option<String>,
    /// The folder name of a wallpaper this one builds on, if any.
    pub dependency: Option<String>,
    pub properties: UserProperties,
}

impl Project {
    /// Reads `dir/project.json`. A missing `file` field is an error: the
    /// main file is never guessed.
    pub fn load(dir: &Path) -> Result<Project, FormatError> {
        let path = dir.join("project.json");
        let shown = path.display().to_string();
        let raw = std::fs::read(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => FormatError::Missing {
                path: "project.json".into(),
                tried: vec![dir.display().to_string()],
            },
            _ => FormatError::io(&shown, e),
        })?;
        let text = String::from_utf8_lossy(&raw);
        let json: Value =
            serde_json::from_str(strip_bom(&text)).map_err(|e| FormatError::json(&shown, e))?;
        let str_field = |k: &str| json.get(k).and_then(Value::as_str).map(str::to_string);
        let file = str_field("file")
            .filter(|f| !f.trim().is_empty())
            .ok_or_else(|| FormatError::corrupt(&shown, "no \"file\" field"))?;
        let kind = infer_kind(json.get("type").and_then(Value::as_str), &file);
        let title = str_field("title").unwrap_or_else(|| {
            dir.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        });
        Ok(Project {
            dir: dir.to_path_buf(),
            title,
            kind,
            file,
            preview: str_field("preview"),
            dependency: str_field("dependency").filter(|d| !d.trim().is_empty()),
            properties: UserProperties::from_project_json(&json),
        })
    }
}
