//! Square thumbnails of wallpaper previews.

use std::path::Path;

use image::imageops::FilterType;

/// The grid's thumbnail size in pixels.
pub const SIZE: u32 = 256;

/// A preview as a `SIZE` square, RGBA: decoded (a GIF's first frame),
/// cropped to its middle square and scaled. `None` when the file is
/// missing or not a picture.
pub fn load(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    load_sized(path, SIZE)
}

/// Like [`load`], at `size` pixels.
pub fn load_sized(path: &Path, size: u32) -> Option<(u32, u32, Vec<u8>)> {
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let side = w.min(h);
    let square = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    let out = square
        .resize_exact(size, size, FilterType::Triangle)
        .to_rgba8();
    Some((size, size, out.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn picture(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255])
        })
    }

    #[test]
    fn thumbnail_is_256() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        picture(640, 360).save(&png).unwrap();
        let jpg = dir.path().join("b.jpg");
        image::DynamicImage::ImageRgba8(picture(300, 500))
            .to_rgb8()
            .save(&jpg)
            .unwrap();
        let gif = dir.path().join("c.gif");
        {
            let f = std::fs::File::create(&gif).unwrap();
            let mut enc = image::codecs::gif::GifEncoder::new(f);
            let frames = (0..3).map(|_| image::Frame::new(picture(120, 80)));
            enc.encode_frames(frames).unwrap();
        }
        for p in [&png, &jpg, &gif] {
            let (w, h, px) = load(p).unwrap_or_else(|| panic!("{}", p.display()));
            assert_eq!((w, h), (256, 256), "{}", p.display());
            assert_eq!(px.len(), 256 * 256 * 4);
        }
    }

    #[test]
    fn missing_preview_is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(&dir.path().join("nope.jpg")).is_none());
        let junk = dir.path().join("junk.png");
        std::fs::write(&junk, b"not a picture").unwrap();
        assert!(load(&junk).is_none());
    }
}
