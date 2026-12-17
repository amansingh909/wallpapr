//! Messages between `wallpaprd` and its clients over a Unix socket: one
//! JSON request line and one JSON reply line per connection.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The app window's id, which the desktop reports for its windows.
pub const APP_ID: &str = "io.github.amansingh909.Wallpapr";

/// The longest request line accepted.
pub const MAX_REQUEST: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("XDG_RUNTIME_DIR is not set")]
    NoRuntimeDir,
    #[error("wallpaprd is not running")]
    NotRunning,
    #[error("wallpaprd is already running ({0})")]
    AlreadyRunning(PathBuf),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("bad message: {0}")]
    Protocol(String),
}

/// What a client asks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    Status,
    Set {
        wallpaper: String,
        screen: Option<String>,
    },
    Clear {
        screen: Option<String>,
    },
    Pause,
    Resume,
    Reload,
    List,
    Snapshot {
        screen: String,
        out: PathBuf,
    },
    Quit,
    /// The current settings.
    Settings,
    /// Validates, saves and applies the settings.
    SetSettings {
        settings: Settings,
    },
    /// One wallpaper's own values: particle speed and size, effect sizes
    /// and options. The complete set, not a change to the saved one.
    SetOptions {
        wallpaper: PathBuf,
        values: WallpaperValues,
    },
    /// Saves a preset, replacing one with the same name.
    SavePreset {
        wallpaper: PathBuf,
        preset: Preset,
    },
    DeletePreset {
        wallpaper: PathBuf,
        name: String,
    },
    /// Renames a preset; refused when another preset has the new name.
    RenamePreset {
        wallpaper: PathBuf,
        from: String,
        to: String,
    },
}

/// One wallpaper's own values. `None`, a missing effect or a missing option
/// means the default: the settings' particle speed and size, an effect at
/// its scene size, an option at its creator's value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperValues {
    pub particle_speed: Option<f32>,
    pub particle_size: Option<f32>,
    /// Each particle effect's size by its name, times `particle_size`.
    pub effect_sizes: BTreeMap<String, f32>,
    /// Options that differ from the creator's values.
    pub options: BTreeMap<String, serde_json::Value>,
}

impl WallpaperValues {
    /// Clamps particle speed to 0.05..=4 and the sizes to 0.1..=4; drops
    /// values that are not numbers and effect sizes of 1 (the default).
    pub fn clean_particles(mut self) -> WallpaperValues {
        let f =
            |v: Option<f32>, lo: f32, hi: f32| v.filter(|x| x.is_finite()).map(|x| x.clamp(lo, hi));
        self.particle_speed = f(self.particle_speed, 0.05, 4.0);
        self.particle_size = f(self.particle_size, 0.1, 4.0);
        self.effect_sizes = std::mem::take(&mut self.effect_sizes)
            .into_iter()
            .filter_map(|(k, v)| f(Some(v), 0.1, 4.0).map(|v| (k, v)))
            .filter(|(_, v)| *v != 1.0)
            .collect();
        self
    }

    /// Nothing differs from the defaults.
    pub fn is_default(&self) -> bool {
        *self == WallpaperValues::default()
    }
}

/// A named set of a wallpaper's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    #[serde(default)]
    pub values: WallpaperValues,
}

/// The control a wallpaper option gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionKind {
    Switch,
    Slider,
    Color,
    Choice,
    TextEntry,
    /// Text the creator wrote between options.
    Label,
    /// A heading for the options after it.
    Group,
    /// A kind Wallpapr cannot change yet (files).
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionChoice {
    pub label: String,
    pub value: String,
}

/// One of a wallpaper's own options, from its project file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OptionInfo {
    pub key: String,
    pub kind: OptionKind,
    pub label: String,
    /// The creator's value: a bool, a number, or text (colors are "r g b").
    pub default: serde_json::Value,
    #[serde(default)]
    pub min: Option<f32>,
    #[serde(default)]
    pub max: Option<f32>,
    #[serde(default)]
    pub step: Option<f32>,
    #[serde(default)]
    pub choices: Vec<OptionChoice>,
    /// When it shows, as the creator wrote it (a small script expression).
    #[serde(default)]
    pub condition: Option<String>,
    /// Something Wallpapr draws reads it. Hidden ones are listed so
    /// conditions can still read their values.
    #[serde(default)]
    pub shown: bool,
}

/// The answer to one request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    pub message: String,
    #[serde(default)]
    pub data: serde_json::Value,
}

impl Reply {
    pub fn ok(message: impl Into<String>) -> Reply {
        Reply {
            ok: true,
            message: message.into(),
            data: serde_json::Value::Null,
        }
    }

