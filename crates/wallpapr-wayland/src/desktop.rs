//! Screens and one background layer surface per screen.

use anyhow::{Context as _, anyhow};
use khronos_egl as egl;
use smithay_client_toolkit::compositor::{
    CompositorHandler, CompositorState, FrameCallbackData, Region,
};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure, SurfaceKind,
};
use smithay_client_toolkit::{delegate_registry, registry_handlers};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_output::{self, Transform, WlOutput};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_egl::WlEglSurface;
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::{
    self, ExtForeignToplevelHandleV1,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::{
    self, ExtForeignToplevelListV1,
};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

use crate::closing::ClosingWindows;
use crate::cosmic::overlap_notify::zcosmic_overlap_notification_v1::{
    self, ZcosmicOverlapNotificationV1,
};
use crate::cosmic::overlap_notify::zcosmic_overlap_notify_v1::ZcosmicOverlapNotifyV1;
use crate::cosmic::toplevel_info::zcosmic_toplevel_handle_v1::{self, ZcosmicToplevelHandleV1};
use crate::cosmic::toplevel_info::zcosmic_toplevel_info_v1::{self, ZcosmicToplevelInfoV1};
use crate::gl::WindowGl;
use crate::overlap::{OverlapTracker, Rect, covered_fraction};
use crate::windows::{ScreenWindows, WindowTracker};

/// Something that happened on the desktop.
#[derive(Debug, Clone, PartialEq)]
pub enum DesktopEvent {
    ScreenAdded(String),
    ScreenRemoved(String),
    /// A screen's pixel size changed.
    ScreenResized(String, (u32, u32)),
    /// A shown screen may draw again.
    FrameDone(String),
    /// The fraction of a shown screen that windows hide.
    CoverageChanged(String, f32),
    /// The compositor closed a screen's surface; it is hidden now.
    SurfaceClosed(String),
    /// A window became or stopped being fullscreen, maximized or focused,
    /// or moved between screens.
    WindowsChanged,
}

/// A screen as the service sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenInfo {
    pub name: String,
    /// Pixels.
    pub size: (u32, u32),
    pub scale: f64,
}

/// `logical * scale_120 / 120`, rounded, at least 1x1.
pub fn buffer_size(logical: (u32, u32), scale_120: u32) -> (u32, u32) {
    let f = |v: u32| (((v as u64 * scale_120 as u64 + 60) / 120) as u32).max(1);
    (f(logical.0), f(logical.1))
}

struct Shown {
    layer: LayerSurface,
    overlap: Option<ZcosmicOverlapNotificationV1>,
    fractional: Option<WpFractionalScaleV1>,
    viewport: Option<WpViewport>,
    window: Option<WlEglSurface>,
    egl: Option<egl::Surface>,
    /// Logical size from the last configure.
    logical: Option<(u32, u32)>,
    buffer: (u32, u32),
    awaiting_frame: bool,
    opaque: bool,
    /// A 1x1 see-through buffer stretched over the screen: the screen shows
    /// what is below, and overlap reports keep coming.
    parked: bool,
    /// A frame has been shown, so overlap reports can be asked for.
    presented: bool,
}

struct Screen {
    output: WlOutput,
    name: String,
    /// Preferred fractional scale times 120, when the compositor sends one.
    fractional_120: Option<u32>,
    shown: Option<Shown>,
    tracker: OverlapTracker,
    /// The covered fraction last reported, and whether it may have changed.
    coverage: f32,
    coverage_dirty: bool,
}

