//! The side-by-side sheet for looking at renders.

use std::path::Path;

use image::{Rgba, RgbaImage};

/// Cell size in the sheet.
pub const CELL_W: u32 = 480;
pub const CELL_H: u32 = 270;
const GAP: u32 = 4;

/// Scales `img` to fit a cell, centered on black (letterboxed).
pub fn letterbox(img: &RgbaImage) -> RgbaImage {
    let mut cell = RgbaImage::from_pixel(CELL_W, CELL_H, Rgba([0, 0, 0, 255]));
    let (w, h) = img.dimensions();
    let scale = (CELL_W as f32 / w.max(1) as f32).min(CELL_H as f32 / h.max(1) as f32);
    let (sw, sh) = (
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    );
    let small = image::imageops::resize(img, sw, sh, image::imageops::FilterType::Triangle);
    image::imageops::overlay(
        &mut cell,
        &small,
        ((CELL_W - sw) / 2) as i64,
        ((CELL_H - sh) / 2) as i64,
    );
    cell
}

/// A gray cell standing in for a missing image.
pub fn missing_cell() -> RgbaImage {
    RgbaImage::from_fn(CELL_W, CELL_H, |x, y| {
        if (x / 16 + y / 16) % 2 == 0 {
            Rgba([60, 60, 60, 255])
        } else {
            Rgba([90, 90, 90, 255])
        }
    })
}

/// Reads a wallpaper's preview image (the first frame of a GIF).
/// Only a plain relative path inside the wallpaper folder is read.
pub fn load_preview(dir: &Path, preview: Option<&str>) -> Option<RgbaImage> {
    let rel = Path::new(preview?);
    let plain = rel
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)));
    if !plain {
        return None;
    }
    image::open(dir.join(rel)).ok().map(|i| i.to_rgba8())
}

/// Stacks rows of cells with a small gap.
pub fn assemble(rows: &[Vec<RgbaImage>]) -> RgbaImage {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
    let w = cols * CELL_W + (cols.saturating_sub(1)) * GAP;
    let h = rows.len() as u32 * CELL_H + (rows.len() as u32).saturating_sub(1) * GAP;
    let mut out = RgbaImage::from_pixel(w.max(1), h.max(1), Rgba([24, 24, 24, 255]));
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            image::imageops::overlay(
                &mut out,
                cell,
                (c as u32 * (CELL_W + GAP)) as i64,
                (r as u32 * (CELL_H + GAP)) as i64,
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letterbox_keeps_shape() {
        let wide = RgbaImage::from_pixel(2560, 1080, Rgba([255, 0, 0, 255]));
        let cell = letterbox(&wide);
        assert_eq!(cell.dimensions(), (CELL_W, CELL_H));
        assert_eq!(
            cell.get_pixel(CELL_W / 2, 2).0,
            [0, 0, 0, 255],
            "bars above a wide image"
        );
        assert_eq!(cell.get_pixel(CELL_W / 2, CELL_H / 2).0, [255, 0, 0, 255]);
    }

    #[test]
    fn assemble_lays_out_rows() {
        let rows = vec![vec![missing_cell(), missing_cell(), missing_cell()]; 2];
        let sheet = assemble(&rows);
        assert_eq!(sheet.dimensions(), (3 * CELL_W + 2 * GAP, 2 * CELL_H + GAP));
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn preview_outside_the_folder_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let wp = tmp.path().join("wp");
        std::fs::create_dir_all(&wp).unwrap();
        RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 255]))
            .save(tmp.path().join("outside.png"))
            .unwrap();
        RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 255]))
            .save(wp.join("preview.png"))
            .unwrap();
        assert!(load_preview(&wp, Some("preview.png")).is_some());
        assert!(load_preview(&wp, Some("../outside.png")).is_none());
        let abs = tmp.path().join("outside.png");
        assert!(load_preview(&wp, Some(abs.to_str().unwrap())).is_none());
    }
}
