use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::Command;

use wallpapr_ipc::{LibraryEntry, Reply};

/// `wallpapr list | head` must stop quietly when `head` stops reading.
#[test]
fn a_closed_pipe_ends_output_quietly() {
    let dir = tempfile::tempdir().unwrap();
    let listener = UnixListener::bind(dir.path().join("wallpapr.sock")).unwrap();
    let service = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut request = String::new();
        BufReader::new(&stream).read_line(&mut request).unwrap();
        let entries: Vec<LibraryEntry> = (0..5000)
            .map(|i| LibraryEntry {
                path: PathBuf::from(format!("/w/{i}")),
                name: format!("w{i}"),
                title: format!("Wallpaper number {i}"),
                kind: "scene".into(),
                playable: true,
                reason: None,
                preview: None,
                screens: Vec::new(),
                own: Default::default(),
                options: Vec::new(),
                effects: Vec::new(),
                presets: Vec::new(),
            })
            .collect();
        let reply = serde_json::to_string(&Reply::with("list", &entries)).unwrap();
        let _ = writeln!(&stream, "{reply}");
    });
    let out = Command::new("sh")
        .arg("-c")
        .arg(format!("'{}' list | true", env!("CARGO_BIN_EXE_wallpapr")))
        .env("XDG_RUNTIME_DIR", dir.path())
        .output()
        .unwrap();
    service.join().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("panicked"), "{err}");
}
