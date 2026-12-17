//! Every file that names the version agrees with Cargo.toml.

use std::path::Path;

fn read(rel: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn release_files_carry_the_version() {
    let v = env!("CARGO_PKG_VERSION");
    assert!(
        read("CHANGELOG.md").contains(&format!("## [{v}] - ")),
        "CHANGELOG.md"
    );
    let metainfo = read("dist/io.github.amansingh909.Wallpapr.metainfo.xml");
    let first = metainfo.split("<release ").nth(1).expect("a release entry");
    assert!(
        first.starts_with(&format!("version=\"{v}\"")),
        "metainfo's newest release"
    );
    let deb = read("dist/deb/changelog");
    assert!(
        deb.starts_with(&format!("wallpapr ({v}-1) ")),
        "dist/deb/changelog"
    );
    for page in ["wallpapr", "wallpaprd", "wallpapr-app"] {
        let man = read(&format!("dist/man/{page}.1"));
        assert!(
            man.contains(&format!("\"Wallpapr {v}\"")),
            "dist/man/{page}.1"
        );
    }
}

#[test]
fn every_setting_is_documented() {
    let doc = read("docs/configuration.md");
    let defaults: toml::Table =
        toml::from_str(&toml::to_string(&wallpapr_ipc::Settings::default()).unwrap()).unwrap();
    let mut keys: Vec<String> = vec!["assets".into()];
    for (k, v) in &defaults {
        match v {
            toml::Value::Table(t) => keys.extend(t.keys().map(|sub| format!("{sub} = "))),
            _ => keys.push(k.clone()),
        }
    }
    for k in keys {
        let k = k.trim_end_matches(" = ");
        assert!(
            doc.contains(&format!("`{k}`")) || doc.contains(&format!("{k} = ")),
            "{k} is not in docs/configuration.md"
        );
    }
}

#[test]
fn bundled_scenes_stay_small() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/scenes");
    for name in ["night-road", "sunset-sail", "aurora-lake"] {
        assert!(
            root.join(name).join("project.json").is_file(),
            "{name} is missing"
        );
    }
    fn size(p: &Path) -> u64 {
        std::fs::read_dir(p)
            .unwrap()
            .flatten()
            .map(|e| {
                let p = e.path();
                if p.is_dir() {
                    size(&p)
                } else {
                    e.metadata().unwrap().len()
                }
            })
            .sum()
    }
    let total = size(&root);
    println!("bundled scenes: {total} bytes");
    assert!(total <= 6 * 1024 * 1024, "{total} bytes is over 6 MiB");
}

#[test]
fn packages_carry_the_scenes() {
    let deb = read("crates/wallpapr-app/Cargo.toml");
    assert!(deb.contains("dist/scenes/"), "the .deb lists the scenes");
    assert!(
        read("scripts/make-tarball.sh").contains("dist/scenes"),
        "the download carries the scenes"
    );
}

#[test]
fn install_then_uninstall_leaves_no_scenes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !root.join("target/release/wallpaprd").is_file() {
        println!("skipped: no release build");
        return;
    }
    let dest = tempfile::tempdir().unwrap();
    let run = |script: &str| {
        let out = std::process::Command::new("sh")
            .arg(root.join(script))
            .args(["--prefix", "/opt/wallpapr-test"])
            .args(
                if script.contains("install.sh") && !script.contains("uninstall") {
                    vec!["--no-systemd"]
                } else {
                    vec![]
                },
            )
            .env("DESTDIR", dest.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{script}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run("scripts/install.sh");
    let scenes = dest.path().join("opt/wallpapr-test/share/wallpapr/scenes");
    for name in ["night-road", "sunset-sail", "aurora-lake"] {
        assert!(
            scenes.join(name).join("scene.json").is_file(),
            "{name} installed"
        );
        assert!(
            scenes
                .join(name)
                .join("shaders/wallpapr_image.frag")
                .is_file(),
            "{name} shaders installed"
        );
    }
    run("scripts/uninstall.sh");
    assert!(!scenes.exists(), "scenes left behind after uninstall");
}
