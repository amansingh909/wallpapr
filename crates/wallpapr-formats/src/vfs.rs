// Ported from kabe crates/wpe-core/src/vfs.rs at d78c5a2 (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Finds a wallpaper's files across its folder, its packages, the wallpaper
//! it depends on and the Wallpaper Engine assets folder.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use crate::error::FormatError;
use crate::pkg::PkgArchive;
use crate::project::Project;
use crate::util::{normalize_path, strip_bom};

#[derive(Debug)]
enum Source {
    Dir(PathBuf),
    Pkg(PathBuf, PkgArchive),
}

impl Source {
    fn describe(&self) -> String {
        match self {
            Source::Dir(p) | Source::Pkg(p, _) => p.display().to_string(),
        }
    }
}

/// Layered lookup of a wallpaper's files. Order: the wallpaper folder's
/// loose files, each `.pkg` in it, the same two for the dependency
/// wallpaper, then the assets folder and `assets/zcompat`.
#[derive(Debug)]
pub struct Vfs {
    sources: Vec<Source>,
}

fn add_folder(sources: &mut Vec<Source>, dir: &Path) -> Result<(), FormatError> {
    sources.push(Source::Dir(dir.to_path_buf()));
    let mut pkgs: Vec<PathBuf> = std::fs::read_dir(dir)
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
    // scene.pkg first, the rest by name, so lookups are repeatable.
    pkgs.sort_by_key(|p| (p.file_name().is_none_or(|n| n != "scene.pkg"), p.clone()));
    for p in pkgs {
        let archive = PkgArchive::open(&p)?;
        sources.push(Source::Pkg(p, archive));
    }
    Ok(())
}

/// The folder of a dependency wallpaper: a sibling of `dir` named by a
/// plain folder name. Names with separators or `..` are refused so a
/// project file cannot point outside the wallpaper library.
fn dependency_dir(dir: &Path, dep: &str) -> Option<PathBuf> {
    let plain = !dep.is_empty()
        && dep != "."
        && dep != ".."
        && !dep.contains(['/', '\\', ':'])
        && Path::new(dep).components().count() == 1;
    if !plain {
        return None;
    }
    let cand = dir.parent()?.join(dep);
    cand.is_dir().then_some(cand)
}

impl Vfs {
    /// Builds the lookup for a project. `assets` is the Wallpaper Engine
    /// assets folder, if there is one.
    pub fn new(project: &Project, assets: Option<PathBuf>) -> Result<Vfs, FormatError> {
        let mut sources = Vec::new();
        add_folder(&mut sources, &project.dir)?;
        if let Some(dep) = &project.dependency {
            match dependency_dir(&project.dir, dep) {
                Some(d) => add_folder(&mut sources, &d)?,
                None => tracing::warn!(dependency = %dep, "dependency wallpaper folder not usable"),
            }
        }
        if let Some(a) = assets {
            let zcompat = a.join("zcompat");
            sources.push(Source::Dir(a));
            sources.push(Source::Dir(zcompat));
        }
        Ok(Vfs { sources })
    }

    /// Reads a file. Paths are normalized; each place is tried with the
    /// path as given, then lowercased.
    pub fn read(&self, path: &str) -> Result<Cow<'_, [u8]>, FormatError> {
        let norm = normalize_path(path);
        let safe = !norm.is_empty() && !norm.split('/').any(|c| c == "..");
        if safe {
            let lower = norm.to_ascii_lowercase();
            for src in &self.sources {
                match src {
                    Source::Dir(dir) => {
                        for cand in [&norm, &lower] {
                            let p = dir.join(cand);
                            if p.is_file() {
                                let bytes = std::fs::read(&p)
                                    .map_err(|e| FormatError::io(p.display().to_string(), e))?;
                                return Ok(Cow::Owned(bytes));
                            }
                        }
                    }
                    Source::Pkg(_, archive) => {
                        if let Some(b) = archive.get(&norm) {
                            return Ok(Cow::Borrowed(b));
                        }
                    }
                }
            }
        }
        Err(FormatError::Missing {
            path: norm,
            tried: self.sources.iter().map(Source::describe).collect(),
        })
    }

    /// Reads a text file, dropping a byte order mark.
    pub fn read_string(&self, path: &str) -> Result<String, FormatError> {
        let bytes = self.read(path)?;
        Ok(strip_bom(&String::from_utf8_lossy(&bytes)).to_string())
    }

    /// Whether [`Vfs::read`] would find the file.
    pub fn exists(&self, path: &str) -> bool {
        let norm = normalize_path(path);
        if norm.is_empty() || norm.split('/').any(|c| c == "..") {
            return false;
        }
        let lower = norm.to_ascii_lowercase();
        self.sources.iter().any(|src| match src {
            Source::Dir(dir) => dir.join(&norm).is_file() || dir.join(&lower).is_file(),
            Source::Pkg(_, a) => a.get(&norm).is_some(),
        })
    }
}
