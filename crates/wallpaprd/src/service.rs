//! The running service: requests, desktop events and drawing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use wallpapr_ipc::{Reply, Request, ScreenStatus, Status};
use wallpapr_render::LoadOptions;
use wallpapr_wayland::{Desktop, DesktopEvent};

use crate::config::{load as load_config, resolve_assets};
use crate::instances::Instances;
use crate::library::{library_folders, resolve, scan};
use crate::policy::{Coverage, PauseReason, Profile, pause_reason, profile};
use crate::power::{PowerState, read_power};
use crate::schedule::{ScreenView, group, next_wake};
use crate::state::State;
use wallpapr_ipc::Settings;

/// Where the service keeps and finds things.
#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
    pub data_home: PathBuf,
    pub power: PathBuf,
}

impl Paths {
    /// From `HOME` and the XDG variables.
    pub fn from_env() -> Paths {
        let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from);
        let xdg = |var: &str, fallback: &str| {
            std::env::var_os(var)
                .filter(|v| !v.is_empty())
                .map_or_else(|| home.join(fallback), PathBuf::from)
        };
        Paths {
            config: xdg("XDG_CONFIG_HOME", ".config").join("wallpapr/config.toml"),
            state: xdg("XDG_STATE_HOME", ".local/state").join("wallpapr/state.json"),
            data_home: xdg("XDG_DATA_HOME", ".local/share"),
            power: PathBuf::from("/sys/class/power_supply"),
            home,
        }
    }
}

pub struct Service {
    pub paths: Paths,
    pub config: Settings,
    pub config_error: Option<String>,
    pub state: State,
    pub desktop: Desktop,
    instances: Option<Instances>,
    power: PowerState,
    coverage: Coverage,
    /// Consecutive failed presents per screen, and the last error.
    draw_errors: HashMap<String, (u32, String)>,
    failed: HashMap<String, String>,
    gpu: String,
    pub quit: bool,
}

impl Service {
    pub fn new(
        paths: Paths,
        config: Settings,
        config_error: Option<String>,
        mut desktop: Desktop,
    ) -> anyhow::Result<Service> {
        desktop.make_current_none()?;
        let instances = Instances::new(desktop.gl())?;
        let gpu = desktop.gpu_node().unwrap_or_else(|| "unknown".into());
        tracing::info!("rendering on {gpu}");
        let state = State::load(&paths.state);
        let power = read_power(&paths.power);
        Ok(Service {
            paths,
            config,
            config_error,
            state,
            desktop,
            instances: Some(instances),
            power,
            coverage: Coverage::default(),
            draw_errors: HashMap::new(),
            failed: HashMap::new(),
            gpu,
            quit: false,
        })
    }

    fn instances(&self) -> &Instances {
        self.instances
            .as_ref()
            .expect("instances live until shutdown")
    }

    fn profile(&self) -> Profile {
        profile(&self.config, &self.power)
    }

    fn load_options(&self) -> LoadOptions {
        LoadOptions {
            max_particles: self.profile().max_particles,
            particle_speed: self.config.particle_speed,
            particle_size: self.config.particle_size,
        }
    }

    fn assets(&self) -> Option<PathBuf> {
        resolve_assets(&self.config, &self.paths.home)
    }

    fn pause_of(&self, screen: &str) -> Option<PauseReason> {
        let covered = if self.desktop.has_overlap_notify() {
            self.coverage.get(screen)
        } else {
            0.0
        };
        pause_reason(self.state.paused, covered, &self.power, &self.config)
    }

