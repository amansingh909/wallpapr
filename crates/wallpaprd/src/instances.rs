//! Loaded wallpapers: one renderer per group of screens that share one.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use wallpapr_formats::{Project, Vfs};
use wallpapr_render::{Drawn, Frame, LoadOptions, Presenter, SceneRenderer};

use crate::schedule::{Clock, Group, split_by_draw_size};

/// One loaded wallpaper.
pub struct Instance {
    pub id: u32,
    pub wallpaper: PathBuf,
    pub title: String,
    renderer: SceneRenderer,
    clock: Clock,
    /// The largest of its screens. It draws at this size's useful size
    /// (see `SceneRenderer::useful_size`) times the render scale.
    pub size: (u32, u32),
    pub screens: Vec<String>,
    /// The options it was loaded with.
    opts: LoadOptions,
    last_draw: Option<Instant>,
    frame: u64,
    recent: VecDeque<Instant>,
    pub load_ms: u32,
}

pub struct Instances {
    list: Vec<Instance>,
    next_id: u32,
    presenter: Presenter,
}

const FPS_WINDOW: Duration = Duration::from_secs(5);

impl Instances {
    pub fn new(gl: &glow::Context) -> anyhow::Result<Instances> {
        Ok(Instances {
            list: Vec::new(),
            next_id: 1,
            presenter: Presenter::new(gl)?,
        })
    }

    pub fn count(&self) -> usize {
        self.list.len()
    }

    fn load_instance(
        &mut self,
        gl: &glow::Context,
        wallpaper: &Path,
        assets: Option<&Path>,
        opts: &LoadOptions,
    ) -> anyhow::Result<Instance> {
        let start = Instant::now();
        let project =
            Project::load(wallpaper).with_context(|| format!("reading {}", wallpaper.display()))?;
        let vfs = Vfs::new(&project, assets.map(Path::to_path_buf))?;
        let renderer = SceneRenderer::load(gl, &project, &vfs, opts)
            .with_context(|| format!("loading {}", project.title))?;
        for s in &renderer.diagnostics().skipped {
            tracing::info!("{}: skipped {}: {}", project.title, s.what, s.reason);
        }
        let id = self.next_id;
        self.next_id += 1;
        let load_ms = start.elapsed().as_millis().min(u32::MAX as u128) as u32;
        tracing::info!("loaded {} in {load_ms} ms", project.title);
        Ok(Instance {
            id,
            wallpaper: wallpaper.to_path_buf(),
            title: project.title,
            renderer,
            clock: Clock::default(),
            size: (1, 1),
            screens: Vec::new(),
            opts: opts.clone(),
            last_draw: None,
            frame: 0,
            recent: VecDeque::new(),
            load_ms,
        })
    }

    /// Loads a wallpaper unless it is already loaded. A failure changes
    /// nothing.
    pub fn load(
        &mut self,
        gl: &glow::Context,
        wallpaper: &Path,
        assets: Option<&Path>,
        opts: &LoadOptions,
    ) -> anyhow::Result<()> {
        if self.list.iter().any(|i| i.wallpaper == wallpaper) {
            return Ok(());
        }
        let inst = self.load_instance(gl, wallpaper, assets, opts)?;
        self.list.push(inst);
        Ok(())
    }

    /// Matches loaded wallpapers to `groups`: keeps those still used,
    /// loads new ones, frees the rest. `opts_for` gives each wallpaper's
    /// load options; a render whose options changed is loaded again.
    /// Returns `(screen, error)` for screens whose wallpaper failed to load.
    pub fn apply(
        &mut self,
        gl: &glow::Context,
        groups: &[Group],
        assets: Option<&Path>,
        opts_for: &dyn Fn(&Path) -> LoadOptions,
    ) -> Vec<(String, String)> {
        let mut old: Vec<Instance> = Vec::new();
        for inst in std::mem::take(&mut self.list) {
            if inst.opts == opts_for(&inst.wallpaper) {
                old.push(inst);
            } else {
                inst.renderer.destroy(gl);
            }
        }
        let mut errors = Vec::new();
        // Screens of one shape share a render only when they would draw at
        // the same size; a loaded render of the wallpaper says which.
        let mut split: Vec<Group> = Vec::new();
        for g in groups {
            if g.sizes.iter().all(|s| *s == g.size) {
                split.push(g.clone());
                continue;
            }
            if !old.iter().any(|i| i.wallpaper == g.wallpaper) {
                match self.load_instance(gl, &g.wallpaper, assets, &opts_for(&g.wallpaper)) {
                    Ok(inst) => old.push(inst),
                    Err(e) => {
                        let msg = format!("{e:#}");
                        tracing::warn!("{}: {msg}", g.wallpaper.display());
                        errors.extend(g.screens.iter().map(|s| (s.clone(), msg.clone())));
                        continue;
                    }
                }
            }
            let probe = old
                .iter()
                .find(|i| i.wallpaper == g.wallpaper)
                .expect("loaded above");
            split.extend(split_by_draw_size(g, &|s| probe.renderer.useful_size(s)));
        }
        let groups = &split[..];
        // Match in passes over every group: first renders that already
        // serve one of the group's screens, then ones of the same size,
        // then any of the same wallpaper. A screen keeps its own render and
        // animation even when another screen joins its wallpaper.
        let mut matched: Vec<Option<Instance>> = groups.iter().map(|_| None).collect();
        for pass in 0..3 {
            for (gi, g) in groups.iter().enumerate() {
                if matched[gi].is_some() {
                    continue;
                }
                let pos = old.iter().position(|i| {
                    i.wallpaper == g.wallpaper
                        && match pass {
                            0 => i.screens.iter().any(|s| g.screens.contains(s)),
                            1 => i.size == g.size,
                            _ => true,
                        }
                });
                if let Some(pos) = pos {
                    matched[gi] = Some(old.remove(pos));
                }
            }
        }
        for (g, found) in groups.iter().zip(matched) {
            let inst = match found {
                Some(i) => Ok(i),
                None => self.load_instance(gl, &g.wallpaper, assets, &opts_for(&g.wallpaper)),
            };
            match inst {
                Ok(mut inst) => {
                    inst.screens = g.screens.clone();
                    inst.size = g.size;
                    self.list.push(inst);
                }
                Err(e) => {
                    let msg = format!("{e:#}");
                    tracing::warn!("{}: {msg}", g.wallpaper.display());
                    errors.extend(g.screens.iter().map(|s| (s.clone(), msg.clone())));
                }
            }
        }
        for inst in old {
            tracing::info!("unloaded {}", inst.title);
            inst.renderer.destroy(gl);
        }
        errors
    }