    pub fn err(message: impl Into<String>) -> Reply {
        Reply {
            ok: false,
            message: message.into(),
            data: serde_json::Value::Null,
        }
    }

    pub fn with<T: Serialize>(message: impl Into<String>, data: &T) -> Reply {
        Reply {
            ok: true,
            message: message.into(),
            data: serde_json::to_value(data).unwrap_or(serde_json::Value::Null),
        }
    }
}

/// The daemon's state, for `status`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub gpu: String,
    pub paused: bool,
    pub power: String,
    pub cover_pause_available: bool,
    /// The desktop reports which windows are fullscreen, maximized or focused.
    #[serde(default)]
    pub window_info: bool,
    pub config_error: Option<String>,
    /// The presets file could not be read and was set aside.
    #[serde(default)]
    pub presets_error: Option<String>,
    pub screens: Vec<ScreenStatus>,
}

/// One screen in `status`. `state` is `showing`, `paused: <reason>`,
/// `no wallpaper` or `failed: <error>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenStatus {
    pub name: String,
    pub size: (u32, u32),
    pub wallpaper: Option<PathBuf>,
    pub title: Option<String>,
    pub instance: Option<u32>,
    pub state: String,
    pub fps: f32,
    pub load_ms: Option<u32>,
}

/// One wallpaper in `list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub path: PathBuf,
    pub name: String,
    pub title: String,
    pub kind: String,
    pub playable: bool,
    pub reason: Option<String>,
    /// The preview image, when the wallpaper has one.
    #[serde(default)]
    pub preview: Option<PathBuf>,
    /// Screens showing it now.
    #[serde(default)]
    pub screens: Vec<String>,
    /// Its own saved values.
    #[serde(default)]
    pub own: WallpaperValues,
    /// Its own options, in the creator's order.
    #[serde(default)]
    pub options: Vec<OptionInfo>,
    /// Its particle effects by name, each once.
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub presets: Vec<Preset>,
}

/// What happens to a screen when a rule applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Keep running.
    Run,
    /// Freeze; the wallpaper stays loaded.
    Pause,
    /// Unload; the desktop's own background shows.
    Stop,
}

/// What happens on battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatteryAction {
    Run,
    /// Lower frame rate, resolution and particle count.
    Saver,
    Pause,
    Stop,
}

/// Which GPU drivers EGL may load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gpu {
    /// Mesa only: the GPU the desktop uses.
    Integrated,
    /// Let the NVIDIA driver load too.
    Nvidia,
}

/// How wallpapers run in battery saver mode.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BatterySaver {
    pub fps: u32,
    pub render_scale: f32,
    pub max_particles: u32,
}

impl Default for BatterySaver {
    fn default() -> BatterySaver {
        BatterySaver {
            fps: 15,
            render_scale: 0.75,
            max_particles: 1000,
        }
    }
}

/// Every setting: the config file's format and what the app sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Wallpaper Engine's assets folder.
    pub assets: Option<PathBuf>,
    /// Folders of wallpapers, besides the data folder's own library.
    pub library: Vec<PathBuf>,
    pub fps: u32,
    /// Scenes render at this fraction of the screen size on AC.
    pub render_scale: f32,
    pub particles: bool,
    /// Default particle speed: 1.0 is each scene's own.
    pub particle_speed: f32,
    /// Default particle size: 1.0 is each scene's own.
    pub particle_size: f32,
    pub gpu: Gpu,
    /// A window is fullscreen on the screen.
    pub fullscreen: Action,
    /// A window is maximized on the screen.
    pub maximized: Action,
    /// Windows hide at least `covered_fraction` of the screen.
    pub covered: Action,
    pub covered_fraction: f32,
    /// Another app is focused on the screen.
    pub focused: Action,
    /// The focused window is on another screen.
    pub unused_screen: Action,
    pub on_battery: BatteryAction,
    /// Pause on battery below this percent; 0 never pauses.
    pub battery_below: u8,
    pub saver: BatterySaver,
    pub start_at_login: bool,
    /// An icon in the top panel's status area with quick controls.
    pub tray: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            assets: None,
            library: Vec::new(),
            fps: 30,
            render_scale: 1.0,
            particles: true,
            particle_speed: 1.0,
            particle_size: 1.0,
            gpu: Gpu::Integrated,
            fullscreen: Action::Pause,
            maximized: Action::Pause,
            covered: Action::Pause,
            covered_fraction: 0.95,
            focused: Action::Run,
            unused_screen: Action::Run,
            on_battery: BatteryAction::Saver,
            battery_below: 20,
            saver: BatterySaver::default(),
            start_at_login: false,
            tray: true,
        }
    }
}

