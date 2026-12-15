use std::fs;
use std::path::Path;

use wallpapr_formats::{FormatError, PkgArchive, Project, Vfs, WallpaperKind, infer_kind};
use wallpapr_testdata::{PHASE1, assets, require, wallpaper};

/// Writes a `PKGV0006` archive holding the given entries.
fn build_pkg(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let magic = b"PKGV0006";
    out.extend_from_slice(&(magic.len() as u32).to_le_bytes());
    out.extend_from_slice(magic);
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    let mut off = 0u32;
    for (name, data) in entries {
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&off.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        off += data.len() as u32;
    }
    for (_, data) in entries {
        out.extend_from_slice(data);
    }
    out
}

fn write(path: &Path, data: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

fn project_json(dir: &Path, extra: &str) {
    write(
        &dir.join("project.json"),
        format!(r#"{{"type":"scene","file":"scene.json","title":"t"{extra}}}"#).as_bytes(),
    );
}

#[test]
fn infer_kind_table() {
    assert_eq!(
        infer_kind(Some("scene"), "scene.json"),
        WallpaperKind::Scene
    );
    assert_eq!(infer_kind(Some("Scene"), "x.json"), WallpaperKind::Scene);
    assert_eq!(infer_kind(None, "audiophile.json"), WallpaperKind::Scene);
    assert_eq!(infer_kind(None, "index.html"), WallpaperKind::Web);
    assert_eq!(infer_kind(None, "clip.MP4"), WallpaperKind::Video);
    assert_eq!(infer_kind(None, "sheep.exe"), WallpaperKind::Application);
    assert_eq!(infer_kind(Some("video"), "a.webm"), WallpaperKind::Video);
    assert_eq!(
        infer_kind(None, "thing.xyz"),
        WallpaperKind::Other("xyz".into())
    );
}

#[test]
fn project_uses_file_field() {
    let dir = require!(wallpaper("fantasticcar"));
    let project = Project::load(&dir).unwrap();
    assert_eq!(project.file, "fantasticcar.json");
    let vfs = Vfs::new(&project, assets()).unwrap();
    assert!(vfs.read(&project.file).is_ok());
}

#[test]
fn project_without_file_is_corrupt() {
    let tmp = tempfile::tempdir().unwrap();
    write(&tmp.path().join("project.json"), br#"{"type":"scene"}"#);
    assert!(matches!(
        Project::load(tmp.path()),
        Err(FormatError::Corrupt { .. })
    ));
}

#[test]
fn pkg_roundtrip() {
    let bytes = build_pkg(&[("scene.json", b"{}"), ("materials/a.tex", b"abc")]);
    let pkg = PkgArchive::from_bytes(bytes).unwrap();
    assert_eq!(pkg.get("scene.json").unwrap(), b"{}");
    assert_eq!(pkg.get("materials/a.tex").unwrap(), b"abc");
    assert_eq!(pkg.names().count(), 2);
}

#[test]
fn pkg_truncated_never_panics() {
    let dir = require!(wallpaper("gtr"));
    let full = fs::read(dir.join("scene.pkg")).unwrap();
    let mut cuts: Vec<usize> = (0..=64).collect();
    cuts.extend((1..=16).map(|i| full.len() * i / 17));
    for cut in cuts {
        let r = PkgArchive::from_bytes(full[..cut].to_vec());
        assert!(
            matches!(r, Err(FormatError::Corrupt { .. })),
            "cut at {cut} of {} gave {:?}",
            full.len(),
            r.map(|_| ())
        );
    }
}

#[test]
fn pkg_entry_out_of_bounds() {
    let mut bytes = build_pkg(&[("a.txt", b"hello")]);
    bytes.truncate(bytes.len() - 2);
    assert!(matches!(
        PkgArchive::from_bytes(bytes),
        Err(FormatError::Corrupt { .. })
    ));
}

#[test]
fn pkg_absurd_count_is_corrupt() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&8u32.to_le_bytes());
    bytes.extend_from_slice(b"PKGV0006");
    bytes.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        PkgArchive::from_bytes(bytes),
        Err(FormatError::Corrupt { .. })
    ));
}

#[test]
fn vfs_order() {
    let tmp = tempfile::tempdir().unwrap();
    let wp = tmp.path().join("wp");
    let assets_dir = tmp.path().join("assets");
    project_json(&wp, "");
    write(&wp.join("a.txt"), b"dir");
    write(
        &wp.join("scene.pkg"),
        &build_pkg(&[("a.txt", b"pkg"), ("b.txt", b"pkg")]),
    );
    write(&assets_dir.join("b.txt"), b"assets");
    write(&assets_dir.join("c.txt"), b"assets");
    let vfs = Vfs::new(&Project::load(&wp).unwrap(), Some(assets_dir)).unwrap();
    assert_eq!(&*vfs.read("a.txt").unwrap(), b"dir");
    assert_eq!(&*vfs.read("b.txt").unwrap(), b"pkg");
    assert_eq!(&*vfs.read("c.txt").unwrap(), b"assets");
}

