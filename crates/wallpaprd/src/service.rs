//! The running service: requests, desktop events and drawing.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wallpapr_ipc::{Reply, Request, ScreenStatus, Settings, Status};
use wallpapr_render::LoadOptions;
use wallpapr_wayland::{Desktop, DesktopEvent};

use crate::config::{load as load_config, resolve_assets};
use crate::instances::Instances;
use crate::library::{library_folders, resolve, scan, scan_light, steam_folders};
use crate::policy::{Coverage, Decision, Profile, ScreenFacts, decide, profile};
use crate::power::{PowerState, read_power};
use crate::rules::{
    load_options_for, mark_options, mark_screens, running_views, set_start_at_login,
    settle_stopped, store_settings,
};

/// How long a stopped screen's rules must say run before it restarts.
const UNSTOP_DELAY: Duration = Duration::from_millis(1500);
use crate::schedule::{ScreenView, group, next_wake};
use crate::state::State;
use crate::tray::{self, TrayIcon};

/// Where the service keeps and finds things.
#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    /// `XDG_CONFIG_HOME`, where the login service file goes.
    pub config_home: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
    pub data_home: PathBuf,
    /// `XDG_DATA_DIRS`: where software installed for everyone keeps its
    /// files (the bundled scenes from the package).
    pub data_dirs: Vec<PathBuf>,
    pub power: PathBuf,
}

/// The folders in `XDG_DATA_DIRS` (absolute ones only), or the usual
/// `/usr/local/share` and `/usr/share` when it is unset or empty.
pub fn data_dirs(var: Option<&str>) -> Vec<PathBuf> {
    let dirs: Vec<PathBuf> = var
        .unwrap_or("")
        .split(':')
        .filter(|d| d.starts_with('/'))
        .map(PathBuf::from)
        .collect();
    if dirs.is_empty() {
        vec![
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ]
    } else {
        dirs
    }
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
        let config_home = xdg("XDG_CONFIG_HOME", ".config");
        Paths {
            config: config_home.join("wallpapr/config.toml"),
            config_home,
            state: xdg("XDG_STATE_HOME", ".local/state").join("wallpapr/state.json"),
            data_home: xdg("XDG_DATA_HOME", ".local/share"),
            data_dirs: data_dirs(std::env::var("XDG_DATA_DIRS").ok().as_deref()),
            power: PathBuf::from("/sys/class/power_supply"),
            home,
        }
    }
}

/// Where the presets live, under the data folder.
const PRESETS_FILE: &str = "wallpapr/presets.json";

