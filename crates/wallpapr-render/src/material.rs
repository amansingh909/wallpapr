//! Shader loading and combo building for material passes.

use std::collections::{BTreeMap, HashMap};

use wallpapr_formats::{FormatError, Vfs};
use wallpapr_shader::Reflection;

/// Reads `shaders/<name>.vert` and `shaders/<name>.frag`.
pub fn load_shader_source(vfs: &Vfs, name: &str) -> Result<(String, String), FormatError> {
    Ok((
        vfs.read_string(&format!("shaders/{name}.vert"))?,
        vfs.read_string(&format!("shaders/{name}.frag"))?,
    ))
}

/// The combos a pass compiles with, in anima's order: the shader's
/// defaults, then the material pass's combos, then 1 for each texture slot
/// that declares a combo and has a texture bound, then each layer of
/// `overrides` in order (effect pass, then the scene's per-pass override),
/// so values the scene sets win.
pub fn build_combos(
    refl: &Reflection,
    material: &HashMap<String, i32>,
    overrides: &[&HashMap<String, i32>],
    bound: &dyn Fn(u32) -> bool,
) -> BTreeMap<String, i32> {
    let mut out = refl.combo_defaults.clone();
    for (k, v) in material {
        out.insert(k.clone(), *v);
    }
    for slot in &refl.textures {
        if let Some(combo) = &slot.combo
            && bound(slot.index)
        {
            out.insert(combo.clone(), 1);
        }
    }
    for layer in overrides {
        for (k, v) in layer.iter() {
            out.insert(k.clone(), *v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use wallpapr_shader::TextureSlot;

    #[test]
    fn combo_order_matches_anima() {
        let refl = Reflection {
            combo_defaults: [("MASK".to_string(), 0), ("MODE".to_string(), 1)].into(),
            textures: vec![TextureSlot {
                index: 1,
                default: None,
                combo: Some("MASK".into()),
                material_key: None,
            }],
            ..Default::default()
        };
        let material: HashMap<String, i32> =
            [("MASK".to_string(), 0), ("MODE".to_string(), 2)].into();
        let scene: HashMap<String, i32> = [("MODE".to_string(), 3)].into();
        let c = build_combos(&refl, &material, &[&scene], &|slot| slot == 1);
        assert_eq!(c["MASK"], 1, "a bound texture beats the material's value");
        assert_eq!(c["MODE"], 3, "the scene's value wins");
        let unbound = build_combos(&refl, &material, &[], &|_| false);
        assert_eq!((unbound["MASK"], unbound["MODE"]), (0, 2));
    }
}