    pub fn instance_of(&self, screen: &str) -> Option<u32> {
        self.list
            .iter()
            .find(|i| i.screens.iter().any(|s| s == screen))
            .map(|i| i.id)
    }

    pub fn get(&self, id: u32) -> Option<&Instance> {
        self.list.iter().find(|i| i.id == id)
    }

    pub fn ids(&self) -> Vec<u32> {
        self.list.iter().map(|i| i.id).collect()
    }

    /// For [`crate::schedule::next_wake`]: each instance's last draw and
    /// whether one of its screens can draw now.
    pub fn wake_inputs(&self, ready: &dyn Fn(&str) -> bool) -> Vec<(Option<Instant>, bool)> {
        self.list
            .iter()
            .map(|i| (i.last_draw, i.screens.iter().any(|s| ready(s))))
            .collect()
    }

    /// Whether an instance's next frame is due at `fps`.
    pub fn due(&self, id: u32, now: Instant, fps: u32) -> bool {
        let period = Duration::from_secs_f64(1.0 / fps.max(1) as f64);
        self.get(id).is_some_and(|i| {
            i.last_draw
                .is_none_or(|l| now + Duration::from_millis(1) >= l + period)
        })
    }

    /// Draws an instance's next frame at its useful size times
    /// `render_scale`.
    pub fn draw(
        &mut self,
        gl: &glow::Context,
        id: u32,
        now: Instant,
        render_scale: f32,
    ) -> anyhow::Result<Drawn> {
        let inst = self
            .list
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(|| anyhow::anyhow!("no instance {id}"))?;
        let scale = render_scale.clamp(0.1, 1.0);
        let (uw, uh) = inst.renderer.useful_size(inst.size);
        let w = ((uw as f32 * scale).round() as u32).max(1);
        let h = ((uh as f32 * scale).round() as u32).max(1);
        let (time, delta) = inst.clock.tick(now);
        // Stamped before drawing: a draw that keeps failing must still wait
        // for its next frame, or the loop would spin.
        inst.last_draw = Some(now);
        let frame = Frame {
            width: w,
            height: h,
            time,
            delta,
            frame: inst.frame,
            // The pointer sits in the middle until parallax comes in phase 2.
            mouse: [w as f32 * 0.5, h as f32 * 0.5],
        };
        let drawn = inst.renderer.draw(gl, &frame)?;
        inst.frame += 1;
        inst.recent.push_back(now);
        while inst
            .recent
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) > FPS_WINDOW)
        {
            inst.recent.pop_front();
        }
        Ok(drawn)
    }

    pub fn presenter(&self) -> &Presenter {
        &self.presenter
    }

    /// Frames per second over the last 5 seconds, and load time in ms.
    pub fn stats(&self, id: u32) -> (f32, u32) {
        self.get(id).map_or((0.0, 0), |i| {
            let fps = match (i.recent.front(), i.recent.back()) {
                (Some(a), Some(b))
                    if i.recent.len() > 1
                        && Instant::now().saturating_duration_since(*b)
                            < Duration::from_secs(1) =>
                {
                    (i.recent.len() - 1) as f32
                        / b.saturating_duration_since(*a).as_secs_f32().max(1e-3)
                }
                _ => 0.0,
            };
            (fps, i.load_ms)
        })
    }

    pub fn destroy(self, gl: &glow::Context) {
        for inst in self.list {
            inst.renderer.destroy(gl);
        }
        self.presenter.destroy(gl);
    }
}