impl Settings {
    /// Clamps every number to its range; non-finite values take the default.
    pub fn validated(mut self) -> Settings {
        let d = Settings::default();
        let fin = |v: f32, default: f32| if v.is_finite() { v } else { default };
        self.fps = self.fps.clamp(1, 144);
        self.render_scale = fin(self.render_scale, d.render_scale).clamp(0.25, 1.0);
        self.particle_speed = fin(self.particle_speed, d.particle_speed).clamp(0.05, 4.0);
        self.particle_size = fin(self.particle_size, d.particle_size).clamp(0.1, 4.0);
        self.covered_fraction = fin(self.covered_fraction, d.covered_fraction).clamp(0.5, 1.0);
        self.battery_below = self.battery_below.min(100);
        self.saver.fps = self.saver.fps.clamp(1, 144);
        self.saver.render_scale =
            fin(self.saver.render_scale, d.saver.render_scale).clamp(0.25, 1.0);
        self
    }
}

/// `$XDG_RUNTIME_DIR/wallpapr.sock`.
pub fn socket_path() -> Result<PathBuf, IpcError> {
    socket_path_from(std::env::var_os("XDG_RUNTIME_DIR"))
}

/// The socket path inside a given runtime folder.
pub fn socket_path_from(runtime: Option<OsString>) -> Result<PathBuf, IpcError> {
    match runtime {
        Some(dir) if !dir.is_empty() => Ok(PathBuf::from(dir).join("wallpapr.sock")),
        _ => Err(IpcError::NoRuntimeDir),
    }
}

fn is_not_running(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
    )
}

/// Sends one request and waits for its reply.
pub fn request(path: &Path, req: &Request, timeout: Duration) -> Result<Reply, IpcError> {
    let stream = match UnixStream::connect(path) {
        Ok(s) => s,
        Err(e) if is_not_running(&e) => return Err(IpcError::NotRunning),
        Err(e) => return Err(e.into()),
    };
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let mut line = serde_json::to_string(req).map_err(|e| IpcError::Protocol(e.to_string()))?;
    line.push('\n');
    (&stream).write_all(line.as_bytes())?;
    let mut answer = String::new();
    BufReader::new(&stream).read_line(&mut answer)?;
    if answer.is_empty() {
        return Err(IpcError::Protocol(
            "the daemon closed the connection".into(),
        ));
    }
    serde_json::from_str(answer.trim_end()).map_err(|e| IpcError::Protocol(e.to_string()))
}