#[test]
fn vfs_dependency() {
    let tmp = tempfile::tempdir().unwrap();
    let x = tmp.path().join("X");
    let y = tmp.path().join("Y");
    project_json(&x, r#","dependency":"Y""#);
    project_json(&y, "");
    write(&y.join("d.txt"), b"from Y");
    write(&y.join("e.txt"), b"from Y");
    write(&x.join("e.txt"), b"from X");
    let vfs = Vfs::new(&Project::load(&x).unwrap(), None).unwrap();
    assert_eq!(&*vfs.read("d.txt").unwrap(), b"from Y");
    assert_eq!(&*vfs.read("e.txt").unwrap(), b"from X");
}

#[test]
fn vfs_path_normalization() {
    let tmp = tempfile::tempdir().unwrap();
    let wp = tmp.path().join("wp");
    let assets_dir = tmp.path().join("assets");
    project_json(&wp, "");
    write(&wp.join("materials/a.tex"), b"tex");
    write(&assets_dir.join("shaders/common.h"), b"header");
    let vfs = Vfs::new(&Project::load(&wp).unwrap(), Some(assets_dir)).unwrap();
    for p in [
        "\\materials\\a.tex",
        "/materials/a.tex",
        "./materials/a.tex",
        "materials//a.tex",
    ] {
        assert_eq!(&*vfs.read(p).unwrap(), b"tex", "path {p}");
    }
    assert_eq!(vfs.read_string("Shaders/Common.h").unwrap(), "header");
    assert!(vfs.exists("SHADERS/common.h"));
}

#[test]
fn vfs_reads_strip_bom() {
    let tmp = tempfile::tempdir().unwrap();
    let wp = tmp.path().join("wp");
    project_json(&wp, "");
    write(&wp.join("x.json"), "\u{feff}{}".as_bytes());
    let vfs = Vfs::new(&Project::load(&wp).unwrap(), None).unwrap();
    assert_eq!(vfs.read_string("x.json").unwrap(), "{}");
}

#[test]
fn vfs_missing_lists_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let wp = tmp.path().join("wp");
    let assets_dir = tmp.path().join("assets");
    project_json(&wp, "");
    write(&wp.join("scene.pkg"), &build_pkg(&[("x", b"x")]));
    fs::create_dir_all(&assets_dir).unwrap();
    let vfs = Vfs::new(&Project::load(&wp).unwrap(), Some(assets_dir.clone())).unwrap();
    match vfs.read("shaders/nope.frag") {
        Err(FormatError::Missing { path, tried }) => {
            assert_eq!(path, "shaders/nope.frag");
            let all = tried.join("\n");
            assert!(all.contains(&wp.display().to_string()), "{all}");
            assert!(all.contains("scene.pkg"), "{all}");
            assert!(all.contains(&assets_dir.display().to_string()), "{all}");
        }
        other => panic!("expected Missing, got {:?}", other.map(|_| ())),
    }
}

#[test]
fn phase1_scenes_open() {
    let assets_dir = require!(assets());
    for name in PHASE1 {
        let dir = require!(wallpaper(name));
        let project = Project::load(&dir).unwrap();
        assert_eq!(project.kind, WallpaperKind::Scene, "{name}");
        let vfs = Vfs::new(&project, Some(assets_dir.clone())).unwrap();
        let text = vfs.read_string(&project.file).unwrap();
        let _: serde_json::Value =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn vfs_dependency_must_be_plain_name() {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    write(&outside.join("secret.txt"), b"secret");
    project_json(&outside, "");
    let lib = tmp.path().join("lib");
    for dep in ["../outside", "/etc", "a/b", "..\\\\outside", ".."] {
        let x = lib.join("X");
        project_json(&x, &format!(r#","dependency":"{dep}""#));
        let project = Project::load(&x).unwrap();
        let vfs = Vfs::new(&project, None).unwrap();
        assert!(
            !vfs.exists("secret.txt"),
            "dependency {dep:?} escaped the library folder"
        );
    }
}

#[test]
fn vfs_finds_mixed_case_files_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let wp = tmp.path().join("wp");
    let assets_dir = tmp.path().join("assets");
    project_json(&wp, "");
    write(&wp.join("Materials/Sky.tex"), b"sky");
    write(&assets_dir.join("Shaders/GenericImage.frag"), b"frag");
    let vfs = Vfs::new(&Project::load(&wp).unwrap(), Some(assets_dir)).unwrap();
    for p in [
        "Materials/Sky.tex",
        "materials/sky.tex",
        "MATERIALS/SKY.TEX",
        "\\materials\\Sky.tex",
    ] {
        assert_eq!(&*vfs.read(p).unwrap(), b"sky", "{p}");
        assert!(vfs.exists(p), "{p}");
    }
    assert_eq!(
        vfs.read_string("shaders/genericimage.frag").unwrap(),
        "frag"
    );
    assert!(!vfs.exists("materials/sky.tex/extra"));
}