pub struct Desktop {
    /// First, so EGL is torn down while the Wayland display still lives.
    gl: WindowGl,
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    fractional: Option<WpFractionalScaleManagerV1>,
    viewporter: Option<WpViewporter>,
    /// Window list handles by id: open windows, and closed ones kept until
    /// no overlap report can still name them (see `ClosingWindows`).
    handles: std::collections::HashMap<u32, ExtForeignToplevelHandleV1>,
    closing: ClosingWindows,
    _toplevel_list: Option<ExtForeignToplevelListV1>,
    overlap_notify: Option<ZcosmicOverlapNotifyV1>,
    toplevel_info: Option<ZcosmicToplevelInfoV1>,
    /// Per-window info objects, by the window list handle's id.
    window_info: std::collections::HashMap<u32, ZcosmicToplevelHandleV1>,
    windows: WindowTracker,
    windows_dirty: bool,
    /// Each window's app id, by the window list handle's id.
    app_ids: std::collections::HashMap<u32, String>,
    /// Windows of this app count for nothing (see `ignore_app`).
    ignored_app: Option<String>,
    qh: QueueHandle<Desktop>,
    screens: Vec<Screen>,
    events: Vec<DesktopEvent>,
    /// Last, so the display outlives everything above.
    _conn: Connection,
}

/// Connects to the compositor, binds what Wallpapr needs and makes the GL
/// context, current without a surface. Screens are known on return.
pub fn connect() -> anyhow::Result<(Connection, EventQueue<Desktop>, Desktop)> {
    let conn = Connection::connect_to_env().context("connecting to Wayland")?;
    let (globals, mut queue) = registry_queue_init::<Desktop>(&conn)?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("zwlr_layer_shell_v1")?;
    let outputs = OutputState::new(&globals, &qh);
    let fractional = globals
        .bind::<WpFractionalScaleManagerV1, _, _>(&qh, 1..=1, ())
        .ok();
    let viewporter = globals.bind::<WpViewporter, _, _>(&qh, 1..=1, ()).ok();
    // Overlap reports and window info both name windows by these handles.
    // Bound here and not through the toolkit, which destroys a handle as
    // soon as its window closes (see `ClosingWindows`).
    let toplevel_list = globals
        .bind::<ExtForeignToplevelListV1, _, _>(&qh, 1..=1, ())
        .ok();
    let overlap_notify = globals
        .bind::<ZcosmicOverlapNotifyV1, _, _>(&qh, 1..=1, ())
        .ok();
    let toplevel_info = globals
        .bind::<ZcosmicToplevelInfoV1, _, _>(&qh, 2..=2, ())
        .ok();
    let wl_display = conn.backend().display_ptr() as *mut std::ffi::c_void;
    let gl = WindowGl::new(wl_display)?;
    let mut desktop = Desktop {
        gl,
        registry: RegistryState::new(&globals),
        outputs,
        compositor,
        layer_shell,
        fractional,
        viewporter,
        handles: std::collections::HashMap::new(),
        closing: ClosingWindows::default(),
        _toplevel_list: toplevel_list,
        overlap_notify,
        toplevel_info,
        window_info: std::collections::HashMap::new(),
        windows: WindowTracker::default(),
        windows_dirty: false,
        app_ids: std::collections::HashMap::new(),
        ignored_app: None,
        qh,
        screens: Vec::new(),
        events: Vec::new(),
        _conn: conn.clone(),
    };
    queue.roundtrip(&mut desktop)?;
    queue.roundtrip(&mut desktop)?;
    Ok((conn, queue, desktop))
}

fn mode_size(info: &smithay_client_toolkit::output::OutputInfo) -> Option<(u32, u32)> {
    let m = info
        .modes
        .iter()
        .find(|m| m.current)
        .or(info.modes.first())?;
    let (w, h) = (m.dimensions.0.max(1) as u32, m.dimensions.1.max(1) as u32);
    Some(match info.transform {
        Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270 => (h, w),
        _ => (w, h),
    })
}

impl Desktop {
    fn index(&self, name: &str) -> Option<usize> {
        self.screens.iter().position(|s| s.name == name)
    }

    fn scale_120(&self, s: &Screen) -> u32 {
        match (s.fractional_120, &self.viewporter) {
            (Some(f), Some(_)) => f.max(1),
            _ => {
                let int = self
                    .outputs
                    .info(&s.output)
                    .map_or(1, |i| i.scale_factor.max(1));
                int as u32 * 120
            }
        }
    }

