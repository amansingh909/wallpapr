use std::collections::BTreeSet;

use wallpapr_formats::tex::{TexFile, TexFormat, TexPayload};
use wallpapr_formats::{FormatError, PkgArchive, Project, Vfs};
use wallpapr_testdata::{PHASE1, assets, require, wallpaper};

/// Writes a one-image, one-mip `TEXV0005` / `TEXI0001` / `TEXB0003` file.
fn build_tex(format: u32, flags: u32, w: u32, h: u32, pixels: &[u8], lz4: bool) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"TEXV0005\0TEXI0001\0");
    for v in [format, flags, w, h, w, h, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(b"TEXB0003\0");
    out.extend_from_slice(&1u32.to_le_bytes()); // image count
    out.extend_from_slice(&(-1i32).to_le_bytes()); // not an encoded image
    out.extend_from_slice(&1u32.to_le_bytes()); // mip count
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    if lz4 {
        let packed = lz4_flex::block::compress(pixels);
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(pixels.len() as i32).to_le_bytes());
        out.extend_from_slice(&(packed.len() as i32).to_le_bytes());
        out.extend_from_slice(&packed);
    } else {
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&(pixels.len() as i32).to_le_bytes());
        out.extend_from_slice(pixels);
    }
    out
}

const PIXELS: [u8; 16] = [
    255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 10, 20, 30, 40,
];

#[test]
fn synthetic_rgba_2x2() {
    let tex = TexFile::parse(&build_tex(0, 2, 2, 2, &PIXELS, false)).unwrap();
    assert_eq!(tex.format, TexFormat::Rgba8888);
    assert!(tex.flags.clamp_uvs());
    assert!(!tex.flags.no_interpolation());
    assert!(matches!(tex.payload, TexPayload::Raw));
    assert_eq!(tex.rgba8(0).unwrap().into_raw(), PIXELS);
    assert_eq!(tex.uv_scale(), (1.0, 1.0));
}

#[test]
fn synthetic_lz4() {
    let tex = TexFile::parse(&build_tex(0, 0, 2, 2, &PIXELS, true)).unwrap();
    assert_eq!(tex.rgba8(0).unwrap().into_raw(), PIXELS);
}

#[test]
fn small_formats_expand() {
    let rg = TexFile::parse(&build_tex(8, 0, 2, 1, &[1, 2, 3, 4], false)).unwrap();
    assert_eq!(rg.rgba8(0).unwrap().into_raw(), [1, 1, 1, 2, 3, 3, 3, 4]);
    let r = TexFile::parse(&build_tex(9, 0, 2, 1, &[7, 9], false)).unwrap();
    assert_eq!(r.rgba8(0).unwrap().into_raw(), [7, 7, 7, 7, 9, 9, 9, 9]);
}

#[test]
fn short_pixel_data_is_corrupt() {
    let r = TexFile::parse(&build_tex(0, 0, 4, 4, &PIXELS, false));
    assert!(
        matches!(r, Err(FormatError::Corrupt { .. })),
        "{:?}",
        r.map(|_| ())
    );
}

#[test]
fn oversized_dims_rejected() {
    let bytes = build_tex(0, 0, 100_000, 100_000, &PIXELS, false);
    assert!(matches!(
        TexFile::parse(&bytes),
        Err(FormatError::Corrupt { .. })
    ));
}

fn gtr_texture() -> Option<Vec<u8>> {
    let dir = wallpaper("gtr")?;
    let pkg = PkgArchive::open(&dir.join("scene.pkg")).ok()?;
    let mut names: Vec<&str> = pkg.names().filter(|n| n.ends_with(".tex")).collect();
    names.sort();
    // The first non-animated texture: its file ends where its last mip ends.
    names
        .into_iter()
        .map(|n| pkg.get(n).unwrap().to_vec())
        .find(|b| TexFile::parse(b).is_ok_and(|t| t.frames.is_empty()))
}

#[test]
fn truncated_tex_never_panics() {
    let full = require!(gtr_texture());
    let mut cuts: Vec<usize> = (0..=64).collect();
    cuts.extend((1..=16).map(|i| full.len() * i / 17));
    for cut in cuts {
        let r = TexFile::parse(&full[..cut]);
        assert!(
            matches!(r, Err(FormatError::Corrupt { .. })),
            "cut {cut} gave {:?}",
            r.map(|_| ())
        );
    }
}

