//! Talking to wallpaprd, and starting it when it is not running.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wallpapr_ipc::{IpcError, Reply, Request, request, socket_path};

/// Sends one request to wallpaprd. Blocks: call it off the GTK thread.
pub fn call(req: Request) -> Result<Reply, IpcError> {
    request(&socket_path()?, &req, Duration::from_secs(60))
}

/// How to start wallpaprd.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// `systemctl --user start wallpaprd`: the login service exists.
    Systemd,
    /// Run this binary, detached.
    Spawn(PathBuf),
}

/// `wallpaprd` in the same folder as the app.
pub fn wallpaprd_beside(app: &Path) -> PathBuf {
    app.with_file_name("wallpaprd")
}

/// The ways to start wallpaprd, in order: systemd when any of the service
/// files in `units` exists, then the `wallpaprd` beside the app.
pub fn start_plans(units: &[PathBuf], app: &Path) -> Vec<Start> {
    let beside = Start::Spawn(wallpaprd_beside(app));
    if units.iter().any(|u| u.is_file()) {
        vec![Start::Systemd, beside]
    } else {
        vec![beside]
    }
}

fn start(plan: &Start) -> Result<(), String> {
    match plan {
        Start::Systemd => {
            let out = std::process::Command::new("systemctl")
                .args(["--user", "start", "wallpaprd.service"])
                .output()
                .map_err(|e| format!("systemctl: {e}"))?;
            if out.status.success() {
                Ok(())
            } else {
                Err(format!(
                    "systemctl --user start wallpaprd: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ))
            }
        }
        Start::Spawn(bin) => {
            let mut child = std::process::Command::new(bin)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| format!("starting {}: {e}", bin.display()))?;
            // Reaped when it ends; it keeps running after the app closes.
            std::thread::spawn(move || child.wait());
            Ok(())
        }
    }
}

/// Where systemd looks for a user service: the user's own folders first,
/// then the ones packages install into.
pub fn unit_paths(
    home: &Path,
    config_home: Option<&Path>,
    data_home: Option<&Path>,
) -> Vec<PathBuf> {
    let config = config_home.map_or_else(|| home.join(".config"), Path::to_path_buf);
    let data = data_home.map_or_else(|| home.join(".local/share"), Path::to_path_buf);
    [
        config.join("systemd/user"),
        data.join("systemd/user"),
        PathBuf::from("/etc/systemd/user"),
        PathBuf::from("/usr/local/lib/systemd/user"),
        PathBuf::from("/usr/lib/systemd/user"),
    ]
    .into_iter()
    .map(|d| d.join("wallpaprd.service"))
    .collect()
}

fn installed_units() -> Vec<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let home = var("HOME").unwrap_or_else(|| PathBuf::from("/"));
    unit_paths(
        &home,
        var("XDG_CONFIG_HOME").as_deref(),
        var("XDG_DATA_HOME").as_deref(),
    )
}

/// Starts wallpaprd when it is not running and waits up to 5 s for it to
/// answer, trying systemd first when a service file is installed and then the
/// binary beside the app. Blocks: call it off the GTK thread.
pub fn ensure_running() -> Result<(), String> {
    match call(Request::Status) {
        Ok(_) => return Ok(()),
        Err(IpcError::NotRunning) => {}
        Err(e) => return Err(e.to_string()),
    }
    let app = std::env::current_exe().map_err(|e| format!("finding the app: {e}"))?;
    let mut problems = Vec::new();
    for plan in start_plans(&installed_units(), &app) {
        if let Err(e) = start(&plan) {
            problems.push(e);
            continue;
        }
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(100));
            if call(Request::Status).is_ok() {
                return Ok(());
            }
        }
        problems.push("wallpaprd did not answer within 5 seconds".to_string());
    }
    Err(problems.join("; "))
}

/// The problem bar's text for a settings file that failed to load.
pub fn config_problem(e: &str) -> String {
    format!(
        "Your settings file has an error, so Wallpapr is using the defaults ({e}). \
         Changing a setting here saves a fresh file and keeps the old one as config.toml.bak."
    )
}

/// Sends a request without blocking the window; a refused request comes
/// back as its message.
pub async fn ask(req: Request) -> Result<Reply, String> {
    match gtk::gio::spawn_blocking(move || call(req)).await {
        Ok(Ok(r)) if r.ok => Ok(r),
        Ok(Ok(r)) => Err(r.message),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("the request to wallpaprd failed".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn wallpaprd_beside_app() {
        assert_eq!(
            wallpaprd_beside(Path::new("/opt/wallpapr/bin/wallpapr-app")),
            Path::new("/opt/wallpapr/bin/wallpaprd")
        );
    }

    #[test]
    fn start_service_command() {
        let dir = tempfile::tempdir().unwrap();
        let unit = dir.path().join("systemd/user/wallpaprd.service");
        let units = vec![dir.path().join("missing.service"), unit.clone()];
        let app = Path::new("/usr/local/bin/wallpapr-app");
        let beside = Start::Spawn(Path::new("/usr/local/bin/wallpaprd").to_path_buf());
        assert_eq!(start_plans(&units, app), vec![beside.clone()]);
        std::fs::create_dir_all(unit.parent().unwrap()).unwrap();
        std::fs::write(&unit, "[Unit]\n").unwrap();
        // systemd first; if it cannot start the service, the binary itself.
        assert_eq!(start_plans(&units, app), vec![Start::Systemd, beside]);
    }

    #[test]
    fn unit_paths_cover_user_and_system_dirs() {
        let p = |s: &str| Path::new(s).join("wallpaprd.service");
        assert_eq!(
            unit_paths(Path::new("/home/u"), None, None),
            vec![
                p("/home/u/.config/systemd/user"),
                p("/home/u/.local/share/systemd/user"),
                p("/etc/systemd/user"),
                p("/usr/local/lib/systemd/user"),
                p("/usr/lib/systemd/user"),
            ]
        );
        let custom = unit_paths(
            Path::new("/home/u"),
            Some(Path::new("/c")),
            Some(Path::new("/d")),
        );
        assert_eq!(custom[0], p("/c/systemd/user"));
        assert_eq!(custom[1], p("/d/systemd/user"));
    }
}