    /// The screens with their pixel sizes.
    pub fn screens(&self) -> Vec<ScreenInfo> {
        self.screens
            .iter()
            .map(|s| {
                let scale_120 = self.scale_120(s);
                let size = match &s.shown {
                    Some(sh) if sh.logical.is_some() && !sh.parked => sh.buffer,
                    _ => self
                        .outputs
                        .info(&s.output)
                        .and_then(|i| mode_size(&i))
                        .unwrap_or((1, 1)),
                };
                ScreenInfo {
                    name: s.name.clone(),
                    size,
                    scale: scale_120 as f64 / 120.0,
                }
            })
            .collect()
    }

    pub fn is_shown(&self, name: &str) -> bool {
        self.index(name)
            .is_some_and(|i| self.screens[i].shown.is_some())
    }

    /// Puts a background surface on a screen. `opaque` tells the
    /// compositor nothing below shows through.
    pub fn show(&mut self, name: &str, opaque: bool) -> anyhow::Result<()> {
        let i = self
            .index(name)
            .ok_or_else(|| anyhow!("no screen {name}"))?;
        if let Some(sh) = self.screens[i].shown.as_mut() {
            sh.opaque = opaque;
            if std::mem::take(&mut sh.parked) {
                self.resize(i);
            }
            return Ok(());
        }
        let surface = self.compositor.create_surface(&self.qh);
        let fractional = match (&self.fractional, &self.viewporter) {
            (Some(m), Some(_)) => {
                Some(m.get_fractional_scale(&surface, &self.qh, name.to_string()))
            }
            _ => None,
        };
        let viewport = self
            .viewporter
            .as_ref()
            .map(|v| v.get_viewport(&surface, &self.qh, ()));
        let empty = Region::new(&self.compositor).context("wl_region")?;
        surface.set_input_region(Some(empty.wl_region()));
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            surface,
            Layer::Background,
            Some("wallpapr"),
            Some(&self.screens[i].output),
        );
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(0, 0);
        layer.commit();
        self.screens[i].shown = Some(Shown {
            layer,
            overlap: None,
            fractional,
            viewport,
            window: None,
            egl: None,
            logical: None,
            buffer: (1, 1),
            awaiting_frame: false,
            opaque,
            parked: false,
            presented: false,
        });
        Ok(())
    }

    /// Leaves a see-through placeholder on a screen in place of a
    /// wallpaper, so what is below shows and the screen's overlap reports
    /// keep coming. Its 1x1 buffer is drawn once, see-through, after the
    /// next configure (`is_ready`). Needs the viewporter; without it the
    /// screen is hidden instead and `false` comes back.
    pub fn park(&mut self, name: &str) -> anyhow::Result<bool> {
        if self.viewporter.is_none() {
            self.hide(name);
            return Ok(false);
        }
        if self.is_parked(name) {
            return Ok(true);
        }
        self.show(name, false)?;
        let i = self
            .index(name)
            .ok_or_else(|| anyhow!("no screen {name}"))?;
        if let Some(sh) = self.screens[i].shown.as_mut()
            && !sh.parked
        {
            sh.parked = true;
            sh.opaque = false;
            self.resize(i);
        }
        Ok(true)
    }

    /// The screen shows a placeholder from `park`.
    pub fn is_parked(&self, name: &str) -> bool {
        self.index(name)
            .and_then(|i| self.screens[i].shown.as_ref())
            .is_some_and(|sh| sh.parked)
    }

    /// Removes a screen's background surface.
    pub fn hide(&mut self, name: &str) {
        if let Some(i) = self.index(name)
            && let Some(sh) = self.screens[i].shown.take()
        {
            self.drop_shown(sh);
            self.screens[i].tracker.clear();
            self.screens[i].coverage_dirty = true;
            self.screen_stopped_reporting(name);
        }
    }

    fn drop_shown(&self, mut sh: Shown) {
        if let Some(o) = sh.overlap.take() {
            o.destroy();
        }
        // The EGL surface goes before the wl_egl_window and the wl_surface.
        if let Some(s) = sh.egl.take() {
            self.gl.destroy_surface(s);
        }
        drop(sh.window.take());
        if let Some(f) = sh.fractional.take() {
            f.destroy();
        }
        if let Some(v) = sh.viewport.take() {
            v.destroy();
        }
        drop(sh.layer);
    }

    /// Configured and not waiting for a frame callback.
    /// Whether the screen's surface has shown a frame since it was made.
    pub fn has_presented(&self, name: &str) -> bool {
        self.index(name)
            .and_then(|i| self.screens[i].shown.as_ref())
            .is_some_and(|sh| sh.presented)
    }

    pub fn is_ready(&self, name: &str) -> bool {
        self.index(name)
            .and_then(|i| self.screens[i].shown.as_ref())
            .is_some_and(|sh| sh.egl.is_some() && !sh.awaiting_frame)
    }

    pub fn gl(&self) -> &glow::Context {
        self.gl.gl()
    }

    /// Makes a shown screen's surface current and returns its pixel size.
    pub fn make_current(&mut self, name: &str) -> anyhow::Result<(u32, u32)> {
        let i = self
            .index(name)
            .ok_or_else(|| anyhow!("no screen {name}"))?;
        let sh = self.screens[i]
            .shown
            .as_ref()
            .ok_or_else(|| anyhow!("{name} is not shown"))?;
        let surface = sh
            .egl
            .ok_or_else(|| anyhow!("{name} is not configured yet"))?;
        self.gl.make_current(Some(surface))?;
        Ok(sh.buffer)
    }

    /// Makes the context current without a surface, for loading and for
    /// drawing into canvases.
    pub fn make_current_none(&mut self) -> anyhow::Result<()> {
        self.gl.make_current(None)
    }

    /// Shows what was drawn on a screen: asks for a frame callback and
    /// swaps. The screen is not ready again until the callback comes.
    pub fn present(&mut self, name: &str) -> anyhow::Result<()> {
        let i = self
            .index(name)
            .ok_or_else(|| anyhow!("no screen {name}"))?;
        let sh = self.screens[i]
            .shown
            .as_mut()
            .ok_or_else(|| anyhow!("{name} is not shown"))?;
        let surface = sh
            .egl
            .ok_or_else(|| anyhow!("{name} is not configured yet"))?;
        let wl = sh.layer.wl_surface().clone();
        wl.frame(&self.qh, FrameCallbackData(wl.clone()));
        self.gl.swap(surface)?;
        // Only a swap that went through commits the frame request; after a
        // failed one the screen stays ready so the next frame retries.
        sh.awaiting_frame = true;
        sh.presented = true;
        // COSMIC attaches overlap reports only to a surface that has shown
        // a frame, so the request waits for the first one.
        if sh.overlap.is_none()
            && let (Some(n), SurfaceKind::Wlr(wlr)) = (&self.overlap_notify, sh.layer.kind())
        {
            sh.overlap = Some(n.notify_on_overlap(wlr, &self.qh, name.to_string()));
        }
        Ok(())
    }

    /// The current surface's back buffer, top row first. Call before
    /// [`Desktop::present`].
    pub fn read_back(&self, size: (u32, u32)) -> image::RgbaImage {
        self.gl.read_back(size.0, size.1)
    }

    /// The DRM node EGL renders on.
    pub fn gpu_node(&self) -> Option<String> {
        self.gl.gpu_node()
    }

    pub fn gl_error(&self) -> Option<u32> {
        self.gl.error()
    }

    /// Makes every window of this app (Wallpapr's own) count for nothing:
    /// it never covers a screen, is never the focused or maximized window.
    pub fn ignore_app(&mut self, app_id: &str) {
        self.ignored_app = Some(app_id.to_string());
        let ids: Vec<(u32, bool)> = self
            .app_ids
            .iter()
            .map(|(id, a)| (*id, a == app_id))
            .collect();
        for (id, own) in ids {
            self.windows.ignore(id, own);
        }
        self.windows_changed();
    }

    /// Every open window's app id, and whether it counts for nothing.
    pub fn window_apps(&self) -> Vec<(String, bool)> {
        let mut apps: Vec<(String, bool)> = self
            .app_ids
            .iter()
            .map(|(id, a)| (a.clone(), self.windows.is_ignored(*id)))
            .collect();
        apps.sort();
        apps
    }

    fn app_id(&mut self, id: u32, app_id: String) {
        let own = self.ignored_app.as_deref() == Some(app_id.as_str());
        self.app_ids.insert(id, app_id);
        if own != self.windows.is_ignored(id) {
            self.windows.ignore(id, own);
            self.windows_changed();
        }
    }

    /// Window facts and coverage need working out again.
    fn windows_changed(&mut self) {
        self.windows_dirty = true;
        for s in &mut self.screens {
            s.coverage_dirty = true;
        }
    }

    /// Whether the compositor reports what overlaps a surface.
    pub fn has_overlap_notify(&self) -> bool {
        self.overlap_notify.is_some()
    }

    /// The fraction of a shown screen that windows hide.
    pub fn coverage(&self, name: &str) -> f32 {
        self.index(name).map_or(0.0, |i| self.fraction(i))
    }

    fn fraction(&self, i: usize) -> f32 {
        let s = &self.screens[i];
        match s.shown.as_ref().and_then(|sh| sh.logical) {
            Some(logical) => covered_fraction(
                logical,
                &s.tracker.rects_except(&|id| self.windows.is_ignored(id)),
            ),
            None => 0.0,
        }
    }

    /// Whether the compositor reports window states (COSMIC does).
    pub fn has_window_info(&self) -> bool {
        self.toplevel_info.is_some()
    }

    /// What windows are doing on a screen. While the screen shows a
    /// surface with overlap reports, only windows those reports place on it
    /// count, so windows on other workspaces do not.
    pub fn window_facts(&self, screen: &str) -> ScreenWindows {
        match self.index(screen).map(|i| &self.screens[i]) {
            Some(s) if s.shown.as_ref().is_some_and(|sh| sh.overlap.is_some()) => {
                let tracker = &s.tracker;
                self.windows
                    .facts_where(screen, &|id| tracker.has_toplevel(id))
            }
            _ => self.windows.facts(screen),
        }
    }

    /// Asks for the window state object of every window not yet followed.
    fn follow_windows(&mut self) {
        // COSMIC sends the info object's `done` only after windows were
        // asked for, so they are asked for as soon as they are listed.
        let Some(info) = self.toplevel_info.clone() else {
            return;
        };
        let new: Vec<(u32, ExtForeignToplevelHandleV1)> = self
            .handles
            .iter()
            .filter(|(id, _)| !self.closing.is_closing(**id) && !self.window_info.contains_key(*id))
            .map(|(id, h)| (*id, h.clone()))
            .collect();
        for (id, handle) in new {
            let obj = info.get_cosmic_toplevel(&handle, &self.qh, id);
            self.window_info.insert(id, obj);
        }
    }

    fn window_closed(&mut self, id: u32) {
        let mut on = Vec::new();
        for s in &mut self.screens {
            // A tracker is cleared whenever its screen's report object
            // goes, so this names only screens still reporting.
            if s.tracker.has_toplevel(id) {
                on.push(s.name.clone());
            }
            s.tracker.toplevel_closed(id);
            s.coverage_dirty = true;
        }
        if let Some(obj) = self.window_info.remove(&id) {
            obj.destroy();
        }
        self.windows.closed(id);
        self.app_ids.remove(&id);
        self.windows_dirty = true;
        self.closing.closed(id, on, std::time::Instant::now());
    }

    fn release_handle(&mut self, id: u32) {
        if let Some(h) = self.handles.remove(&id) {
            h.destroy();
        }
    }

    /// A screen's report object went: events still on their way to it are
    /// dropped unread, so closed windows stop waiting on it.
    fn screen_stopped_reporting(&mut self, name: &str) {
        self.closing.screen_done(name, std::time::Instant::now());
    }

    fn screen_of_output(&self, output: &WlOutput) -> Option<String> {
        self.screens
            .iter()
            .find(|s| &s.output == output)
            .map(|s| s.name.clone())
    }

    /// Events since the last call, ending with one `CoverageChanged` for
    /// each screen whose covered fraction changed and one `WindowsChanged`
    /// when any window state changed.
    pub fn take_events(&mut self) -> Vec<DesktopEvent> {
        for id in self.closing.due(std::time::Instant::now()) {
            self.release_handle(id);
        }
        if std::mem::take(&mut self.windows_dirty) {
            self.events.push(DesktopEvent::WindowsChanged);
        }
        for i in 0..self.screens.len() {
            if !self.screens[i].coverage_dirty {
                continue;
            }
            self.screens[i].coverage_dirty = false;
            let f = self.fraction(i);
            if (f - self.screens[i].coverage).abs() > 1e-4 {
                self.screens[i].coverage = f;
                let name = self.screens[i].name.clone();
                self.events.push(DesktopEvent::CoverageChanged(name, f));
            }
        }
        std::mem::take(&mut self.events)
    }

    /// Applies a configure or scale change to a shown screen's buffer.
    fn resize(&mut self, i: usize) {
        let scale_120 = self.scale_120(&self.screens[i]);
        let int_scale = (scale_120 / 120).max(1) as i32;
        let fractional = self.screens[i].fractional_120.is_some() && self.viewporter.is_some();
        let name = self.screens[i].name.clone();
        let Some(sh) = self.screens[i].shown.as_mut() else {
            return;
        };
        let Some(logical) = sh.logical else {
            return;
        };
        let parked = sh.parked && sh.viewport.is_some();
        let buffer = if parked {
            (1, 1)
        } else if fractional {
            buffer_size(logical, scale_120)
        } else {
            (
                logical.0.max(1) * int_scale as u32,
                logical.1.max(1) * int_scale as u32,
            )
        };
        let wl = sh.layer.wl_surface().clone();
        match sh.viewport.as_ref() {
            Some(vp) if parked || fractional => {
                wl.set_buffer_scale(1);
                vp.set_destination(logical.0 as i32, logical.1 as i32);
            }
            vp => {
                wl.set_buffer_scale(int_scale);
                if let Some(vp) = vp {
                    // -1, -1 takes the destination away again.
                    vp.set_destination(-1, -1);
                }
            }
        }
        if sh.opaque {
            if let Ok(r) = Region::new(&self.compositor) {
                r.add(0, 0, logical.0 as i32, logical.1 as i32);
                wl.set_opaque_region(Some(r.wl_region()));
            }
        } else {
            wl.set_opaque_region(None);
        }
        let changed = buffer != sh.buffer || sh.window.is_none();
        match &sh.window {
            Some(w) => w.resize(buffer.0 as i32, buffer.1 as i32, 0, 0),
            None => match WlEglSurface::new(wl.id(), buffer.0 as i32, buffer.1 as i32) {
                Ok(w) => match self.gl.create_surface(&w) {
                    Ok(s) => {
                        if let Err(e) = self.gl.no_vsync(s) {
                            tracing::warn!("{name}: {e:#}");
                        }
                        sh.window = Some(w);
                        sh.egl = Some(s);
                    }
                    Err(e) => tracing::error!("{name}: {e:#}"),
                },
                Err(e) => tracing::error!("{name}: wl_egl_window: {e}"),
            },
        }
        sh.buffer = buffer;
        // A new size gets a fresh frame right away.
        sh.awaiting_frame = false;
        // A placeholder's 1x1 buffer is not a new screen size (`screens`
        // reports the mode size while parked), so it does not regroup.
        if changed && !parked {
            self.events.push(DesktopEvent::ScreenResized(name, buffer));
        }
    }

    fn screen_of_surface(&self, surface: &WlSurface) -> Option<usize> {
        self.screens.iter().position(|s| {
            s.shown
                .as_ref()
                .is_some_and(|sh| sh.layer.wl_surface() == surface)
        })
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        let shown: Vec<Shown> = self
            .screens
            .iter_mut()
            .filter_map(|s| s.shown.take())
            .collect();
        for sh in shown {
            self.drop_shown(sh);
        }
    }
}