    /// Matches screens, saved wallpapers and loaded instances, and shows or
    /// hides each screen's surface.
    pub fn regroup(&mut self) {
        let screens = self.desktop.screens();
        let views: Vec<ScreenView> = screens
            .iter()
            .map(|s| ScreenView {
                name: s.name.clone(),
                size: s.size,
                wallpaper: self.state.wallpaper_for(&s.name).map(Path::to_path_buf),
            })
            .collect();
        let groups = group(&views);
        let assets = self.assets();
        let opts = self.load_options();
        if let Err(e) = self.desktop.make_current_none() {
            tracing::error!("{e:#}");
            return;
        }
        let mut instances = self
            .instances
            .take()
            .expect("instances live until shutdown");
        let errors = instances.apply(self.desktop.gl(), &groups, assets.as_deref(), &opts);
        self.instances = Some(instances);
        self.failed = errors.into_iter().collect();
        for s in &screens {
            if self.instances().instance_of(&s.name).is_some() {
                if let Err(e) = self.desktop.show(&s.name, true) {
                    tracing::error!("{}: {e:#}", s.name);
                }
            } else {
                self.desktop.hide(&s.name);
                self.coverage.forget(&s.name);
            }
        }
    }

    pub fn on_event(&mut self, ev: DesktopEvent) {
        if let DesktopEvent::ScreenRemoved(name) | DesktopEvent::SurfaceClosed(name) = &ev {
            self.coverage.apply(&ev);
            self.draw_errors.remove(name);
        }
        match ev {
            DesktopEvent::ScreenAdded(_)
            | DesktopEvent::ScreenRemoved(_)
            | DesktopEvent::ScreenResized(..)
            | DesktopEvent::SurfaceClosed(_) => {
                tracing::debug!("{ev:?}");
                self.regroup();
            }
            DesktopEvent::FrameDone(_) => {}
            // Acted on once the rules use window states.
            DesktopEvent::WindowsChanged => {}
            DesktopEvent::CoverageChanged(name, f) => {
                let before = self.pause_of(&name);
                self.coverage
                    .apply(&DesktopEvent::CoverageChanged(name.clone(), f));
                let after = self.pause_of(&name);
                if before != after {
                    match after {
                        Some(r) => tracing::info!("{name}: {r}"),
                        None => tracing::info!("{name}: showing again"),
                    }
                }
            }
        }
    }

    /// Rereads the power supplies; reloads wallpapers when the profile's
    /// particle cap changes.
    pub fn poll_power(&mut self) {
        let now = read_power(&self.paths.power);
        if now != self.power {
            let before = self.load_options();
            self.power = now;
            tracing::info!("power: {}", self.power_text());
            if self.load_options() != before {
                self.regroup();
            }
        }
    }

    fn power_text(&self) -> String {
        match (self.power.on_ac, self.power.battery_percent) {
            (true, _) => "on AC".into(),
            (false, Some(p)) => format!("on battery, {p}%"),
            (false, None) => "on battery".into(),
        }
    }

    fn drawable(&self, screen: &str) -> bool {
        self.desktop.is_ready(screen) && self.pause_of(screen).is_none()
    }

    /// When the loop should wake to draw, or `None` to sleep until an
    /// event.
    pub fn next_wake(&self, now: Instant) -> Option<Instant> {
        let inputs = self.instances().wake_inputs(&|s| self.drawable(s));
        next_wake(&inputs, self.profile().fps, now)
    }

    /// Draws every instance that is due on its ready, unpaused screens.
    pub fn render_due(&mut self, now: Instant) {
        let profile = self.profile();
        for id in self.instances().ids() {
            let Some(inst) = self.instances().get(id) else {
                continue;
            };
            let screens: Vec<String> = inst
                .screens
                .iter()
                .filter(|s| self.drawable(s))
                .cloned()
                .collect();
            if screens.is_empty() || !self.instances().due(id, now, profile.fps) {
                continue;
            }
            if let Err(e) = self.draw_to(id, &screens, now, profile.render_scale, None) {
                tracing::error!("drawing {id}: {e:#}");
            }
        }
    }

