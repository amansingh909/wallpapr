// Ported from anima src/render/scene.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Object transforms: local origin, Euler angles and scale, parent chains
//! and alignment. Matrix math uses glam.

use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};
use wallpapr_formats::UserProperties;
use wallpapr_formats::scene::SceneObject;

/// `translate(origin) * rotate(z, y, x) * scale`, as anima composes it.
/// A zero x or y scale counts as 1.
pub fn local_matrix(origin: Vec3, scale: Vec3, angles: Vec3) -> Mat4 {
    let s = Vec3::new(
        if scale.x == 0.0 { 1.0 } else { scale.x },
        if scale.y == 0.0 { 1.0 } else { scale.y },
        scale.z,
    );
    Mat4::from_scale_rotation_translation(
        s,
        Quat::from_euler(EulerRot::ZYX, angles.z, angles.y, angles.x),
        origin,
    )
}

/// The world matrix of every object. A root object without an origin sits
/// at the scene's center; parents more than 32 deep, missing or cyclic,
/// count as the scene root.
pub fn world_matrices(objects: &[SceneObject], props: &UserProperties, ortho: Vec2) -> Vec<Mat4> {
    let index_of = |id: i64| objects.iter().position(|o| o.id == id);
    let locals: Vec<Mat4> = objects
        .iter()
        .map(|o| {
            let has_origin = o.raw.get("origin").is_some_and(|v| !v.is_null());
            let origin = if has_origin || o.parent.is_some() {
                o.origin.resolve(props)
            } else {
                Vec3::new(ortho.x * 0.5, ortho.y * 0.5, 0.0)
            };
            local_matrix(origin, o.scale.resolve(props), o.angles.resolve(props))
        })
        .collect();
    let mut out: Vec<Option<Mat4>> = vec![None; objects.len()];
    fn resolve(
        i: usize,
        objects: &[SceneObject],
        locals: &[Mat4],
        out: &mut [Option<Mat4>],
        index_of: &dyn Fn(i64) -> Option<usize>,
        depth: usize,
    ) -> Mat4 {
        if let Some(m) = out[i] {
            return m;
        }
        let parent = if depth > 32 {
            Mat4::IDENTITY
        } else {
            objects[i]
                .parent
                .and_then(index_of)
                .filter(|&p| p != i)
                .map(|p| resolve(p, objects, locals, out, index_of, depth + 1))
                .unwrap_or(Mat4::IDENTITY)
        };
        let m = parent * locals[i];
        out[i] = Some(m);
        m
    }
    (0..objects.len())
        .map(|i| resolve(i, objects, &locals, &mut out, &index_of, 0))
        .collect()
}

/// How far to shift a layer's quad, in units of its size, so the origin
/// lands on the named edge: `left` gives +0.5 in x, `top` gives -0.5 in y.
pub fn alignment_offset(alignment: &str) -> Vec2 {
    let a = alignment.trim().to_ascii_lowercase();
    let x = if a.contains("left") {
        0.5
    } else if a.contains("right") {
        -0.5
    } else {
        0.0
    };
    let y = if a.contains("bottom") {
        0.5
    } else if a.contains("top") {
        -0.5
    } else {
        0.0
    };
    Vec2::new(x, y)
}

/// The model matrix of a quad spanning -1..1 for a layer of `size`.
pub fn layer_matrix(world: Mat4, size: Vec2, alignment: Vec2) -> Mat4 {
    world
        * Mat4::from_translation((alignment * size).extend(0.0))
        * Mat4::from_scale((size * 0.5).extend(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_matrix_orders_scale_rotate_translate() {
        let m = local_matrix(
            Vec3::new(10.0, 20.0, 0.0),
            Vec3::new(2.0, 2.0, 1.0),
            Vec3::new(0.0, 0.0, std::f32::consts::FRAC_PI_2),
        );
        let p = m.transform_point3(Vec3::new(1.0, 0.0, 0.0));
        assert!((p - Vec3::new(10.0, 22.0, 0.0)).length() < 1e-4, "{p}");
    }

    #[test]
    fn alignment_shifts() {
        assert_eq!(alignment_offset("topleft"), Vec2::new(0.5, -0.5));
        assert_eq!(alignment_offset("center"), Vec2::ZERO);
        assert_eq!(alignment_offset("Bottom Right"), Vec2::new(-0.5, 0.5));
    }
}
