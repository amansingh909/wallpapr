// Ported from kabe crates/wpe-core/src/lib.rs at d78c5a2 (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Small helpers shared by the readers.

use glam::{Vec2, Vec3, Vec4};

fn floats(s: &str) -> impl Iterator<Item = f32> + '_ {
    s.split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse::<f32>().ok())
}

/// Parses a space separated vector string like `"1.0 0.5"`; missing parts
/// come from `default`.
pub fn parse_vec2(s: &str, default: Vec2) -> Vec2 {
    let mut it = floats(s);
    Vec2::new(
        it.next().unwrap_or(default.x),
        it.next().unwrap_or(default.y),
    )
}

/// Like [`parse_vec2`] with three parts.
pub fn parse_vec3(s: &str, default: Vec3) -> Vec3 {
    let mut it = floats(s);
    Vec3::new(
        it.next().unwrap_or(default.x),
        it.next().unwrap_or(default.y),
        it.next().unwrap_or(default.z),
    )
}

/// Like [`parse_vec2`] with four parts.
pub fn parse_vec4(s: &str, default: Vec4) -> Vec4 {
    let mut it = floats(s);
    Vec4::new(
        it.next().unwrap_or(default.x),
        it.next().unwrap_or(default.y),
        it.next().unwrap_or(default.z),
        it.next().unwrap_or(default.w),
    )
}

/// Strips a UTF-8 byte order mark.
pub fn strip_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

/// Normalizes a path from a wallpaper file: backslashes become `/`, a
/// leading `./` or `/` is dropped and repeated `/` collapse.
pub fn normalize_path(p: &str) -> String {
    let s = p.replace('\\', "/");
    let mut out = String::with_capacity(s.len());
    for part in s.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_cases() {
        assert_eq!(normalize_path("\\materials\\a.tex"), "materials/a.tex");
        assert_eq!(normalize_path("./materials/a.tex"), "materials/a.tex");
        assert_eq!(normalize_path("/materials//a.tex"), "materials/a.tex");
        assert_eq!(normalize_path(""), "");
    }

    #[test]
    fn vec_parsing() {
        assert_eq!(
            parse_vec3("1 2", Vec3::splat(9.0)),
            Vec3::new(1.0, 2.0, 9.0)
        );
        assert_eq!(parse_vec2("0.5,0.25", Vec2::ZERO), Vec2::new(0.5, 0.25));
    }
}
