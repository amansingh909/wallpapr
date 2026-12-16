//! The icon in the top panel's status area (a StatusNotifierItem), with a
//! menu to pause or resume every screen, see what each screen plays, open
//! the app or stop the service.
//!
//! The menu's contents come from the service's status; its clicks come back
//! to the service's event loop as [`Action`]s over a calloop channel. When
//! no tray host is running the service carries on without an icon.

use std::path::{Path, PathBuf};

use calloop::channel::Sender;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;
use wallpapr_ipc::{ScreenStatus, Status};

/// The one-color icon installed into the icon theme.
pub const SYMBOLIC_ICON: &str = "io.github.amansingh909.Wallpapr-symbolic";

/// What a click in the menu asks the service to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    TogglePause,
    OpenApp,
    Stop,
}

/// Everything the menu shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuModel {
    /// Every screen is paused by the user.
    pub paused: bool,
    /// One line per screen, as [`screen_line`] writes it.
    pub screens: Vec<String>,
}

/// "eDP-1: Nissan GT-R35, playing", or "eDP-1: no wallpaper".
pub fn screen_line(s: &ScreenStatus) -> String {
    let state = s.state.as_str();
    let short = if state == "showing" {
        "playing"
    } else if state.starts_with("paused") {
        "paused"
    } else if state.starts_with("stopped") {
        "stopped"
    } else if state.starts_with("failed") {
        "failed"
    } else {
        state
    };
    match (&s.wallpaper, &s.title) {
        (Some(_), Some(title)) => format!("{}: {title}, {short}", s.name),
        (Some(path), None) => {
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            format!("{}: {name}, {short}", s.name)
        }
        (None, _) => format!("{}: no wallpaper", s.name),
    }
}

pub fn model(status: &Status) -> MenuModel {
    MenuModel {
        paused: status.paused,
        screens: status.screens.iter().map(screen_line).collect(),
    }
}

/// The menu's labels, top to bottom, separators left out.
pub fn menu_lines(m: &MenuModel) -> Vec<String> {
    let mut lines = vec![pause_label(m.paused).to_string()];
    lines.extend(m.screens.iter().cloned());
    lines.push("Open Wallpapr".into());
    lines.push("Stop Wallpapr".into());
    lines
}

fn pause_label(paused: bool) -> &'static str {
    if paused {
        "Resume all screens"
    } else {
        "Pause all screens"
    }
}

/// Whether the one-color icon is installed under any of `data_dirs`.
pub fn icon_installed_in(data_dirs: &[PathBuf]) -> bool {
    let rel = Path::new("icons/hicolor/symbolic/apps").join(format!("{SYMBOLIC_ICON}.svg"));
    data_dirs.iter().any(|d| d.join(&rel).is_file())
}

fn data_dirs() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    let mut dirs = Vec::new();
    match var("XDG_DATA_HOME") {
        Some(d) => dirs.push(PathBuf::from(d)),
        None => {
            if let Some(home) = var("HOME") {
                dirs.push(PathBuf::from(home).join(".local/share"));
            }
        }
    }
    let system = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(std::env::split_paths(&system));
    dirs
}

/// The white fallback image for runs where the icon is not installed,
/// as ARGB32 in network byte order.
fn fallback_pixmap() -> Vec<ksni::Icon> {
    let Ok(img) = image::load_from_memory(include_bytes!("../assets/tray-48.png")) else {
        return Vec::new();
    };
    let img = img.to_rgba8();
    let data = img
        .pixels()
        .flat_map(|p| [p[3], p[0], p[1], p[2]])
        .collect();
    vec![ksni::Icon {
        width: img.width() as i32,
        height: img.height() as i32,
        data,
    }]
}

struct Tray {
    model: MenuModel,
    tx: Sender<Action>,
    icon_name: String,
    pixmap: Vec<ksni::Icon>,
}

impl Tray {
    fn item(label: String, action: Action) -> ksni::MenuItem<Self> {
        StandardItem {
            label,
            activate: Box::new(move |t: &mut Self| {
                let _ = t.tx.send(action);
            }),
            ..Default::default()
        }
        .into()
    }
}

impl ksni::Tray for Tray {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "wallpapr".into()
    }

    fn title(&self) -> String {
        "Wallpapr".into()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn icon_name(&self) -> String {
        self.icon_name.clone()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.pixmap.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "Wallpapr".into(),
            description: if self.model.paused {
                "Paused".into()
            } else {
                String::new()
            },
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let mut items = vec![
            Self::item(pause_label(self.model.paused).into(), Action::TogglePause),
            ksni::MenuItem::Separator,
        ];
        for line in &self.model.screens {
            items.push(Self::item(line.clone(), Action::OpenApp));
        }
        if !self.model.screens.is_empty() {
            items.push(ksni::MenuItem::Separator);
        }
        items.push(Self::item("Open Wallpapr".into(), Action::OpenApp));
        items.push(Self::item("Stop Wallpapr".into(), Action::Stop));
        items
    }
}

/// The running icon.
pub struct TrayIcon {
    handle: Handle<Tray>,
    shown: MenuModel,
}

impl TrayIcon {
    /// Shows the icon. None, logged, when there is no session bus or the
    /// tray service cannot start.
    pub fn start(tx: Sender<Action>, model: MenuModel) -> Option<TrayIcon> {
        let installed = icon_installed_in(&data_dirs());
        let tray = Tray {
            model: model.clone(),
            tx,
            icon_name: if installed {
                SYMBOLIC_ICON.into()
            } else {
                String::new()
            },
            pixmap: if installed {
                Vec::new()
            } else {
                fallback_pixmap()
            },
        };
        match tray.spawn() {
            Ok(handle) => Some(TrayIcon {
                handle,
                shown: model,
            }),
            Err(e) => {
                tracing::warn!("no icon in the top panel: {e}");
                None
            }
        }
    }

    /// Updates the menu when what it shows changed.
    pub fn set(&mut self, model: MenuModel) {
        if model != self.shown {
            self.shown = model.clone();
            self.handle.update(move |t| t.model = model);
        }
    }

    pub fn stop(self) {
        self.handle.shutdown().wait();
    }
}
