//! Scoring how alike two renders are.

use image::RgbaImage;

/// SSIM on luma and the mean absolute RGB difference (0 to 255).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    pub ssim: f32,
    pub mad: f32,
}

// Calibrated on 2026-12-15 with anima's own renders at 40 frames against
// 44 frames of the same 13 scenes (natural frame to frame variation, all
// must pass) and open-wallpaper-engine's GT-R render, which is known to be
// wrong, against anima's (must fail):
//   worst natural variation: ssim 0.8115 (dino_run), mad 7.84 (shimmering_particles)
//   wrong render:            ssim 0.7266, mad 16.68
// Each limit sits halfway between the two.

/// Lowest SSIM that passes.
pub const SSIM_MIN: f32 = 0.769;
/// Highest mean absolute difference that passes.
pub const MAD_MAX: f32 = 12.26;

impl Score {
    pub fn passes(&self) -> bool {
        self.ssim >= SSIM_MIN && self.mad <= MAD_MAX
    }
}

/// The comparison size.
const W: u32 = 320;
const H: u32 = 180;

/// Crops the centered 16:9 part and shrinks it to 320x180.
fn normalize(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let (cw, ch) = if w * 9 > h * 16 {
        ((h * 16 / 9).max(1), h)
    } else {
        (w, (w * 9 / 16).max(1))
    };
    let cropped = image::imageops::crop_imm(img, (w - cw) / 2, (h - ch) / 2, cw, ch).to_image();
    image::imageops::resize(&cropped, W, H, image::imageops::FilterType::Triangle)
}

fn luma(img: &RgbaImage) -> Vec<f32> {
    img.pixels()
        .map(|p| 0.299 * p.0[0] as f32 + 0.587 * p.0[1] as f32 + 0.114 * p.0[2] as f32)
        .collect()
}

/// Mean SSIM over 8x8 windows with stride 4.
fn ssim(a: &[f32], b: &[f32]) -> f32 {
    const C1: f32 = (0.01 * 255.0) * (0.01 * 255.0);
    const C2: f32 = (0.03 * 255.0) * (0.03 * 255.0);
    let (w, h) = (W as usize, H as usize);
    let (mut sum, mut n) = (0.0f64, 0usize);
    for y in (0..=h - 8).step_by(4) {
        for x in (0..=w - 8).step_by(4) {
            let (mut ma, mut mb) = (0.0f32, 0.0f32);
            for j in 0..8 {
                for i in 0..8 {
                    ma += a[(y + j) * w + x + i];
                    mb += b[(y + j) * w + x + i];
                }
            }
            ma /= 64.0;
            mb /= 64.0;
            let (mut va, mut vb, mut cov) = (0.0f32, 0.0f32, 0.0f32);
            for j in 0..8 {
                for i in 0..8 {
                    let da = a[(y + j) * w + x + i] - ma;
                    let db = b[(y + j) * w + x + i] - mb;
                    va += da * da;
                    vb += db * db;
                    cov += da * db;
                }
            }
            va /= 64.0;
            vb /= 64.0;
            cov /= 64.0;
            let s = ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            sum += s as f64;
            n += 1;
        }
    }
    (sum / n as f64) as f32
}

/// Scores two renders: both are cropped to their centered 16:9 part and
/// shrunk to 320x180 with a triangle filter, then compared by SSIM on luma
/// (0.299 R + 0.587 G + 0.114 B, 8x8 windows, stride 4) and the mean
/// absolute difference over R, G and B.
pub fn compare(a: &RgbaImage, b: &RgbaImage) -> Score {
    let (na, nb) = (normalize(a), normalize(b));
    let mad = na
        .pixels()
        .zip(nb.pixels())
        .map(|(p, q)| {
            (0..3)
                .map(|c| (p.0[c] as i32 - q.0[c] as i32).unsigned_abs())
                .sum::<u32>() as f64
        })
        .sum::<f64>()
        / (W * H * 3) as f64;
    Score {
        ssim: ssim(&luma(&na), &luma(&nb)),
        mad: mad as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient() -> RgbaImage {
        RgbaImage::from_fn(640, 360, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, ((x * y) % 251) as u8, 255])
        })
    }

    #[test]
    fn identical_scores_perfect() {
        let a = gradient();
        let s = compare(&a, &a);
        assert!(s.ssim > 0.999, "{s:?}");
        assert_eq!(s.mad, 0.0);
        assert!(s.passes());
    }

    #[test]
    fn inverted_fails() {
        let a = gradient();
        let mut b = a.clone();
        for p in b.pixels_mut() {
            for c in &mut p.0[..3] {
                *c = 255 - *c;
            }
        }
        let s = compare(&a, &b);
        assert!(!s.passes(), "{s:?}");
    }

    #[test]
    fn small_noise_passes() {
        let a = gradient();
        let mut b = a.clone();
        let mut seed: u32 = 0xC0FF_EE11;
        for p in b.pixels_mut() {
            for c in &mut p.0[..3] {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let d = (seed % 7) as i32 - 3;
                *c = (*c as i32 + d).clamp(0, 255) as u8;
            }
        }
        let s = compare(&a, &b);
        assert!(s.passes(), "{s:?}");
    }

    #[test]
    fn different_shapes_are_cropped_to_16_9() {
        let wide = RgbaImage::from_pixel(2560, 1080, image::Rgba([10, 20, 30, 255]));
        let tall = RgbaImage::from_pixel(1280, 720, image::Rgba([10, 20, 30, 255]));
        let s = compare(&wide, &tall);
        assert_eq!(s.mad, 0.0);
    }
}
