//! wallpapr-verify: offscreen renders and checks for Wallpapr.

mod bench;
mod compare;
mod frames;
mod report;
mod sheet;

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use clap::{Parser, Subcommand};
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::Canvas;
use wallpapr_render::{Diagnostics, LoadOptions, SceneRenderer};

#[derive(Parser)]
#[command(
    name = "wallpapr-verify",
    about = "Render Wallpapr scenes offscreen and check them"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Render a scene's last scheduled frame to a PNG and print diagnostics.
    Render {
        /// A test wallpaper name (looked up in WALLPAPR_TESTDATA) or a folder.
        wallpaper: String,
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long, default_value_t = 720)]
        height: u32,
        #[arg(long, default_value_t = 40)]
        frames: u64,
        #[arg(long)]
        out: PathBuf,
        /// The Wallpaper Engine assets folder (default WALLPAPR_ASSETS).
        #[arg(long)]
        assets: Option<PathBuf>,
    },
    /// Score two images with the check's metric.
    Score { a: PathBuf, b: PathBuf },
    /// Render each scene and compare it with its reference; exits 1 when any
    /// fails or has no reference.
    Check {
        #[arg(required = true)]
        wallpapers: Vec<String>,
        #[arg(long)]
        assets: Option<PathBuf>,
    },
    /// Load and render each wallpaper and report ok, skipped-pieces,
    /// missing or failed; exits 1 if any is missing or failed.
    Batch {
        /// Test wallpaper names or folders. With none, every test wallpaper.
        wallpapers: Vec<String>,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        assets: Option<PathBuf>,
        /// Save a PNG of each wallpaper that loads here.
        #[arg(long)]
        out_dir: Option<PathBuf>,
    },
    /// Time frames at 2560x1440 and 1920x1080.
    Bench {
        wallpaper: String,
        #[arg(long, default_value_t = 300)]
        frames: u64,
        #[arg(long)]
        assets: Option<PathBuf>,
    },
    /// Build a sheet with one row per scene: preview, anima, Wallpapr.
    Sheet {
        #[arg(required = true)]
        wallpapers: Vec<String>,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        assets: Option<PathBuf>,
    },
}

/// The reference a scene is checked against: `golden/<name>.png` when the
/// owner has accepted one (used where anima's render is wrong), else
/// anima's `anima/<name>.png`.
pub fn reference_for(name: &str) -> Option<PathBuf> {
    let refs = PathBuf::from(std::env::var_os("WALLPAPR_REFS")?);
    let base = Path::new(name).file_name()?.to_string_lossy().to_string();
    ["golden", "anima"]
        .iter()
        .map(|d| refs.join(d).join(format!("{base}.png")))
        .find(|p| p.is_file())
}

fn short_name(arg: &str) -> String {
    Path::new(arg)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| arg.to_string())
}

/// A wallpaper folder from a name or a path.
pub fn resolve_wallpaper(arg: &str) -> anyhow::Result<PathBuf> {
    let p = Path::new(arg);
    if p.join("project.json").is_file() {
        return Ok(p.to_path_buf());
    }
    let base = std::env::var_os("WALLPAPR_TESTDATA")
        .context("not a wallpaper folder, and WALLPAPR_TESTDATA is not set")?;
    let dir = PathBuf::from(base).join(arg);
    anyhow::ensure!(
        dir.join("project.json").is_file(),
        "no wallpaper named {arg} in WALLPAPR_TESTDATA"
    );
    Ok(dir)
}

pub fn assets_dir(arg: Option<PathBuf>) -> Option<PathBuf> {
    arg.or_else(|| std::env::var_os("WALLPAPR_ASSETS").map(PathBuf::from))
}

/// Renders frames `0..frames` of a wallpaper and returns the last one.
pub fn render_scene(
    gl: &HeadlessGl,
    dir: &Path,
    assets: Option<PathBuf>,
    w: u32,
    h: u32,
    frames: u64,
) -> anyhow::Result<(image::RgbaImage, Diagnostics)> {
    let project = Project::load(dir)?;
    let vfs = Vfs::new(&project, assets)?;
    let mut scene = SceneRenderer::load(gl.gl(), &project, &vfs, &LoadOptions::default())?;
    let target = Canvas::new(gl.gl(), w, h, false)?;
    for i in 0..frames.max(1) {
        scene.render(gl.gl(), &frames::anima_frame(i, w, h), Some(target.fbo))?;
    }
    let img = gl.read_rgba(Some(target.fbo), w, h);
    let diag = scene.diagnostics().clone();
    scene.destroy(gl.gl());
    target.destroy(gl.gl());
    Ok((img, diag))
}