impl CompositorHandler for Desktop {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &WlSurface,
        _: i32,
    ) {
        if let Some(i) = self.screen_of_surface(surface) {
            self.resize(i);
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        if let Some(i) = self.screen_of_surface(surface) {
            let name = self.screens[i].name.clone();
            if let Some(sh) = self.screens[i].shown.as_mut() {
                sh.awaiting_frame = false;
            }
            self.events.push(DesktopEvent::FrameDone(name));
        }
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl OutputHandler for Desktop {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        let Some(name) = self.outputs.info(&output).and_then(|i| i.name) else {
            tracing::warn!("a screen without a name is ignored");
            return;
        };
        if self.index(&name).is_some() {
            return;
        }
        self.screens.push(Screen {
            output,
            name: name.clone(),
            fractional_120: None,
            shown: None,
            tracker: OverlapTracker::default(),
            coverage: 0.0,
            coverage_dirty: false,
        });
        self.events.push(DesktopEvent::ScreenAdded(name));
    }

    fn update_output(&mut self, conn: &Connection, qh: &QueueHandle<Self>, output: WlOutput) {
        match self.screens.iter().position(|s| s.output == output) {
            None => self.new_output(conn, qh, output),
            Some(i) if self.screens[i].shown.is_none() => {
                if let Some(size) = self.outputs.info(&output).and_then(|i| mode_size(&i)) {
                    let name = self.screens[i].name.clone();
                    self.events.push(DesktopEvent::ScreenResized(name, size));
                }
            }
            Some(_) => {}
        }
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        if let Some(i) = self.screens.iter().position(|s| s.output == output) {
            let s = self.screens.remove(i);
            if let Some(sh) = s.shown {
                self.drop_shown(sh);
            }
            self.windows.screen_removed(&s.name);
            self.windows_dirty = true;
            self.screen_stopped_reporting(&s.name);
            self.events.push(DesktopEvent::ScreenRemoved(s.name));
        }
    }
}

impl LayerShellHandler for Desktop {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if let Some(i) = self.screen_of_surface(layer.wl_surface()) {
            let name = self.screens[i].name.clone();
            if let Some(sh) = self.screens[i].shown.take() {
                self.drop_shown(sh);
            }
            // Like hide(): what overlapped the old surface no longer counts.
            self.screens[i].tracker.clear();
            self.screens[i].coverage = 0.0;
            self.screens[i].coverage_dirty = false;
            self.screen_stopped_reporting(&name);
            self.events.push(DesktopEvent::SurfaceClosed(name));
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(i) = self.screen_of_surface(layer.wl_surface()) else {
            return;
        };
        let (mut w, mut h) = configure.new_size;
        if w == 0 || h == 0 {
            let logical = self
                .outputs
                .info(&self.screens[i].output)
                .and_then(|info| info.logical_size)
                .unwrap_or((1, 1));
            (w, h) = (logical.0.max(1) as u32, logical.1.max(1) as u32);
        }
        if let Some(sh) = self.screens[i].shown.as_mut() {
            sh.logical = Some((w, h));
        }
        self.resize(i);
    }
}

impl Dispatch<WpFractionalScaleV1, String> for Desktop {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        name: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && let Some(i) = state.index(name)
            && state.screens[i].fractional_120 != Some(scale)
        {
            state.screens[i].fractional_120 = Some(scale);
            state.resize(i);
        }
    }
}