    /// Draws one frame of an instance and presents it on `screens`. With
    /// `snapshot`, the first screen's picture is also returned.
    fn draw_to(
        &mut self,
        id: u32,
        screens: &[String],
        now: Instant,
        render_scale: f32,
        snapshot: Option<&str>,
    ) -> anyhow::Result<Option<image::RgbaImage>> {
        self.desktop.make_current_none()?;
        let mut instances = self
            .instances
            .take()
            .expect("instances live until shutdown");
        let result = (|| {
            let drawn = instances.draw(self.desktop.gl(), id, now, render_scale)?;
            let mut shot = None;
            // Each screen on its own: one that fails does not stop the others.
            for s in screens {
                let one = (|| -> anyhow::Result<()> {
                    let size = self.desktop.make_current(s)?;
                    instances
                        .presenter()
                        .draw(self.desktop.gl(), &drawn, None, size, true);
                    if snapshot == Some(s.as_str()) {
                        shot = Some(self.desktop.read_back(size));
                    }
                    self.desktop.present(s)
                })();
                match one {
                    Ok(()) => {
                        self.draw_errors.remove(s);
                    }
                    Err(e) => {
                        let msg = format!("{e:#}");
                        let n = self.draw_errors.get(s).map_or(0, |(n, _)| *n) + 1;
                        if n == 1 || n % 300 == 0 {
                            tracing::warn!("{s}: {msg} ({n} times in a row)");
                        }
                        self.draw_errors.insert(s.clone(), (n, msg));
                    }
                }
            }
            if let Some(e) = self.desktop.gl_error() {
                tracing::warn!("GL error 0x{e:x}");
            }
            Ok(shot)
        })();
        self.instances = Some(instances);
        result
    }

    fn save_state(&self) -> Result<(), String> {
        self.state
            .save(&self.paths.state)
            .map_err(|e| format!("saving {}: {e}", self.paths.state.display()))
    }

    fn check_screen(&self, screen: &Option<String>) -> Result<(), String> {
        if let Some(s) = screen {
            let names: Vec<String> = self.desktop.screens().into_iter().map(|s| s.name).collect();
            if !names.contains(s) {
                return Err(format!(
                    "no screen named {s} (screens: {})",
                    names.join(", ")
                ));
            }
        }
        Ok(())
    }

    fn status(&self) -> Status {
        let screens = self
            .desktop
            .screens()
            .into_iter()
            .map(|s| {
                let wallpaper = self.state.wallpaper_for(&s.name).map(Path::to_path_buf);
                let instance = self.instances().instance_of(&s.name);
                let inst = instance.and_then(|id| self.instances().get(id));
                let (fps, load_ms) = instance.map_or((0.0, 0), |id| self.instances().stats(id));
                let state = if let Some(e) = self.failed.get(&s.name) {
                    format!("failed: {e}")
                } else if let Some((n, e)) = self.draw_errors.get(&s.name)
                    && *n >= 30
                {
                    format!("failed: {e}")
                } else if wallpaper.is_none() || inst.is_none() {
                    "no wallpaper".to_string()
                } else if let Some(r) = self.pause_of(&s.name) {
                    format!("paused: {r}")
                } else {
                    "showing".to_string()
                };
                ScreenStatus {
                    name: s.name,
                    size: s.size,
                    wallpaper,
                    title: inst.map(|i| i.title.clone()),
                    instance,
                    state,
                    fps,
                    load_ms: inst.map(|_| load_ms),
                }
            })
            .collect();
        Status {
            gpu: self.gpu.clone(),
            paused: self.state.paused,
            power: self.power_text(),
            cover_pause_available: self.desktop.has_overlap_notify(),
            config_error: self.config_error.clone(),
            screens,
        }
    }

