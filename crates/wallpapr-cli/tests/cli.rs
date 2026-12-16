use std::path::{Path, PathBuf};
use std::process::Command;

use clap::Parser;
use wallpapr_cli::{Cli, to_request};
use wallpapr_ipc::Request;

fn req(args: &[&str], cwd: &Path) -> Request {
    let mut argv = vec!["wallpapr"];
    argv.extend_from_slice(args);
    to_request(&Cli::try_parse_from(argv).unwrap().command, cwd)
}

#[test]
fn parses_every_command() {
    let cwd = Path::new("/tmp");
    assert_eq!(req(&["status"], cwd), Request::Status);
    assert_eq!(req(&["pause"], cwd), Request::Pause);
    assert_eq!(req(&["resume"], cwd), Request::Resume);
    assert_eq!(req(&["reload"], cwd), Request::Reload);
    assert_eq!(req(&["list"], cwd), Request::List);
    assert_eq!(req(&["quit"], cwd), Request::Quit);
    assert_eq!(
        req(&["set", "beach", "--screen", "eDP-1"], cwd),
        Request::Set {
            wallpaper: "beach".into(),
            screen: Some("eDP-1".into())
        }
    );
    assert_eq!(req(&["clear"], cwd), Request::Clear { screen: None });
    assert_eq!(
        req(&["clear", "--screen", "HDMI-A-2"], cwd),
        Request::Clear {
            screen: Some("HDMI-A-2".into())
        }
    );
    assert_eq!(
        req(&["snapshot", "eDP-1", "shot.png"], cwd),
        Request::Snapshot {
            screen: "eDP-1".into(),
            out: PathBuf::from("/tmp/shot.png")
        }
    );
    let cli = Cli::try_parse_from(["wallpapr", "--json", "status"]).unwrap();
    assert!(cli.json);
    assert!(Cli::try_parse_from(["wallpapr", "launch"]).is_err());
}

#[test]
fn set_sends_absolute_path() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("mywall")).unwrap();
    assert_eq!(
        req(&["set", "mywall"], dir.path()),
        Request::Set {
            wallpaper: dir.path().join("mywall").to_string_lossy().into(),
            screen: None
        }
    );
    // Not a folder here: sent as a name for the library.
    assert_eq!(
        req(&["set", "Nissan GT-R35"], dir.path()),
        Request::Set {
            wallpaper: "Nissan GT-R35".into(),
            screen: None
        }
    );
}

#[test]
fn not_running_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_wallpapr"))
        .arg("status")
        .env("XDG_RUNTIME_DIR", dir.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("wallpaprd is not running. Start it with: systemctl --user start wallpaprd"),
        "{err}"
    );
}
