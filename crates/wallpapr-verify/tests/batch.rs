use std::process::Command;

use wallpapr_testdata::{require, wallpaper};

#[test]
fn batch_reports_missing_assets() {
    let dir = require!(wallpaper("gtr"));
    let tmp = tempfile::tempdir().unwrap();
    let empty_assets = tmp.path().join("assets");
    let out_dir = tmp.path().join("out");
    std::fs::create_dir_all(&empty_assets).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_wallpapr-verify"))
        .args(["batch", "--json", "--assets"])
        .arg(&empty_assets)
        .arg("--out-dir")
        .arg(&out_dir)
        .arg(&dir)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {stdout}\nstderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}: {stdout}"));
    let entry = &report[0];
    assert_eq!(entry["status"], "missing", "{entry}");
    let missing: Vec<&str> = entry["missing"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(
        missing.iter().any(|p| p.starts_with("shaders/")),
        "{missing:?}"
    );
    let pngs = std::fs::read_dir(&out_dir).map(|d| d.count()).unwrap_or(0);
    assert_eq!(pngs, 0, "a PNG was written for a scene that did not load");
}