    pub fn handle(&mut self, req: Request) -> Reply {
        match req {
            Request::Status => Reply::with("status", &self.status()),
            Request::List => {
                let entries = scan(&library_folders(
                    &self.config.library,
                    &self.paths.data_home,
                ));
                Reply::with(format!("{} wallpapers", entries.len()), &entries)
            }
            Request::Set { wallpaper, screen } => {
                if let Err(e) = self.check_screen(&screen) {
                    return Reply::err(e);
                }
                let entries = scan(&library_folders(
                    &self.config.library,
                    &self.paths.data_home,
                ));
                let path = match resolve(&wallpaper, &entries) {
                    Ok(p) => p,
                    Err(e) => return Reply::err(e),
                };
                let assets = self.assets();
                let opts = self.load_options();
                if let Err(e) = self.desktop.make_current_none() {
                    return Reply::err(format!("{e:#}"));
                }
                let mut instances = self
                    .instances
                    .take()
                    .expect("instances live until shutdown");
                let loaded = instances.load(self.desktop.gl(), &path, assets.as_deref(), &opts);
                self.instances = Some(instances);
                if let Err(e) = loaded {
                    return Reply::err(format!("{e:#}"));
                }
                self.state.set(screen.as_deref(), path.clone());
                let saved = self.save_state();
                self.regroup();
                let title = self
                    .instances()
                    .ids()
                    .into_iter()
                    .filter_map(|id| self.instances().get(id))
                    .find(|i| i.wallpaper == path)
                    .map_or_else(|| path.display().to_string(), |i| i.title.clone());
                let place = screen.unwrap_or_else(|| "every screen".into());
                match saved {
                    Ok(()) => Reply::ok(format!("{title} on {place}")),
                    Err(e) => Reply::ok(format!("{title} on {place} (not saved: {e})")),
                }
            }
            Request::Clear { screen } => {
                if let Err(e) = self.check_screen(&screen) {
                    return Reply::err(e);
                }
                self.state.clear(screen.as_deref());
                let saved = self.save_state();
                self.regroup();
                match saved {
                    Ok(()) => Reply::ok("cleared"),
                    Err(e) => Reply::err(e),
                }
            }
            Request::Pause | Request::Resume => {
                self.state.paused = matches!(req, Request::Pause);
                let saved = self.save_state();
                let msg = if self.state.paused {
                    "paused"
                } else {
                    "resumed"
                };
                match saved {
                    Ok(()) => Reply::ok(msg),
                    Err(e) => Reply::ok(format!("{msg} (not saved: {e})")),
                }
            }
            Request::Reload => {
                let (config, err) = load_config(&self.paths.config, &self.paths.home);
                self.config = config;
                self.config_error = err.clone();
                self.regroup();
                match err {
                    None => Reply::ok("config reloaded"),
                    Some(e) => Reply::err(format!("config has an error, using defaults: {e}")),
                }
            }
            Request::Snapshot { screen, out } => self.snapshot(&screen, &out),
            Request::Quit => {
                self.quit = true;
                Reply::ok("stopping")
            }
        }
    }

    fn snapshot(&mut self, screen: &str, out: &Path) -> Reply {
        if !out.is_absolute() || out.extension().is_none_or(|e| e != "png") {
            return Reply::err("the output must be an absolute path ending in .png");
        }
        let Some(id) = self.instances().instance_of(screen) else {
            return Reply::err(format!("{screen} shows no wallpaper"));
        };
        if let Some(r) = self.pause_of(screen) {
            return Reply::err(format!("{screen} is {r}"));
        }
        if !self.desktop.is_shown(screen) {
            return Reply::err(format!("{screen} is not on screen yet"));
        }
        let scale = self.profile().render_scale;
        let shot = match self.draw_to(
            id,
            &[screen.to_string()],
            Instant::now(),
            scale,
            Some(screen),
        ) {
            Ok(Some(img)) => img,
            Ok(None) => return Reply::err("nothing was drawn"),
            Err(e) => return Reply::err(format!("{e:#}")),
        };
        let file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(out)
        {
            Ok(f) => f,
            Err(e) => return Reply::err(format!("{}: {e}", out.display())),
        };
        let mut w = std::io::BufWriter::new(file);
        match shot.write_to(&mut w, image::ImageFormat::Png) {
            Ok(()) => Reply::ok(format!("saved {}", out.display())),
            Err(e) => Reply::err(format!("{}: {e}", out.display())),
        }
    }

    /// Hides every surface and frees the GL objects.
    pub fn shutdown(&mut self) {
        for s in self.desktop.screens() {
            self.desktop.hide(&s.name);
        }
        if self.desktop.make_current_none().is_ok()
            && let Some(inst) = self.instances.take()
        {
            inst.destroy(self.desktop.gl());
        }
    }
}
