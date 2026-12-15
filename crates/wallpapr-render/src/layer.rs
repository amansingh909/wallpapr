//! Image layers.

use glam::Vec2;
use wallpapr_formats::material::{MaterialData, ModelData};
use wallpapr_formats::scene::ImageObject;

use crate::effect::EffectChain;
use crate::material::{CompiledPass, LoadCtx, PassOverrides, TextureSource};
use crate::transform::alignment_offset;

/// An image object ready to draw.
pub struct ImageLayer {
    /// Index of the object in the scene's object list.
    pub object: usize,
    pub name: String,
    pub pass: CompiledPass,
    /// Size in scene units before the object's scale.
    pub size: Vec2,
    pub alignment: Vec2,
    /// The layer's effects, if any loaded.
    pub effects: Option<EffectChain>,
}

impl ImageLayer {
    /// Loads the model and material and compiles the material's first pass
    /// (as anima, a layer draws one pass).
    pub fn load(
        ctx: &mut LoadCtx,
        object: usize,
        name: &str,
        img: &ImageObject,
    ) -> anyhow::Result<(ImageLayer, Vec<crate::Skipped>)> {
        use anyhow::Context as _;
        let vfs = ctx.vfs;
        if img.model_path.to_ascii_lowercase().ends_with(".mdl") {
            anyhow::bail!("{}: 3D models are not supported yet", img.model_path);
        }
        let model = ModelData::parse(&vfs.read(&img.model_path)?)
            .with_context(|| img.model_path.clone())?;
        let material = MaterialData::parse(&vfs.read(&model.material)?)
            .with_context(|| model.material.clone())?;
        let first = material
            .passes
            .first()
            .ok_or_else(|| anyhow::anyhow!("{} has no passes", model.material))?;
        let over = PassOverrides {
            textures: img.instance_textures.clone(),
            ..Default::default()
        };
        let pass = CompiledPass::compile(ctx, first, &over)?;
        let tex0 = pass
            .textures
            .iter()
            .find_map(|(slot, src)| match (slot, src) {
                (0, TextureSource::File(t)) => {
                    Some(Vec2::new(t.image_size.0 as f32, t.image_size.1 as f32))
                }
                _ => None,
            });
        let size = if img.size.x > 0.0 && img.size.y > 0.0 {
            img.size
        } else if let (Some(w), Some(h)) = (model.width, model.height) {
            Vec2::new(w, h)
        } else {
            tex0.unwrap_or(Vec2::splat(256.0))
        };
        let (chain, mut skipped) = if img.effects.is_empty() {
            (None, Vec::new())
        } else {
            let (c, s) = EffectChain::load(ctx, &img.effects);
            (Some(c).filter(|c| !c.is_empty()), s)
        };
        for s in &mut skipped {
            s.what = format!("layer {name} {}", s.what);
        }
        let layer = ImageLayer {
            object,
            name: name.to_string(),
            pass,
            size,
            alignment: alignment_offset(&img.alignment),
            effects: chain,
        };
        Ok((layer, skipped))
    }

    pub fn destroy(self, gl: &glow::Context) {
        self.pass.destroy(gl);
        if let Some(e) = self.effects {
            e.destroy(gl);
        }
    }
}
