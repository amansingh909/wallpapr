//! Offscreen frame timing.

use std::path::Path;
use std::time::Instant;

use glow::HasContext;
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::Canvas;
use wallpapr_render::{LoadOptions, SceneRenderer};

use crate::frames::anima_frame;

/// Mean and 95th percentile of frame times in milliseconds.
pub fn stats(mut ms: Vec<f64>) -> (f64, f64) {
    if ms.is_empty() {
        return (0.0, 0.0);
    }
    ms.sort_by(|a, b| a.total_cmp(b));
    let mean = ms.iter().sum::<f64>() / ms.len() as f64;
    let idx = ((ms.len() as f64 * 0.95).ceil() as usize).clamp(1, ms.len()) - 1;
    (mean, ms[idx])
}

/// Renders `frames` frames at each size, finishing the GPU work every
/// frame, and returns (width, height, mean ms, p95 ms) per size.
pub fn bench(
    gl: &HeadlessGl,
    dir: &Path,
    assets: Option<std::path::PathBuf>,
    frames: u64,
) -> anyhow::Result<Vec<(u32, u32, f64, f64)>> {
    let project = Project::load(dir)?;
    let vfs = Vfs::new(&project, assets)?;
    let mut out = Vec::new();
    for (w, h) in [(2560u32, 1440u32), (1920, 1080)] {
        let mut scene = SceneRenderer::load(gl.gl(), &project, &vfs, &LoadOptions::default())?;
        let target = Canvas::new(gl.gl(), w, h, false)?;
        // Warm up: first frames allocate canvases and upload buffers.
        for i in 0..5 {
            scene.render(gl.gl(), &anima_frame(i, w, h), Some(target.fbo))?;
        }
        // SAFETY: a context is current.
        unsafe { gl.gl().finish() };
        let mut times = Vec::with_capacity(frames as usize);
        for i in 0..frames {
            let t = Instant::now();
            scene.render(gl.gl(), &anima_frame(i + 5, w, h), Some(target.fbo))?;
            // SAFETY: a context is current.
            unsafe { gl.gl().finish() };
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let (mean, p95) = stats(times);
        out.push((w, h, mean, p95));
        scene.destroy(gl.gl());
        target.destroy(gl.gl());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_of_known_values() {
        let (mean, p95) = stats((1..=100).map(f64::from).collect());
        assert_eq!(mean, 50.5);
        assert_eq!(p95, 95.0);
        assert_eq!(stats(Vec::new()), (0.0, 0.0));
    }
}
