//! Messages between `wallpaprd` and its clients over a Unix socket: one
//! JSON request line and one JSON reply line per connection.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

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
    pub config_error: Option<String>,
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
