//! wallpapr-verify: offscreen renders and checks for Wallpapr.

mod frames;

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
    }
    Ok(())
}
