//! Loads and caches a scene's textures.

use std::collections::HashMap;
use std::rc::Rc;

use wallpapr_formats::tex::TexFile;
use wallpapr_formats::{FormatError, Vfs};

use crate::gl::{GlCaps, GpuTexture};

/// Textures by name, each uploaded once.
#[derive(Default)]
pub struct TextureCache {
    map: HashMap<String, Rc<GpuTexture>>,
}

/// Small textures Wallpaper Engine materials expect to exist. They are
/// generated here (the same ones anima generates), not copied from it.
fn builtin(name: &str) -> Option<(image::RgbaImage, bool)> {
    let solid = |px: [u8; 4], n: u32| image::RgbaImage::from_pixel(n, n, image::Rgba(px));
    Some(match name {
        "util/white" => (solid([255; 4], 4), true),
        "util/black" => (solid([0, 0, 0, 255], 4), true),
        "util/transparent" => (solid([0; 4], 4), true),
        "util/noflow" => (solid([128, 128, 255, 255], 64), true),
        "util/noise" => {
            let mut s: u32 = 0x1234_5678 | 1;
            let img = image::RgbaImage::from_fn(256, 256, |_, _| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let v = (s >> 24) as u8;
                image::Rgba([v, v, v, 255])
            });
            (img, false)
        }
        _ => return None,
    })
}

impl TextureCache {
    /// A texture by its material name (`materials/<name>.tex`). A missing
    /// file falls back to a generated texture for the `util/` names that
    /// have one; otherwise the error says where it looked.
    pub fn get(
        &mut self,
        gl: &glow::Context,
        vfs: &Vfs,
        caps: &GlCaps,
        name: &str,
    ) -> anyhow::Result<Rc<GpuTexture>> {
        let given = name.trim().replace('\\', "/");
        // Cache by lowercase name, read by the name as written.
        let key = given.to_ascii_lowercase();
        if let Some(t) = self.map.get(&key) {
            return Ok(t.clone());
        }
        let path = if key.ends_with(".tex") {
            given.clone()
        } else {
            format!("materials/{given}.tex")
        };
        let tex = match vfs.read(&path) {
            Ok(bytes) => Rc::new(GpuTexture::upload(gl, &TexFile::parse(&bytes)?, caps)?),
            Err(e @ FormatError::Missing { .. }) => match builtin(key.trim_end_matches(".tex")) {
                Some((img, clamp)) => Rc::new(GpuTexture::from_rgba(gl, &img, false, clamp)?),
                None => return Err(e.into()),
            },
            Err(e) => return Err(e.into()),
        };
        self.map.insert(key, tex.clone());
        Ok(tex)
    }

    /// Frees every texture no one else holds.
    pub fn destroy(self, gl: &glow::Context) {
        for (_, t) in self.map {
            if let Ok(t) = Rc::try_unwrap(t) {
                t.destroy(gl);
            }
        }
    }
}
