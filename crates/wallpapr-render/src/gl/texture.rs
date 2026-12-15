//! Texture upload.
//!
//! Like anima, a texture is decoded to RGBA, cropped to its image size and
//! uploaded with generated mipmaps. A DXT texture whose image fills the
//! whole stored texture and that carries its full mipmap chain is
//! uploaded compressed instead, which keeps it 4 to 8 times smaller in
//! video memory and looks the same.

use glow::HasContext;
use wallpapr_formats::tex::{TexFile, TexFormat, TexPayload};

use super::GlCaps;

/// A texture on the GPU.
#[derive(Debug)]
pub struct GpuTexture {
    pub tex: glow::Texture,
    /// The size of the GPU texture.
    pub texture_size: (u32, u32),
    /// The part of the texture the picture fills.
    pub image_size: (u32, u32),
    /// `image_size / texture_size`.
    pub uv_scale: (f32, f32),
    pub format: TexFormat,
    /// Uploaded as DXT blocks rather than RGBA.
    pub compressed: bool,
    /// Animation frames of a sprite sheet texture.
    pub frames: Vec<wallpapr_formats::tex::SpriteFrame>,
}

fn full_mip_chain(tex: &TexFile) -> bool {
    let (w, h) = tex.texture_size;
    let levels = 32 - w.max(h).leading_zeros();
    tex.mipmaps.len() == levels as usize
        && tex
            .mipmaps
            .iter()
            .enumerate()
            .all(|(i, m)| m.width == (w >> i).max(1) && m.height == (h >> i).max(1))
}

fn set_params(gl: &glow::Context, nearest: bool, clamp: bool) {
    // SAFETY: a texture is bound to TEXTURE_2D by the caller.
    unsafe {
        // anima filters minification trilinearly even for nearest textures.
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR_MIPMAP_LINEAR as i32,
        );
        let mag = if nearest { glow::NEAREST } else { glow::LINEAR };
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, mag as i32);
        let wrap = if clamp {
            glow::CLAMP_TO_EDGE
        } else {
            glow::REPEAT
        } as i32;
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, wrap);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, wrap);
    }
}

impl GpuTexture {
    /// Uploads a parsed texture.
    pub fn upload(gl: &glow::Context, tex: &TexFile, caps: &GlCaps) -> anyhow::Result<GpuTexture> {
        let nearest = tex.flags.no_interpolation();
        let clamp = tex.flags.clamp_uvs();
        let compressed_ok = caps.s3tc
            && tex.payload == TexPayload::Raw
            && tex.format.is_dxt()
            && tex.image_size == tex.texture_size
            && full_mip_chain(tex);
        if compressed_ok {
            let internal = match tex.format {
                TexFormat::Dxt1 => glow::COMPRESSED_RGBA_S3TC_DXT1_EXT,
                TexFormat::Dxt3 => glow::COMPRESSED_RGBA_S3TC_DXT3_EXT,
                _ => glow::COMPRESSED_RGBA_S3TC_DXT5_EXT,
            };
            // SAFETY: a context is current; every level's data is the size
            // its format needs (checked when the file was parsed).
            let t = unsafe {
                let t = gl.create_texture().map_err(anyhow::Error::msg)?;
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                for (level, m) in tex.mipmaps.iter().enumerate() {
                    let size = tex.format.data_size(m.width, m.height);
                    gl.compressed_tex_image_2d(
                        glow::TEXTURE_2D,
                        level as i32,
                        internal as i32,
                        m.width as i32,
                        m.height as i32,
                        0,
                        size as i32,
                        &m.data[..size],
                    );
                }
                set_params(gl, nearest, clamp);
                gl.bind_texture(glow::TEXTURE_2D, None);
                t
            };
            return Ok(GpuTexture {
                tex: t,
                texture_size: tex.texture_size,
                image_size: tex.image_size,
                uv_scale: (1.0, 1.0),
                format: tex.format,
                compressed: true,
                frames: tex.frames.clone(),
            });
        }
        let mut img = tex.rgba8(0)?;
        let (iw, ih) = tex.image_size;
        if iw <= img.width() && ih <= img.height() && (iw, ih) != img.dimensions() {
            img = image::imageops::crop_imm(&img, 0, 0, iw, ih).to_image();
        }
        let mut out = Self::from_rgba(gl, &img, nearest, clamp)?;
        out.format = tex.format;
        out.frames = tex.frames.clone();
        Ok(out)
    }

    /// Uploads an RGBA image with generated mipmaps.
    pub fn from_rgba(
        gl: &glow::Context,
        img: &image::RgbaImage,
        nearest: bool,
        clamp: bool,
    ) -> anyhow::Result<GpuTexture> {
        let (w, h) = img.dimensions();
        // SAFETY: a context is current and `img` holds w*h RGBA pixels.
        let t = unsafe {
            let t = gl.create_texture().map_err(anyhow::Error::msg)?;
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                w as i32,
                h as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(img.as_raw())),
            );
            set_params(gl, nearest, clamp);
            gl.generate_mipmap(glow::TEXTURE_2D);
            gl.bind_texture(glow::TEXTURE_2D, None);
            t
        };
        Ok(GpuTexture {
            tex: t,
            texture_size: (w, h),
            image_size: (w, h),
            uv_scale: (1.0, 1.0),
            format: TexFormat::Rgba8888,
            compressed: false,
            frames: Vec::new(),
        })
    }

    pub fn destroy(self, gl: &glow::Context) {
        // SAFETY: a context is current; the texture is not used afterwards.
        unsafe { gl.delete_texture(self.tex) };
    }
}
