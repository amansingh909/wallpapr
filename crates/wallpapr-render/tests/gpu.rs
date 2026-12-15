use std::path::{Path, PathBuf};

use wallpapr_formats::tex::{TexFile, TexFormat};
use wallpapr_formats::{PkgArchive, Project, Vfs};
use wallpapr_render::device::{DeviceInfo, pick_device};
use wallpapr_render::egl::HeadlessGl;
use wallpapr_render::gl::{GlCaps, GpuTexture};
use wallpapr_testdata::{assets, require, wallpaper};

fn dev(node: &str, vendor: u32, boot_vga: bool) -> DeviceInfo {
    DeviceInfo {
        render_node: PathBuf::from(node),
        vendor,
        boot_vga,
        driver: String::new(),
    }
}

#[test]
fn pick_device_rules() {
    let nvidia = dev("/dev/dri/renderD129", 0x10de, false);
    let intel = dev("/dev/dri/renderD128", 0x8086, true);
    let intel_no_vga = dev("/dev/dri/renderD128", 0x8086, false);
    assert_eq!(pick_device(&[nvidia.clone(), intel.clone()], None), Some(1));
    assert_eq!(pick_device(&[nvidia.clone(), intel_no_vga], None), Some(1));
    assert_eq!(pick_device(std::slice::from_ref(&nvidia), None), Some(0));
    assert_eq!(
        pick_device(
            &[nvidia.clone(), intel.clone()],
            Some(Path::new("/dev/dri/renderD129"))
        ),
        Some(0)
    );
    assert_eq!(pick_device(&[], None), None);
    // A preferred node that does not exist falls back to the rules.
    assert_eq!(
        pick_device(&[nvidia, intel], Some(Path::new("/dev/dri/renderD200"))),
        Some(1)
    );
}

fn has_intel_node() -> bool {
    wallpapr_render::device::list_devices()
        .iter()
        .any(|d| d.vendor == 0x8086)
}

#[test]
fn headless_context_avoids_nvidia() {
    if !has_intel_node() {
        println!("skipped: no Intel render node");
        return;
    }
    let gl = HeadlessGl::new(None).unwrap();
    assert_ne!(gl.device().vendor, 0x10de);
    assert_eq!(gl.device().vendor, 0x8086);
}

#[test]
fn readback_returns_cleared_color() {
    if !has_intel_node() {
        println!("skipped: no Intel render node");
        return;
    }
    let gl = HeadlessGl::new(None).unwrap();
    let canvas = wallpapr_render::gl::Canvas::new(gl.gl(), 8, 4, false).unwrap();
    unsafe {
        use glow::HasContext;
        canvas.bind(gl.gl());
        gl.gl().clear_color(1.0, 0.0, 0.0, 1.0);
        gl.gl().clear(glow::COLOR_BUFFER_BIT);
    }
    let img = gl.read_rgba(Some(canvas.fbo), 8, 4);
    assert_eq!(img.dimensions(), (8, 4));
    assert_eq!(img.get_pixel(3, 2).0, [255, 0, 0, 255]);
    canvas.destroy(gl.gl());
}

/// Every texture a scene uses: its own and the ones its materials pull
/// from the assets folder.
fn scene_textures(name: &str) -> Option<Vec<TexFile>> {
    let dir = wallpaper(name)?;
    let project = Project::load(&dir).ok()?;
    let vfs = Vfs::new(&project, Some(assets()?)).ok()?;
    let mut names: Vec<String> = Vec::new();
    fn walk(base: &Path, d: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push(p.strip_prefix(base).unwrap().to_string_lossy().to_string());
            }
        }
    }
    walk(&dir, &dir, &mut names);
    if let Ok(pkg) = PkgArchive::open(&dir.join("scene.pkg")) {
        names.extend(pkg.names().map(String::from));
    }
    let mut paths: Vec<String> = names
        .iter()
        .filter(|n| n.ends_with(".tex"))
        .cloned()
        .collect();
    for m in names
        .iter()
        .filter(|n| n.starts_with("materials/") && n.ends_with(".json"))
    {
        let json: serde_json::Value = serde_json::from_slice(&vfs.read(m).ok()?).ok()?;
        for pass in json["passes"].as_array().into_iter().flatten() {
            for t in pass["textures"].as_array().into_iter().flatten() {
                if let Some(t) = t.as_str().filter(|t| !t.starts_with("_rt_")) {
                    paths.push(format!("materials/{t}.tex"));
                }
            }
        }
    }
    paths.sort();
    paths.dedup();
    Some(
        paths
            .iter()
            .filter_map(|p| TexFile::parse(&vfs.read(p).ok()?).ok())
            .collect(),
    )
}

