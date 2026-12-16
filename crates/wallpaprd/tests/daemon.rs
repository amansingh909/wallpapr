//! Starts the real daemon against the desktop session. Run with
//! WALLPAPR_LIVE=1. No wallpaper is set, so nothing appears on screen.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use wallpapr_ipc::{Reply, Request, Status, request};

#[test]
fn daemon_answers_status() {
    if std::env::var_os("WALLPAPR_LIVE").is_none() {
        println!("skipped: WALLPAPR_LIVE not set");
        return;
    }
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
    let display = runtime.join(std::env::var_os("WAYLAND_DISPLAY").unwrap());
    let tmp = tempfile::tempdir().unwrap();
    let run = tmp.path().join("run");
    std::fs::create_dir_all(&run).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_wallpaprd"))
        .env("XDG_RUNTIME_DIR", &run)
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_CONFIG_HOME", tmp.path().join("config"))
        .env("XDG_STATE_HOME", tmp.path().join("state"))
        .env("XDG_DATA_HOME", tmp.path().join("data"))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let sock = run.join("wallpapr.sock");
    let t = Duration::from_secs(5);
    let start = Instant::now();
    let reply: Reply = loop {
        match request(&sock, &Request::Status, t) {
            Ok(r) => break r,
            Err(_) if start.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(100))
            }
            Err(e) => {
                let _ = child.kill();
                panic!("no answer: {e}");
            }
        }
    };
    assert!(reply.ok, "{reply:?}");
    let status: Status = serde_json::from_value(reply.data).unwrap();
    assert!(!status.screens.is_empty(), "{status:?}");
    assert!(
        status.screens.iter().all(|s| s.state == "no wallpaper"),
        "{status:?}"
    );
    assert!(status.gpu.starts_with("/dev/dri/"), "{status:?}");
    let reply = request(&sock, &Request::Quit, t).unwrap();
    assert!(reply.ok, "{reply:?}");
    let start = Instant::now();
    loop {
        if let Some(code) = child.try_wait().unwrap() {
            assert!(code.success(), "exit {code:?}");
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(2), "still running");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!sock.exists(), "the socket file is left behind");
}
