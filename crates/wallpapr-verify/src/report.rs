//! The batch report: load and render many wallpapers and say what happened.

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;
use wallpapr_formats::{FormatError, Project, Vfs};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::Canvas;
use wallpapr_render::{LoadOptions, SceneRenderer};

use crate::compare;
use crate::frames::anima_frame;

#[derive(Debug, Serialize)]
pub struct Skip {
    pub what: String,
    pub reason: String,
}

/// One wallpaper's result.
#[derive(Debug, Serialize)]
pub struct Entry {
    pub name: String,
    /// `ok`, `skipped-pieces`, `missing` or `failed`.
    pub status: &'static str,
    pub skipped: Vec<Skip>,
    /// Paths that were not found, for `missing`.
    pub missing: Vec<String>,
    pub error: Option<String>,
    pub near_black: bool,
    pub load_ms: f64,
    pub render_ms: f64,
    pub ssim: Option<f32>,
    pub mad: Option<f32>,
    pub reference: Option<String>,
}

fn missing_paths(e: &anyhow::Error) -> Vec<String> {
    e.chain()
        .filter_map(|c| c.downcast_ref::<FormatError>())
        .filter_map(|f| match f {
            FormatError::Missing { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect()
}

/// Mean luma below 8 of 255 counts as near black.
fn is_near_black(img: &image::RgbaImage) -> bool {
    let n = (img.width() * img.height()).max(1) as f64;
    let sum: f64 = img
        .pixels()
        .map(|p| 0.299 * p.0[0] as f64 + 0.587 * p.0[1] as f64 + 0.114 * p.0[2] as f64)
        .sum();
    sum / n < 8.0
}

fn failed(name: &str, status: &'static str, e: &anyhow::Error, load_ms: f64) -> Entry {
    Entry {
        name: name.to_string(),
        status,
        skipped: Vec::new(),
        missing: missing_paths(e),
        error: Some(format!("{e:#}").replace('\n', " ")),
        near_black: false,
        load_ms,
        render_ms: 0.0,
        ssim: None,
        mad: None,
        reference: None,
    }
}

/// Loads and renders one wallpaper with the verify schedule. A PNG goes
/// to `out_dir` only when the scene loaded.
pub fn run_one(
    gl: &HeadlessGl,
    name: &str,
    dir: &Path,
    assets: Option<PathBuf>,
    out_dir: Option<&Path>,
) -> Entry {
    let (w, h, frames) = (1280, 720, 40u64);
    let started = Instant::now();
    let loaded = Project::load(dir)
        .map_err(anyhow::Error::from)
        .and_then(|p| Ok((Vfs::new(&p, assets)?, p)))
        .and_then(|(vfs, p)| SceneRenderer::load(gl.gl(), &p, &vfs, &LoadOptions::default()));
    let load_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut scene = match loaded {
        Ok(s) => s,
        Err(e) => {
            let status = if missing_paths(&e).is_empty() {
                "failed"
            } else {
                "missing"
            };
            return failed(name, status, &e, load_ms);
        }
    };
    let target = match Canvas::new(gl.gl(), w, h, false) {
        Ok(t) => t,
        Err(e) => return failed(name, "failed", &e, load_ms),
    };
    let started = Instant::now();
    let mut render_error = None;
    for i in 0..frames {
        if let Err(e) = scene.render(gl.gl(), &anima_frame(i, w, h), Some(target.fbo)) {
            render_error = Some(e);
            break;
        }
    }
    let render_ms = started.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let img = gl.read_rgba(Some(target.fbo), w, h);
    let diag = scene.diagnostics().clone();
    scene.destroy(gl.gl());
    target.destroy(gl.gl());
    if let Some(e) = render_error {
        return failed(name, "failed", &e, load_ms);
    }
    if let Some(dir) = out_dir {
        let _ = std::fs::create_dir_all(dir);
        let _ = img.save(dir.join(format!("{name}.png")));
    }
    let reference = crate::reference_for(name);
    let score = reference
        .as_ref()
        .and_then(|r| image::open(r).ok())
        .map(|r| compare::compare(&img, &r.to_rgba8()));
    Entry {
        name: name.to_string(),
        status: if diag.skipped.is_empty() {
            "ok"
        } else {
            "skipped-pieces"
        },
        skipped: diag
            .skipped
            .into_iter()
            .map(|s| Skip {
                what: s.what,
                reason: s.reason,
            })
            .collect(),
        missing: Vec::new(),
        error: None,
        near_black: is_near_black(&img),
        load_ms,
        render_ms,
        ssim: score.map(|s| s.ssim),
        mad: score.map(|s| s.mad),
        reference: reference.map(|r| r.display().to_string()),
    }
}

/// Prints the report as a table.
pub fn print_table(entries: &[Entry]) {
    println!(
        "{:<22} {:<15} {:>8} {:>9} {:>7} {:>7}  notes",
        "wallpaper", "status", "load ms", "frame ms", "ssim", "mad"
    );
    for e in entries {
        let num =
            |v: Option<f32>, p: usize| v.map(|x| format!("{x:.p$}")).unwrap_or_else(|| "-".into());
        let mut notes = Vec::new();
        if e.near_black {
            notes.push("near black".to_string());
        }
        if !e.skipped.is_empty() {
            notes.push(format!("{} skipped", e.skipped.len()));
        }
        if !e.missing.is_empty() {
            notes.push(format!("missing {}", e.missing.join(", ")));
        }
        if let (Some(err), true) = (&e.error, e.missing.is_empty()) {
            notes.push(err.clone());
        }
        println!(
            "{:<22} {:<15} {:>8.0} {:>9.1} {:>7} {:>7}  {}",
            e.name,
            e.status,
            e.load_ms,
            e.render_ms,
            num(e.ssim, 4),
            num(e.mad, 2),
            notes.join("; ")
        );
        for s in &e.skipped {
            println!("    {}: {}", s.what, s.reason);
        }
    }
}