/// Texture names a material JSON lists, without render targets.
fn material_textures(json: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    for pass in json["passes"].as_array().into_iter().flatten() {
        for t in pass["textures"].as_array().into_iter().flatten() {
            if let Some(name) = t
                .as_str()
                .filter(|n| !n.starts_with("_rt_") && !n.is_empty())
            {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// Every file name a wallpaper holds, loose or inside `scene.pkg`.
fn wallpaper_files(dir: &std::path::Path) -> Vec<String> {
    fn walk(base: &std::path::Path, d: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push(
                    p.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    if let Ok(pkg) = PkgArchive::open(&dir.join("scene.pkg")) {
        out.extend(pkg.names().map(String::from));
    }
    out
}

#[test]
fn phase1_textures_parse() {
    let assets_dir = require!(assets());
    let mut formats = BTreeSet::new();
    let mut count = 0;
    for name in PHASE1 {
        let dir = require!(wallpaper(name));
        let project = Project::load(&dir).unwrap();
        let vfs = Vfs::new(&project, Some(assets_dir.clone())).unwrap();
        let files = wallpaper_files(&dir);
        let mut paths: BTreeSet<String> = files
            .iter()
            .filter(|n| n.ends_with(".tex"))
            .cloned()
            .collect();
        // Textures the materials pull from the assets folder.
        for m in files
            .iter()
            .filter(|n| n.starts_with("materials/") && n.ends_with(".json"))
        {
            let json: serde_json::Value = serde_json::from_slice(&vfs.read(m).unwrap()).unwrap();
            for t in material_textures(&json) {
                paths.insert(format!("materials/{t}.tex"));
            }
        }
        for path in paths {
            let bytes = vfs.read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            let tex = TexFile::parse(&bytes).unwrap_or_else(|e| panic!("{name} {path}: {e}"));
            let img = tex
                .rgba8(0)
                .unwrap_or_else(|e| panic!("{name} {path}: {e}"));
            let (w, h) = img.dimensions();
            assert_eq!(img.as_raw().len(), (w * h * 4) as usize);
            if matches!(tex.payload, TexPayload::Raw) {
                assert_eq!(
                    (w, h),
                    (tex.mipmaps[0].width, tex.mipmaps[0].height),
                    "{name} {path}"
                );
            }
            formats.insert(format!("{:?}", tex.format));
            count += 1;
        }
    }
    println!("{count} textures, formats {formats:?}");
    for f in ["Rgba8888", "Dxt5", "Rg88", "R8"] {
        assert!(formats.contains(f), "no {f} texture seen in {formats:?}");
    }
}

/// Like `build_tex` with several mipmaps, each LZ4 packed.
fn build_tex_mips(format: u32, w: u32, h: u32, mips: &[(u32, u32, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"TEXV0005\0TEXI0001\0");
    for v in [format, 0, w, h, w, h, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(b"TEXB0003\0");
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(-1i32).to_le_bytes());
    out.extend_from_slice(&(mips.len() as u32).to_le_bytes());
    for (mw, mh, pixels) in mips {
        let packed = lz4_flex::block::compress(pixels);
        for v in [*mw, *mh, 1] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&(pixels.len() as i32).to_le_bytes());
        out.extend_from_slice(&(packed.len() as i32).to_le_bytes());
        out.extend_from_slice(&packed);
    }
    out
}

#[test]
fn too_many_mipmaps_rejected() {
    let px = [1u8, 2, 3, 4];
    let mips: Vec<(u32, u32, &[u8])> = (0..40).map(|_| (1, 1, &px[..])).collect();
    let r = TexFile::parse(&build_tex_mips(0, 1, 1, &mips));
    assert!(
        matches!(r, Err(FormatError::Corrupt { .. })),
        "{:?}",
        r.map(|_| ())
    );
}

#[test]
fn total_unpacked_size_is_capped() {
    // Three 200 MiB mipmaps of zeros pack to a few MiB but would unpack to 600 MiB.
    let zeros = vec![0u8; 8192 * 6400 * 4];
    let mips = [
        (8192, 6400, &zeros[..]),
        (8192, 6400, &zeros[..]),
        (8192, 6400, &zeros[..]),
    ];
    let bytes = build_tex_mips(0, 8192, 6400, &mips);
    drop(zeros);
    let r = TexFile::parse(&bytes);
    assert!(
        matches!(r, Err(FormatError::Corrupt { .. })),
        "{:?}",
        r.map(|_| ())
    );
}

#[test]
fn huge_decode_is_refused() {
    // A 16384x16384 DXT1 texture is 128 MiB packed but 1 GiB as RGBA.
    let blocks = vec![0u8; 4096 * 4096 * 8];
    let tex = TexFile::parse(&build_tex_mips(
        7,
        16384,
        16384,
        &[(16384, 16384, &blocks[..])],
    ))
    .unwrap();
    drop(blocks);
    let r = tex.rgba8(0);
    assert!(
        matches!(r, Err(FormatError::Corrupt { .. })),
        "{:?}",
        r.map(|_| ())
    );
}

/// A texture whose single mipmap is an encoded image file.
fn build_encoded_tex(w: u32, h: u32, file: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"TEXV0005\0TEXI0001\0");
    for v in [0, 0, w, h, w, h, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(b"TEXB0003\0");
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&13i32.to_le_bytes()); // an encoded PNG
    out.extend_from_slice(&1u32.to_le_bytes());
    for v in [w, h, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&(file.len() as i32).to_le_bytes());
    out.extend_from_slice(file);
    out
}

#[test]
fn huge_embedded_image_is_refused() {
    // A grayscale PNG is 1 byte a pixel when decoded but 4 as RGBA.
    let (w, h) = (16384u32, 8192u32);
    let mut png = Vec::new();
    image::GrayImage::new(w, h)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let tex = TexFile::parse(&build_encoded_tex(w, h, &png)).unwrap();
    let r = tex.rgba8(0);
    assert!(
        matches!(r, Err(FormatError::Corrupt { .. })),
        "{:?}",
        r.map(|_| ())
    );
}

#[test]
fn embedded_png_decodes() {
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(3, 2, image::Rgba([9, 8, 7, 6]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let tex = TexFile::parse(&build_encoded_tex(3, 2, &png)).unwrap();
    assert!(matches!(tex.payload, TexPayload::EncodedImage));
    let img = tex.rgba8(0).unwrap();
    assert_eq!(img.dimensions(), (3, 2));
    assert_eq!(img.get_pixel(2, 1).0, [9, 8, 7, 6]);
}

#[test]
fn sprite_frames_are_fractions_of_the_image() {
    let assets_dir = require!(assets());
    let project = Project::load(&require!(wallpaper("itachi_old"))).unwrap();
    let vfs = Vfs::new(&project, Some(assets_dir)).unwrap();
    let tex = TexFile::parse(&vfs.read("materials/particle/fog/fog1.tex").unwrap()).unwrap();
    assert_eq!(tex.frames.len(), 64);
    let f = tex.frames[0];
    // An 8 by 8 sheet: each frame is an eighth of the 1024 pixel image.
    assert!(
        (f.width - 0.125).abs() < 1e-3 && (f.height - 0.125).abs() < 1e-3,
        "{f:?}"
    );
    let last = tex.frames[63];
    assert!(
        (last.x - 0.875).abs() < 1e-3 && (last.y - 0.875).abs() < 1e-3,
        "{last:?}"
    );
}

#[test]
fn lz4_size_is_bounded_by_the_packed_size() {
    // 100 bytes of packed data claiming to unpack to a 200 MiB mipmap.
    let (w, h) = (8192u32, 6400u32);
    let mut out = Vec::new();
    out.extend_from_slice(b"TEXV0005\0TEXI0001\0");
    for v in [0, 0, w, h, w, h, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(b"TEXB0003\0");
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(-1i32).to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    for v in [w, h, 1, w * h * 4, 100] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&[0x1f; 100]);
    match TexFile::parse(&out) {
        Err(FormatError::Corrupt { reason, .. }) => {
            assert!(reason.contains("cannot unpack"), "{reason}")
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
}