/// Listens on `path`: refuses when a daemon already answers there, removes
/// a stale socket file, and makes the new socket readable only by its owner.
pub fn bind(path: &Path) -> Result<UnixListener, IpcError> {
    if path.exists() {
        match UnixStream::connect(path) {
            Ok(_) => return Err(IpcError::AlreadyRunning(path.to_path_buf())),
            Err(_) => std::fs::remove_file(path)?,
        }
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Parses one request line.
pub fn parse_request(line: &str) -> Result<Request, String> {
    if line.len() > MAX_REQUEST {
        return Err(format!("request too long (over {MAX_REQUEST} bytes)"));
    }
    serde_json::from_str(line).map_err(|e| format!("bad request: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particle_values_are_clamped_and_cleaned() {
        let v = WallpaperValues {
            particle_speed: Some(f32::NAN),
            particle_size: Some(9.0),
            effect_sizes: [
                ("Rain".to_string(), 0.0),
                ("Smoke".to_string(), 1.0),
                ("Pulse".to_string(), f32::INFINITY),
            ]
            .into(),
            options: Default::default(),
        }
        .clean_particles();
        assert_eq!(v.particle_speed, None);
        assert_eq!(v.particle_size, Some(4.0));
        assert_eq!(v.effect_sizes, [("Rain".to_string(), 0.1)].into());
        assert!(!v.is_default());
        assert!(WallpaperValues::default().is_default());
    }

    #[test]
    fn old_state_options_still_read() {
        let v: WallpaperValues = serde_json::from_str(r#"{"particle_speed":0.2}"#).unwrap();
        assert_eq!(v.particle_speed, Some(0.2));
        assert!(v.effect_sizes.is_empty() && v.options.is_empty());
    }

    #[test]
    fn preset_requests_round_trip() {
        for r in [
            Request::SavePreset {
                wallpaper: "/w".into(),
                preset: Preset {
                    name: "Night".into(),
                    values: WallpaperValues::default(),
                },
            },
            Request::RenamePreset {
                wallpaper: "/w".into(),
                from: "Night".into(),
                to: "Late".into(),
            },
            Request::DeletePreset {
                wallpaper: "/w".into(),
                name: "Late".into(),
            },
            Request::SetOptions {
                wallpaper: "/w".into(),
                values: WallpaperValues {
                    options: [("snow".to_string(), serde_json::json!(false))].into(),
                    ..Default::default()
                },
            },
        ] {
            let back: Request = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
            assert_eq!(back, r);
        }
    }

    #[test]
    fn library_entries_from_older_services_still_read() {
        let e: LibraryEntry = serde_json::from_str(
            r#"{"path":"/w","name":"w","title":"W","kind":"scene","playable":true,"reason":null}"#,
        )
        .unwrap();
        assert!(e.own.is_default() && e.options.is_empty() && e.presets.is_empty());
    }

    #[test]
    fn settings_validate_like_the_file() {
        let mut s = Settings {
            fps: 1000,
            render_scale: f32::NAN,
            particle_speed: f32::INFINITY,
            particle_size: 0.0,
            covered_fraction: 0.1,
            battery_below: 250,
            ..Settings::default()
        };
        s.saver.fps = 0;
        s.saver.render_scale = 9.0;
        let v = s.validated();
        assert_eq!(v.fps, 144);
        assert_eq!(v.render_scale, 1.0);
        assert_eq!(v.particle_speed, 1.0);
        assert_eq!(v.particle_size, 0.1);
        assert_eq!(v.covered_fraction, 0.5);
        assert_eq!(v.battery_below, 100);
        assert_eq!(v.saver.fps, 1);
        assert_eq!(v.saver.render_scale, 1.0);
        assert_eq!(Settings::default().validated(), Settings::default());
    }

    #[test]
    fn actions_order_by_strength() {
        assert!(Action::Run < Action::Pause && Action::Pause < Action::Stop);
        assert_eq!(serde_json::to_string(&Action::Run).unwrap(), "\"run\"");
    }

    #[test]
    fn request_json_shape() {
        let req = Request::Set {
            wallpaper: "gtr".into(),
            screen: Some("eDP-1".into()),
        };
        let line = serde_json::to_string(&req).unwrap();
        assert!(line.contains("\"cmd\":\"set\""), "{line}");
        assert_eq!(parse_request(&line).unwrap(), req);
        assert_eq!(
            parse_request(r#"{"cmd":"status"}"#).unwrap(),
            Request::Status
        );
        assert!(parse_request(r#"{"cmd":"launch"}"#).is_err());
    }

    #[test]
    fn socket_path_needs_runtime_dir() {
        assert!(matches!(
            socket_path_from(None),
            Err(IpcError::NoRuntimeDir)
        ));
        assert_eq!(
            socket_path_from(Some("/run/user/7".into())).unwrap(),
            PathBuf::from("/run/user/7/wallpapr.sock")
        );
    }

    #[test]
    fn stale_socket_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallpapr.sock");
        drop(bind(&path).unwrap());
        assert!(path.exists(), "the stale file is left behind");
        let _again = bind(&path).unwrap();
    }

    #[test]
    fn second_instance_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallpapr.sock");
        let _first = bind(&path).unwrap();
        assert!(matches!(bind(&path), Err(IpcError::AlreadyRunning(_))));
    }

    #[test]
    fn not_running_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallpapr.sock");
        let t = Duration::from_secs(1);
        assert!(matches!(
            request(&path, &Request::Status, t),
            Err(IpcError::NotRunning)
        ));
        drop(bind(&path).unwrap());
        assert!(matches!(
            request(&path, &Request::Status, t),
            Err(IpcError::NotRunning)
        ));
    }

    #[test]
    fn request_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallpapr.sock");
        let listener = bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let req = parse_request(line.trim_end()).unwrap();
            assert_eq!(req, Request::Pause);
            let mut out = serde_json::to_string(&Reply::ok("paused")).unwrap();
            out.push('\n');
            (&stream).write_all(out.as_bytes()).unwrap();
        });
        let reply = request(&path, &Request::Pause, Duration::from_secs(2)).unwrap();
        assert_eq!(reply, Reply::ok("paused"));
        server.join().unwrap();
    }

    #[test]
    fn oversized_line_rejected() {
        let line = format!(
            r#"{{"cmd":"set","wallpaper":"{}","screen":null}}"#,
            "x".repeat(MAX_REQUEST)
        );
        assert!(parse_request(&line).unwrap_err().contains("too long"));
    }

    #[test]
    fn socket_mode_0600() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallpapr.sock");
        let _l = bind(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
