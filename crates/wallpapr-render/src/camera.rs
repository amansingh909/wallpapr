//! Fitting the scene's orthographic space to the render target.

use glam::Mat4;

/// A rectangle in scene units (y up, origin at the bottom left).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// The part of a `scene`-sized orthographic space that fills a `target`
/// with the same shape, centered: the scene covers the target and is
/// cropped, never stretched.
pub fn cover_rect(scene: (f32, f32), target: (u32, u32)) -> Rect {
    let (sw, sh) = (scene.0.max(1.0), scene.1.max(1.0));
    let ta = target.0.max(1) as f32 / target.1.max(1) as f32;
    if ta > sw / sh {
        let h = sw / ta;
        Rect {
            x: 0.0,
            y: (sh - h) * 0.5,
            w: sw,
            h,
        }
    } else {
        let w = sh * ta;
        Rect {
            x: (sw - w) * 0.5,
            y: 0.0,
            w,
            h: sh,
        }
    }
}

/// Shrinks a rectangle around its center by the scene's zoom factor.
pub fn zoomed(r: Rect, zoom: f32) -> Rect {
    let z = zoom.clamp(0.1, 10.0);
    let (w, h) = (r.w / z, r.h / z);
    Rect {
        x: r.x + (r.w - w) * 0.5,
        y: r.y + (r.h - h) * 0.5,
        w,
        h,
    }
}

/// Projection of `r` to clip space with the scene's top at NDC `y = -1`,
/// which is framebuffer row 0: Wallpapr keeps the picture's top in row 0.
pub fn projection(r: Rect) -> Mat4 {
    ortho(r.x, r.x + r.w, r.y + r.h, r.y, -10000.0, 10000.0)
}

/// The OpenGL orthographic matrix mapping `left..right` to x -1..1,
/// `bottom..top` to y -1..1 and `near..far` to z -1..1.
pub fn ortho(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Mat4 {
    let (rl, tb, fnr) = (right - left, top - bottom, far - near);
    Mat4::from_cols_array(&[
        2.0 / rl,
        0.0,
        0.0,
        0.0,
        0.0,
        2.0 / tb,
        0.0,
        0.0,
        0.0,
        0.0,
        -2.0 / fnr,
        0.0,
        -(right + left) / rl,
        -(top + bottom) / tb,
        -(far + near) / fnr,
        1.0,
    ])
}

/// Maps a target pixel position (y down) to scene UV (0..1, y down) through
/// the visible rectangle.
pub fn pointer_uv(
    mouse: [f32; 2],
    target: (u32, u32),
    visible: Rect,
    scene: (f32, f32),
) -> [f32; 2] {
    let u = mouse[0] / target.0.max(1) as f32;
    let v = mouse[1] / target.1.max(1) as f32;
    let sx = visible.x + u * visible.w;
    let sy_top = (scene.1 - (visible.y + visible.h)) + v * visible.h;
    [
        (sx / scene.0.max(1.0)).clamp(0.0, 1.0),
        (sy_top / scene.1.max(1.0)).clamp(0.0, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_puts_scene_top_in_row_zero() {
        let p = projection(Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 50.0,
        });
        let top = p.project_point3(glam::Vec3::new(0.0, 50.0, 0.0));
        let bottom = p.project_point3(glam::Vec3::new(100.0, 0.0, 0.0));
        assert!(
            (top.x + 1.0).abs() < 1e-5 && (top.y + 1.0).abs() < 1e-5,
            "{top}"
        );
        assert!(
            (bottom.x - 1.0).abs() < 1e-5 && (bottom.y - 1.0).abs() < 1e-5,
            "{bottom}"
        );
    }

    #[test]
    fn pointer_center_maps_to_scene_center() {
        let r = cover_rect((2560.0, 1080.0), (1280, 720));
        let uv = pointer_uv([640.0, 360.0], (1280, 720), r, (2560.0, 1080.0));
        assert!(
            (uv[0] - 0.5).abs() < 1e-4 && (uv[1] - 0.5).abs() < 1e-4,
            "{uv:?}"
        );
    }
}