impl Dispatch<ZcosmicOverlapNotificationV1, String> for Desktop {
    fn event(
        state: &mut Self,
        _: &ZcosmicOverlapNotificationV1,
        event: zcosmic_overlap_notification_v1::Event,
        name: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(i) = state.index(name) else {
            return;
        };
        let now = std::time::Instant::now();
        let t = &mut state.screens[i].tracker;
        use zcosmic_overlap_notification_v1::Event as E;
        match event {
            E::ToplevelEnter {
                toplevel,
                x,
                y,
                width,
                height,
            } => {
                let id = toplevel.id().protocol_id();
                // A closed window is waited on, never counted as covering.
                if !state.closing.entered(id, name, now) {
                    t.toplevel_enter(
                        id,
                        Rect {
                            x,
                            y,
                            w: width,
                            h: height,
                        },
                    );
                }
            }
            E::ToplevelLeave { toplevel } => {
                let id = toplevel.id().protocol_id();
                t.toplevel_leave(id);
                state.closing.left(id, name, now);
            }
            E::LayerEnter {
                identifier,
                layer,
                x,
                y,
                width,
                height,
                ..
            } => {
                let layer = match layer {
                    WEnum::Value(v) => u32::from(v),
                    WEnum::Unknown(u) => u,
                };
                t.layer_enter(
                    &identifier,
                    layer,
                    Rect {
                        x,
                        y,
                        w: width,
                        h: height,
                    },
                );
            }
            E::LayerLeave { identifier } => t.layer_leave(&identifier),
        }
        state.screens[i].coverage_dirty = true;
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Desktop {
    fn event(
        state: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            state.handles.insert(toplevel.id().protocol_id(), toplevel);
            state.follow_windows();
        }
    }

    wayland_client::event_created_child!(Desktop, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Desktop {
    fn event(
        state: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = handle.id().protocol_id();
        match event {
            ext_foreign_toplevel_handle_v1::Event::Closed => state.window_closed(id),
            ext_foreign_toplevel_handle_v1::Event::AppId { app_id } => state.app_id(id, app_id),
            _ => {}
        }
    }
}

impl Dispatch<ZcosmicToplevelInfoV1, ()> for Desktop {
    fn event(
        state: &mut Self,
        _: &ZcosmicToplevelInfoV1,
        event: zcosmic_toplevel_info_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zcosmic_toplevel_info_v1::Event::Done = event {
            state.follow_windows();
        }
    }

    wayland_client::event_created_child!(Desktop, ZcosmicToplevelInfoV1, [
        zcosmic_toplevel_info_v1::EVT_TOPLEVEL_OPCODE => (ZcosmicToplevelHandleV1, u32::MAX)
    ]);
}

impl Dispatch<ZcosmicToplevelHandleV1, u32> for Desktop {
    fn event(
        state: &mut Self,
        _: &ZcosmicToplevelHandleV1,
        event: zcosmic_toplevel_handle_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zcosmic_toplevel_handle_v1::Event as E;
        match event {
            E::State { state: raw } => {
                let states: Vec<u32> = raw
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
                    .collect();
                state.windows.state(*id, &states);
            }
            E::OutputEnter { output } => {
                if let Some(name) = state.screen_of_output(&output) {
                    state.windows.output_enter(*id, &name);
                }
            }
            E::OutputLeave { output } => {
                if let Some(name) = state.screen_of_output(&output) {
                    state.windows.output_leave(*id, &name);
                }
            }
            E::Closed => state.windows.closed(*id),
            _ => return,
        }
        state.windows_dirty = true;
    }
}

wayland_client::delegate_noop!(Desktop: ignore ZcosmicOverlapNotifyV1);
wayland_client::delegate_noop!(Desktop: ignore WpFractionalScaleManagerV1);
wayland_client::delegate_noop!(Desktop: ignore WpViewporter);
wayland_client::delegate_noop!(Desktop: ignore WpViewport);

// Compositor, output and layer shell events go to the toolkit's handlers.
smithay_client_toolkit::delegate_dispatch2!(Desktop);
delegate_registry!(Desktop);

impl ProvidesRegistryState for Desktop {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}