fn diagnostics_json(d: &Diagnostics) -> serde_json::Value {
    serde_json::json!({
        "layers": d.layers,
        "particle_systems": d.particle_systems,
        "skipped": d.skipped.iter().map(|s| serde_json::json!({"what": s.what, "reason": s.reason})).collect::<Vec<_>>(),
    })
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    match Cli::parse().cmd {
        Cmd::Render {
            wallpaper,
            width,
            height,
            frames,
            out,
            assets,
        } => {
            let dir = resolve_wallpaper(&wallpaper)?;
            let gl = HeadlessGl::new(None)?;
            let (img, diag) = render_scene(&gl, &dir, assets_dir(assets), width, height, frames)?;
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)?;
            }
            img.save(&out)
                .with_context(|| format!("saving {}", out.display()))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&diagnostics_json(&diag))?
            );
        }
        Cmd::Batch {
            wallpapers,
            json,
            assets,
            out_dir,
        } => {
            let names: Vec<String> = if wallpapers.is_empty() {
                let base = std::env::var_os("WALLPAPR_TESTDATA")
                    .context("no wallpapers given and WALLPAPR_TESTDATA is not set")?;
                let mut all: Vec<String> = std::fs::read_dir(base)?
                    .flatten()
                    .filter(|e| e.path().join("project.json").is_file())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect();
                all.sort();
                all
            } else {
                wallpapers
            };
            let gl = HeadlessGl::new(None)?;
            let mut entries = Vec::new();
            for w in &names {
                let name = short_name(w);
                let entry = match resolve_wallpaper(w) {
                    Ok(dir) => report::run_one(
                        &gl,
                        &name,
                        &dir,
                        assets_dir(assets.clone()),
                        out_dir.as_deref(),
                    ),
                    Err(e) => report::Entry {
                        name,
                        status: "failed",
                        skipped: Vec::new(),
                        missing: Vec::new(),
                        error: Some(format!("{e:#}")),
                        near_black: false,
                        load_ms: 0.0,
                        render_ms: 0.0,
                        ssim: None,
                        mad: None,
                        reference: None,
                    },
                };
                entries.push(entry);
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&entries)?);
            } else {
                report::print_table(&entries);
            }
            if entries
                .iter()
                .any(|e| e.status == "missing" || e.status == "failed")
            {
                std::process::exit(1);
            }
        }
        Cmd::Bench {
            wallpaper,
            frames,
            assets,
        } => {
            let dir = resolve_wallpaper(&wallpaper)?;
            let gl = HeadlessGl::new(None)?;
            println!(
                "{} on {} ({})",
                short_name(&wallpaper),
                gl.device().render_node.display(),
                gl.device().driver
            );
            for (w, h, mean, p95) in bench::bench(&gl, &dir, assets_dir(assets), frames)? {
                println!("{w}x{h}: mean {mean:.2} ms, p95 {p95:.2} ms over {frames} frames");
            }
        }
        Cmd::Score { a, b } => {
            let s = compare::compare(&image::open(&a)?.to_rgba8(), &image::open(&b)?.to_rgba8());
            println!(
                "ssim {:.4} mad {:.2} {}",
                s.ssim,
                s.mad,
                if s.passes() { "pass" } else { "fail" }
            );
        }
        Cmd::Check { wallpapers, assets } => {
            let gl = HeadlessGl::new(None)?;
            let mut failed = false;
            println!(
                "{:<22} {:>7} {:>7}  {:<6} reference",
                "scene", "ssim", "mad", "result"
            );
            for w in &wallpapers {
                let name = short_name(w);
                let Some(reference) = reference_for(&name) else {
                    println!("{name:<22} {:>7} {:>7}  {:<6} none", "-", "-", "noref");
                    failed = true;
                    continue;
                };
                let rendered = resolve_wallpaper(w).and_then(|dir| {
                    render_scene(&gl, &dir, assets_dir(assets.clone()), 1280, 720, 40)
                });
                match rendered {
                    Ok((img, _)) => {
                        let s = compare::compare(&img, &image::open(&reference)?.to_rgba8());
                        let ok = s.passes();
                        failed |= !ok;
                        let which = reference
                            .parent()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let result = if ok { "pass" } else { "FAIL" };
                        println!(
                            "{name:<22} {:>7.4} {:>7.2}  {result:<6} {which}",
                            s.ssim, s.mad
                        );
                    }
                    Err(e) => {
                        let why = format!("{e:#}").replace('\n', " ");
                        println!("{name:<22} {:>7} {:>7}  {:<6} {why}", "-", "-", "error");
                        failed = true;
                    }
                }
            }
            if failed {
                std::process::exit(1);
            }
        }
        Cmd::Sheet {
            wallpapers,
            out,
            assets,
        } => {
            let gl = HeadlessGl::new(None)?;
            let mut rows = Vec::new();
            println!("columns: preview | anima | Wallpapr");
            for (i, w) in wallpapers.iter().enumerate() {
                let name = short_name(w);
                let dir = resolve_wallpaper(w)?;
                let project = Project::load(&dir)?;
                let preview = sheet::load_preview(&dir, project.preview.as_deref())
                    .map(|p| sheet::letterbox(&p))
                    .unwrap_or_else(sheet::missing_cell);
                let anima = std::env::var_os("WALLPAPR_REFS")
                    .map(|r| PathBuf::from(r).join("anima").join(format!("{name}.png")))
                    .and_then(|p| image::open(p).ok())
                    .map(|i| sheet::letterbox(&i.to_rgba8()))
                    .unwrap_or_else(sheet::missing_cell);
                let ours = render_scene(&gl, &dir, assets_dir(assets.clone()), 1280, 720, 40)
                    .map(|(img, _)| sheet::letterbox(&img))
                    .unwrap_or_else(|_| sheet::missing_cell());
                println!("row {}: {name}", i + 1);
                rows.push(vec![preview, anima, ours]);
            }
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)?;
            }
            sheet::assemble(&rows).save(&out)?;
            println!("wrote {}", out.display());
        }
    }
    Ok(())
}