pub struct Service {
    pub paths: Paths,
    pub config: Settings,
    pub config_error: Option<String>,
    pub state: State,
    presets: crate::presets::Presets,
    /// The presets file could not be read; cleared by the next save.
    presets_error: Option<String>,
    pub desktop: Desktop,
    instances: Option<Instances>,
    power: PowerState,
    coverage: Coverage,
    /// Consecutive failed presents per screen, and the last error.
    draw_errors: HashMap<String, (u32, String)>,
    failed: HashMap<String, String>,
    /// Screens stopped at the last regroup.
    stopped: BTreeSet<String>,
    /// Stopped screens whose placeholder still needs its see-through frame.
    need_clear: HashSet<String>,
    /// When each stopped screen's rules started saying run.
    unstop_since: HashMap<String, Instant>,
    /// Each screen's last decision, for logging changes.
    decisions: HashMap<String, Decision>,
    gpu: String,
    pub quit: bool,
    tray: Option<TrayIcon>,
    tray_tx: Option<calloop::channel::Sender<tray::Action>>,
    /// The icon could not start; tried again only when the setting is
    /// turned off and on.
    tray_failed: bool,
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
        let (presets, presets_error) =
            crate::presets::Presets::load(&paths.data_home.join(PRESETS_FILE));
        let power = read_power(&paths.power);
        Ok(Service {
            paths,
            config,
            config_error,
            state,
            presets,
            presets_error,
            desktop,
            instances: Some(instances),
            power,
            coverage: Coverage::default(),
            draw_errors: HashMap::new(),
            failed: HashMap::new(),
            stopped: BTreeSet::new(),
            need_clear: HashSet::new(),
            unstop_since: HashMap::new(),
            decisions: HashMap::new(),
            gpu,
            quit: false,
            tray: None,
            tray_tx: None,
            tray_failed: false,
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

    fn load_options(&self, wallpaper: &Path) -> LoadOptions {
        load_options_for(
            &self.config,
            &self.profile(),
            self.state.options.get(wallpaper),
        )
    }

    fn assets(&self) -> Option<PathBuf> {
        resolve_assets(&self.config, &self.paths.home)
    }

    /// The configured folders, Wallpapr's own, and Wallpaper Engine's
    /// Workshop and sample folders when they exist.
    fn library_folders(&self) -> Vec<PathBuf> {
        let found = steam_folders(&self.paths.home, self.assets().as_deref());
        library_folders(
            &self.config.library,
            &self.paths.data_home,
            &self.paths.data_dirs,
            &found,
        )
    }

    fn facts(&self, screen: &str) -> ScreenFacts {
        let w = self.desktop.window_facts(screen);
        ScreenFacts {
            coverage: if self.desktop.has_overlap_notify() {
                self.coverage.get(screen)
            } else {
                0.0
            },
            fullscreen: w.fullscreen,
            maximized: w.maximized,
            focused_here: w.focused_here,
            focus_elsewhere: w.focus_elsewhere,
            window_info: self.desktop.has_window_info(),
        }
    }

    fn decision(&self, screen: &str) -> Decision {
        decide(
            &self.facts(screen),
            &self.power,
            self.state.paused,
            &self.config,
        )
    }

    /// Screens with a wallpaper whose rules say stop.
    fn stopped_now(&self) -> BTreeSet<String> {
        self.desktop
            .screens()
            .into_iter()
            .map(|s| s.name)
            .filter(|n| {
                self.state.wallpaper_for(n).is_some()
                    && matches!(self.decision(n), Decision::Stop(_))
            })
            .collect()
    }

    /// The screens to treat as stopped now (see `settle_stopped`).
    fn stopped_settled(&mut self, now: Instant) -> BTreeSet<String> {
        let rules = self.stopped_now();
        let names: HashSet<String> = self.desktop.screens().into_iter().map(|s| s.name).collect();
        let before: BTreeSet<String> = self
            .stopped
            .iter()
            .filter(|n| names.contains(*n) && self.state.wallpaper_for(n).is_some())
            .cloned()
            .collect();
        settle_stopped(&rules, &before, &mut self.unstop_since, now, UNSTOP_DELAY)
    }

    /// Logs decisions that changed, and regroups when a screen starts or
    /// stops.
    fn recheck(&mut self) {
        for s in self.desktop.screens() {
            let d = self.decision(&s.name);
            if self.decisions.get(&s.name) != Some(&d) {
                match d {
                    Decision::Run => tracing::info!("{}: showing", s.name),
                    Decision::Pause(r) => tracing::info!("{}: paused, {r}", s.name),
                    Decision::Stop(r) => tracing::info!("{}: stopped, {r}", s.name),
                }
                self.decisions.insert(s.name, d);
            }
        }
        let settled = self.stopped_settled(Instant::now());
        if settled != self.stopped {
            self.regroup_with(settled);
        }
    }

    /// Matches screens, saved wallpapers and loaded instances, and shows,
    /// parks or hides each screen's surface.
    pub fn regroup(&mut self) {
        let stopped = self.stopped_settled(Instant::now());
        self.regroup_with(stopped);
    }

    /// `regroup` with the stopped screens already worked out.
    fn regroup_with(&mut self, stopped: BTreeSet<String>) {
        let screens = self.desktop.screens();
        let views: Vec<ScreenView> = screens
            .iter()
            .map(|s| ScreenView {
                name: s.name.clone(),
                size: s.size,
                wallpaper: self.state.wallpaper_for(&s.name).map(Path::to_path_buf),
            })
            .collect();
        let groups = group(&running_views(views, &|n| stopped.contains(n)));
        let assets = self.assets();
        let opts: HashMap<PathBuf, LoadOptions> = groups
            .iter()
            .map(|g| (g.wallpaper.clone(), self.load_options(&g.wallpaper)))
            .collect();
        let fallback = load_options_for(&self.config, &self.profile(), None);
        if let Err(e) = self.desktop.make_current_none() {
            tracing::error!("{e:#}");
            return;
        }
        let mut instances = self
            .instances
            .take()
            .expect("instances live until shutdown");
        let errors = instances.apply(self.desktop.gl(), &groups, assets.as_deref(), &|w| {
            opts.get(w).cloned().unwrap_or_else(|| fallback.clone())
        });
        self.instances = Some(instances);
        let found = assets.is_some();
        self.failed = errors
            .into_iter()
            .map(|(screen, e)| (screen, crate::rules::explain_failure(e, found)))
            .collect();
        for s in &screens {
            if self.instances().instance_of(&s.name).is_some() {
                self.need_clear.remove(&s.name);
                if let Err(e) = self.desktop.show(&s.name, true) {
                    tracing::error!("{}: {e:#}", s.name);
                }
            } else if stopped.contains(&s.name) {
                if !self.desktop.is_parked(&s.name) {
                    self.need_clear.insert(s.name.clone());
                }
                match self.desktop.park(&s.name) {
                    Ok(true) => {}
                    Ok(false) => {
                        self.need_clear.remove(&s.name);
                        self.coverage.forget(&s.name);
                    }
                    Err(e) => tracing::error!("{}: {e:#}", s.name),
                }
            } else {
                self.need_clear.remove(&s.name);
                self.desktop.hide(&s.name);
                self.coverage.forget(&s.name);
            }
        }
        self.unstop_since.retain(|n, _| stopped.contains(n));
        self.stopped = stopped;
    }

    /// Draws the see-through frame of newly stopped screens.
    fn clear_parked(&mut self) {
        let ready: Vec<String> = self
            .need_clear
            .iter()
            .filter(|n| self.desktop.is_ready(n))
            .cloned()
            .collect();
        for name in ready {
            let done = self.desktop.make_current(&name).and_then(|_| {
                use glow::HasContext;
                let gl = self.desktop.gl();
                // SAFETY: the context is current on this thread.
                unsafe {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    gl.viewport(0, 0, 1, 1);
                    gl.clear_color(0.0, 0.0, 0.0, 0.0);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                }
                self.desktop.present(&name)
            });
            if let Err(e) = done {
                tracing::warn!("{name}: {e:#}");
            }
            self.need_clear.remove(&name);
        }
    }

    pub fn on_event(&mut self, ev: DesktopEvent) {
        if let DesktopEvent::ScreenRemoved(name) | DesktopEvent::SurfaceClosed(name) = &ev {
            self.coverage.apply(&ev);
            self.draw_errors.remove(name);
            self.decisions.remove(name);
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
            DesktopEvent::WindowsChanged => self.recheck(),
            DesktopEvent::CoverageChanged(name, f) => {
                self.coverage.apply(&DesktopEvent::CoverageChanged(name, f));
                self.recheck();
            }
        }
    }

    /// Rereads the power supplies; reloads wallpapers when the profile's
    /// particle cap changes.
    pub fn poll_power(&mut self) {
        let now = read_power(&self.paths.power);
        if now != self.power {
            let before = self.profile();
            self.power = now;
            tracing::info!("power: {}", self.power_text());
            // Renders whose load options change (the particle cap) load
            // again; the others stay.
            if self.profile().max_particles != before.max_particles {
                self.regroup();
            }
            self.recheck();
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
        self.desktop.is_ready(screen) && self.decision(screen) == Decision::Run
    }

    /// When the loop should wake to draw, or `None` to sleep until an
    /// event.
    pub fn next_wake(&self, now: Instant) -> Option<Instant> {
        if self.need_clear.iter().any(|n| self.desktop.is_ready(n)) {
            return Some(now);
        }
        let inputs = self.instances().wake_inputs(&|s| self.drawable(s));
        let draw = next_wake(&inputs, self.profile().fps, now);
        let settle = self.unstop_since.values().map(|t| *t + UNSTOP_DELAY).min();
        match (draw, settle) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Draws every instance that is due on its ready, unpaused screens.
    pub fn render_due(&mut self, now: Instant) {
        if self.unstop_since.values().any(|t| now >= *t + UNSTOP_DELAY) {
            self.recheck();
        }
        self.clear_parked();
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
        // Drawn for the largest of the screens it goes to: a paused bigger
        // screen in the same group does not make the others pay for it.
        let target = self
            .desktop
            .screens()
            .into_iter()
            .filter(|s| screens.contains(&s.name))
            .map(|s| s.size)
            .max_by_key(|&(w, h)| w as u64 * h as u64)
            .ok_or_else(|| anyhow::anyhow!("no screen to draw {id} on"))?;
        self.desktop.make_current_none()?;
        let mut instances = self
            .instances
            .take()
            .expect("instances live until shutdown");
        let result = (|| {
            let drawn = instances.draw(self.desktop.gl(), id, now, render_scale, target)?;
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
                        if n == 1 || n.is_multiple_of(300) {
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

    /// A wallpaper's option definitions, when it is in the library.
    fn library_defs(
        &self,
        wallpaper: &Path,
    ) -> Result<std::collections::HashMap<String, wallpapr_formats::PropertyDef>, String> {
        let entries = scan_light(&self.library_folders());
        if !entries.iter().any(|e| e.path == wallpaper) {
            return Err(format!("{} is not in your library", wallpaper.display()));
        }
        wallpapr_formats::Project::load(wallpaper)
            .map(|p| p.properties.defs)
            .map_err(|e| format!("{}: {e}", wallpaper.display()))
    }

    /// Changes the presets and saves them; nothing changes when either
    /// step fails.
    fn change_presets(
        &mut self,
        change: impl FnOnce(&mut crate::presets::Presets) -> Result<(), String>,
        done: &str,
    ) -> Reply {
        let mut next = self.presets.clone();
        if let Err(e) = change(&mut next) {
            return Reply::err(e);
        }
        let path = self.paths.data_home.join(PRESETS_FILE);
        match next.save(&path) {
            Ok(()) => {
                self.presets = next;
                self.presets_error = None;
                Reply::ok(done)
            }
            Err(e) => Reply::err(format!("saving {}: {e}", path.display())),
        }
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
                } else if wallpaper.is_none() {
                    "no wallpaper".to_string()
                } else {
                    match self.decision(&s.name) {
                        Decision::Stop(r) => format!("stopped: {r}"),
                        _ if inst.is_none() => "no wallpaper".to_string(),
                        Decision::Pause(r) => format!("paused: {r}"),
                        Decision::Run => "showing".to_string(),
                    }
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
            window_info: self.desktop.has_window_info(),
            config_error: self.config_error.clone(),
            presets_error: self.presets_error.clone(),
            screens,
        }
    }

    pub fn handle(&mut self, req: Request) -> Reply {
        match req {
            Request::Status => Reply::with("status", &self.status()),
            Request::List => {
                let mut entries = scan(&self.library_folders());
                let showing: Vec<(String, PathBuf)> = self
                    .desktop
                    .screens()
                    .into_iter()
                    .filter_map(|s| {
                        let w = self.state.wallpaper_for(&s.name)?.to_path_buf();
                        Some((s.name, w))
                    })
                    .collect();
                mark_screens(&mut entries, &showing);
                mark_options(
                    &mut entries,
                    &self.state.options,
                    &self.presets.by_wallpaper,
                );
                Reply::with(format!("{} wallpapers", entries.len()), &entries)
            }
            Request::Settings => Reply::with("settings", &self.config),
            Request::SetSettings { settings } => self.set_settings(settings),
            Request::SetOptions { wallpaper, values } => self.set_options(wallpaper, values),
            Request::SavePreset { wallpaper, preset } => {
                let defs = match self.library_defs(&wallpaper) {
                    Ok(d) => d,
                    Err(e) => return Reply::err(e),
                };
                let preset = wallpapr_ipc::Preset {
                    name: preset.name,
                    values: crate::rules::clean_values(&defs, preset.values),
                };
                self.change_presets(|p| p.save_preset(&wallpaper, preset), "preset saved")
            }
            Request::DeletePreset { wallpaper, name } => {
                self.change_presets(|p| p.delete(&wallpaper, &name), "preset deleted")
            }
            Request::RenamePreset {
                wallpaper,
                from,
                to,
            } => self.change_presets(|p| p.rename(&wallpaper, &from, &to), "preset renamed"),
            Request::Set { wallpaper, screen } => {
                if let Err(e) = self.check_screen(&screen) {
                    return Reply::err(e);
                }
                let entries = scan_light(&self.library_folders());
                let path = match resolve(&wallpaper, &entries) {
                    Ok(p) => p,
                    Err(e) => return Reply::err(e),
                };
                let assets = self.assets();
                let opts = self.load_options(&path);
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

    /// Saves and applies settings; turns starting at login on or off when
    /// that changed, keeping the old value if systemd refuses.
    fn set_settings(&mut self, asked: Settings) -> Reply {
        let mut asked = asked.validated();
        let mut notes = Vec::new();
        if asked.start_at_login != self.config.start_at_login {
            let exe = std::env::current_exe().map_err(|e| format!("finding wallpaprd: {e}"));
            let done = exe.and_then(|exe| {
                set_start_at_login(asked.start_at_login, &exe, &self.paths.config_home)
            });
            if let Err(e) = done {
                asked.start_at_login = self.config.start_at_login;
                notes.push(format!("start at login not changed: {e}"));
            }
        }
        if asked.gpu != self.config.gpu {
            notes.push("the graphics card changes when Wallpapr restarts".to_string());
        }
        if self.config_error.is_some() && self.paths.config.is_file() {
            notes.push(
                "the old settings file had an error and is kept as config.toml.bak".to_string(),
            );
        }
        match store_settings(&self.paths.config, asked, self.config_error.is_some()) {
            Ok(saved) => {
                self.config = saved;
                self.config_error = None;
                self.regroup();
                self.recheck();
                if notes.is_empty() {
                    Reply::ok("settings saved")
                } else {
                    Reply::ok(format!("settings saved ({})", notes.join("; ")))
                }
            }
            Err(e) => Reply::err(e),
        }
    }

    /// Saves one wallpaper's own values and reloads its renders.
    fn set_options(&mut self, wallpaper: PathBuf, values: crate::state::WallpaperValues) -> Reply {
        let defs = match self.library_defs(&wallpaper) {
            Ok(d) => d,
            Err(e) => return Reply::err(e),
        };
        let o = crate::rules::clean_values(&defs, values);
        if o.is_default() {
            self.state.options.remove(&wallpaper);
        } else {
            self.state.options.insert(wallpaper, o);
        }
        let saved = self.save_state();
        self.regroup();
        match saved {
            Ok(()) => Reply::ok("options saved"),
            Err(e) => Reply::err(e),
        }
    }

    fn snapshot(&mut self, screen: &str, out: &Path) -> Reply {
        if !out.is_absolute() || out.extension().is_none_or(|e| e != "png") {
            return Reply::err("the output must be an absolute path ending in .png");
        }
        let Some(id) = self.instances().instance_of(screen) else {
            return Reply::err(format!("{screen} shows no wallpaper"));
        };
        match self.decision(screen) {
            Decision::Run => {}
            Decision::Pause(r) => return Reply::err(format!("{screen} is paused: {r}")),
            Decision::Stop(r) => return Reply::err(format!("{screen} is stopped: {r}")),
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

    /// The sender the top panel icon reports menu clicks through.
    pub fn set_tray_sender(&mut self, tx: calloop::channel::Sender<tray::Action>) {
        self.tray_tx = Some(tx);
    }

    /// Shows, updates or removes the top panel icon to match the `tray`
    /// setting and the status. Called once per pass of the event loop, which
    /// only runs when something happened; the icon is sent an update only
    /// when its menu changed.
    pub fn sync_tray(&mut self) {
        if !self.config.tray {
            self.tray_failed = false;
            if let Some(t) = self.tray.take() {
                t.stop();
            }
            return;
        }
        if self.tray.is_none() && (self.tray_failed || self.tray_tx.is_none()) {
            return;
        }
        let model = tray::model(&self.status());
        match self.tray.as_mut() {
            Some(t) => t.set(model),
            None if !self.tray_failed => {
                if let Some(tx) = self.tray_tx.clone() {
                    self.tray = TrayIcon::start(tx, model);
                    self.tray_failed = self.tray.is_none();
                }
            }
            None => {}
        }
    }

    /// Carries out a click in the top panel icon's menu.
    pub fn on_tray(&mut self, action: tray::Action) {
        match action {
            tray::Action::TogglePause => {
                let req = if self.state.paused {
                    Request::Resume
                } else {
                    Request::Pause
                };
                self.handle(req);
            }
            tray::Action::OpenApp => open_app(),
            tray::Action::Stop => self.quit = true,
        }
    }

    /// Hides every surface and frees the GL objects.
    pub fn shutdown(&mut self) {
        if let Some(t) = self.tray.take() {
            t.stop();
        }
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

/// Starts the Wallpapr window: the `wallpapr-app` beside this binary, or
/// the one on the PATH.
fn open_app() {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("wallpapr-app")))
        .filter(|p| p.is_file());
    let bin = beside.unwrap_or_else(|| "wallpapr-app".into());
    let mut cmd = std::process::Command::new(&bin);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    match crate::process::spawn_clean(&mut cmd) {
        // Reaped when it closes; the window outlives nothing here.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => tracing::warn!("opening {}: {e}", bin.display()),
    }
}