#[test]
fn texture_upload() {
    let mut texes = require!(scene_textures("gtr"));
    texes.extend(require!(scene_textures("beach")));
    if !has_intel_node() {
        println!("skipped: no Intel render node");
        return;
    }
    let gl = HeadlessGl::new(None).unwrap();
    let caps = GlCaps::query(gl.gl());
    let mut formats = Vec::new();
    for tex in &texes {
        let up = GpuTexture::upload(gl.gl(), tex, &caps).unwrap();
        assert_eq!(gl.error(), None, "{:?}", tex.format);
        assert!(up.image_size.0 > 0 && up.image_size.1 > 0);
        formats.push(tex.format);
        up.destroy(gl.gl());
    }
    assert!(formats.contains(&TexFormat::Rg88), "{formats:?}");
    assert!(formats.contains(&TexFormat::Dxt5), "{formats:?}");
}

#[test]
fn dxt5_uploads_compressed_when_possible() {
    if !has_intel_node() {
        println!("skipped: no Intel render node");
        return;
    }
    let gl = HeadlessGl::new(None).unwrap();
    let caps = GlCaps::query(gl.gl());
    // A 4x4 DXT5 texture with a full mip chain (4x4, 2x2, 1x1).
    let tex = TexFile {
        format: TexFormat::Dxt5,
        flags: wallpapr_formats::tex::TexFlags(0),
        texture_size: (4, 4),
        image_size: (4, 4),
        payload: wallpapr_formats::tex::TexPayload::Raw,
        mipmaps: [4u32, 2, 1]
            .iter()
            .map(|&s| wallpapr_formats::tex::TexMipmap {
                width: s,
                height: s,
                data: vec![0xff; 16],
            })
            .collect(),
        frames: Vec::new(),
    };
    let up = GpuTexture::upload(gl.gl(), &tex, &caps).unwrap();
    assert_eq!(gl.error(), None);
    assert_eq!(up.compressed, caps.s3tc);
    up.destroy(gl.gl());
}

#[test]
fn texture_names_with_capitals_are_found() {
    if !has_intel_node() {
        println!("skipped: no Intel render node");
        return;
    }
    let gl = HeadlessGl::new(None).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let wp = tmp.path().join("wp");
    std::fs::create_dir_all(wp.join("materials")).unwrap();
    std::fs::write(
        wp.join("project.json"),
        r#"{"type":"scene","file":"scene.json"}"#,
    )
    .unwrap();
    // A 1x1 RGBA texture named in capitals on disk.
    let mut tex = Vec::new();
    tex.extend_from_slice(b"TEXV0005\0TEXI0001\0");
    for v in [0u32, 0, 1, 1, 1, 1, 0] {
        tex.extend_from_slice(&v.to_le_bytes());
    }
    tex.extend_from_slice(b"TEXB0003\0");
    for v in [1u32, u32::MAX, 1, 1, 1, 0, 0, 4] {
        tex.extend_from_slice(&v.to_le_bytes());
    }
    tex.extend_from_slice(&[1, 2, 3, 255]);
    std::fs::write(wp.join("materials/MAT_STRIP.tex"), &tex).unwrap();
    let vfs = Vfs::new(&Project::load(&wp).unwrap(), None).unwrap();
    let caps = GlCaps::query(gl.gl());
    let mut cache = wallpapr_render::textures::TextureCache::default();
    for name in ["MAT_STRIP", "mat_strip"] {
        assert!(cache.get(gl.gl(), &vfs, &caps, name).is_ok(), "{name}");
    }
}

#[test]
fn canvas_pair_returns_to_the_pool_on_error() {
    if !has_intel_node() {
        println!("skipped: no Intel render node");
        return;
    }
    let gl = HeadlessGl::new(None).unwrap();
    let mut pool = wallpapr_render::gl::CanvasPool::default();
    let r: anyhow::Result<()> =
        pool.with_pair(gl.gl(), 16, 8, |_a, _b| anyhow::bail!("effect failed"));
    assert!(r.is_err());
    assert_eq!(pool.free_count(), 2, "both canvases go back to the pool");
    let ok: anyhow::Result<u32> = pool.with_pair(gl.gl(), 16, 8, |a, _b| Ok(a.w));
    assert_eq!(ok.unwrap(), 16);
    assert_eq!(pool.free_count(), 2, "reused, not reallocated");
    pool.destroy(gl.gl());
}
