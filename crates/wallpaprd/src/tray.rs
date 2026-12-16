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

/// One row of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A label and what clicking it does.
    Item(String, Action),
    Separator,
}

/// The menu, top to bottom.
pub fn menu_entries(m: &MenuModel) -> Vec<Entry> {
    let mut entries = vec![
        Entry::Item(pause_label(m.paused).into(), Action::TogglePause),
        Entry::Separator,
    ];
    for line in &m.screens {
        entries.push(Entry::Item(line.clone(), Action::OpenApp));
    }
    if !m.screens.is_empty() {
        entries.push(Entry::Separator);
    }
    entries.push(Entry::Item("Open Wallpapr".into(), Action::OpenApp));
    entries.push(Entry::Item("Stop Wallpapr".into(), Action::Stop));
    entries
}

/// A label as DBusMenu should show it: it reads one underscore as a
/// keyboard mnemonic, so each is doubled.
pub fn menu_label(text: &str) -> String {
    text.replace('_', "__")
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
        menu_entries(&self.model)
            .into_iter()
            .map(|e| match e {
                Entry::Separator => ksni::MenuItem::Separator,
                Entry::Item(label, action) => StandardItem {
                    label: menu_label(&label),
                    activate: Box::new(move |t: &mut Self| {
                        let _ = t.tx.send(action);
                    }),
                    ..Default::default()
                }
                .into(),
            })
            .collect()
    }
}

/// The running icon.
pub struct TrayIcon {
    handle: Handle<Tray>,
    shown: MenuModel,
}

impl TrayIcon {
    /// Shows the icon. When no panel is ready yet (as at login, when the
    /// service starts before the panel's status area), the icon is set up
    /// anyway and appears once the panel's tray host does. None, logged,
    /// only when the session bus is not available.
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
        match tray.assume_sni_available(true).spawn() {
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
