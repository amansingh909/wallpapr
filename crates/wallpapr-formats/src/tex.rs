// Ported from kabe crates/wpe-formats/src/tex.rs at d78c5a2 and anima src/pkg.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Wallpaper Engine `.tex` textures.
//!
//! Layout: `TEXV0005`, `TEXI0001`, the format, flags, texture size, image
//! size and one unknown word, then a `TEXB000n` container holding one or
//! more images, each a chain of mipmaps (raw, LZ4 packed, or an encoded
//! PNG/JPEG/... file), and for animated textures a trailing `TEXS000n`
//! frame table.

use image::RgbaImage;

use crate::error::FormatError;

/// Largest width or height accepted.
pub const MAX_DIM: u32 = 16384;
/// Largest unpacked mipmap accepted, and the largest RGBA image
/// [`TexFile::rgba8`] will produce.
pub const MAX_UNPACKED: usize = 256 << 20;
/// Largest total of all of image 0's unpacked mipmaps.
pub const MAX_TOTAL: usize = 512 << 20;
/// Most mipmaps per image: a 16384 texture has 15 levels.
pub const MAX_MIPS: u32 = 16;
const MAX_FRAMES: u32 = 4096;
const FILE: &str = "texture";

/// Pixel formats Wallpapr reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum TexFormat {
    Rgba8888 = 0,
    Dxt5 = 4,
    Dxt3 = 6,
    Dxt1 = 7,
    Rg88 = 8,
    R8 = 9,
}

impl TexFormat {
    fn from_u32(v: u32) -> Option<TexFormat> {
        Some(match v {
            0 => Self::Rgba8888,
            4 => Self::Dxt5,
            6 => Self::Dxt3,
            7 => Self::Dxt1,
            8 => Self::Rg88,
            9 => Self::R8,
            _ => return None,
        })
    }

    /// Whether the format is a DXT (S3TC) block format.
    pub fn is_dxt(self) -> bool {
        matches!(self, Self::Dxt1 | Self::Dxt3 | Self::Dxt5)
    }

    /// Bytes a `w` by `h` mipmap takes in this format.
    pub fn data_size(self, w: u32, h: u32) -> usize {
        let (w, h) = (w as usize, h as usize);
        let blocks = w.div_ceil(4) * h.div_ceil(4);
        match self {
            Self::Rgba8888 => w * h * 4,
            Self::Rg88 => w * h * 2,
            Self::R8 => w * h,
            Self::Dxt1 => blocks * 8,
            Self::Dxt3 | Self::Dxt5 => blocks * 16,
        }
    }
}

/// Texture flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TexFlags(pub u32);

impl TexFlags {
    pub fn no_interpolation(self) -> bool {
        self.0 & 1 != 0
    }
    pub fn clamp_uvs(self) -> bool {
        self.0 & 2 != 0
    }
    pub fn is_sprite_sheet(self) -> bool {
        self.0 & 4 != 0
    }
    pub fn is_video(self) -> bool {
        self.0 & 0x20 != 0
    }
}

/// What the first mipmap of image 0 holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TexPayload {
    /// Pixels in [`TexFile::format`], one entry per mipmap.
    Raw,
    /// An encoded image file (PNG, JPEG, ...) in `mipmaps[0]`.
    EncodedImage,
    /// An MP4 file in `mipmaps[0]`.
    Video,
}

/// One mipmap, already unpacked from LZ4.
#[derive(Debug, Clone)]
pub struct TexMipmap {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// One frame of an animated texture, in UV space of the image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpriteFrame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Seconds the frame shows.
    pub duration: f32,
}

/// A parsed texture. Only image 0 is kept.
#[derive(Debug, Clone)]
pub struct TexFile {
    pub format: TexFormat,
    pub flags: TexFlags,
    /// The stored (padded, often power of two) size.
    pub texture_size: (u32, u32),
    /// The part of the texture the picture fills.
    pub image_size: (u32, u32),
    pub payload: TexPayload,
    pub mipmaps: Vec<TexMipmap>,
    pub frames: Vec<SpriteFrame>,
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

fn corrupt(reason: impl Into<String>) -> FormatError {
    FormatError::corrupt(FILE, reason)
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, len: usize) -> Result<&'a [u8], FormatError> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|&e| e <= self.buf.len())
            .ok_or_else(|| {
                corrupt(format!(
                    "needs {len} bytes at offset {} but has {}",
                    self.pos,
                    self.buf.len()
                ))
            })?;
        let out = &self.buf[self.pos..end];
        self.pos = end;
        Ok(out)
    }
    fn u32(&mut self) -> Result<u32, FormatError> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, FormatError> {
        Ok(i32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, FormatError> {
        Ok(f32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn skip_cstring(&mut self) -> Result<(), FormatError> {
        let nul = self.buf[self.pos..]
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| corrupt("unterminated string"))?;
        self.pos += nul + 1;
        Ok(())
    }
    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }
}

fn check_dims(what: &str, w: u32, h: u32) -> Result<(), FormatError> {
    if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM {
        return Err(corrupt(format!("{what} {w}x{h} is outside 1 to {MAX_DIM}")));
    }
    Ok(())
}

fn nonneg(v: i32, what: &str) -> Result<usize, FormatError> {
    usize::try_from(v).map_err(|_| corrupt(format!("negative {what} {v}")))
}

impl TexFile {
    /// Parses a texture. Any truncation, unknown container or format, or
    /// size beyond the limits gives [`FormatError::Corrupt`].
    pub fn parse(bytes: &[u8]) -> Result<TexFile, FormatError> {
        let mut r = Reader { buf: bytes, pos: 0 };
        if r.bytes(9)? != b"TEXV0005\0" || r.bytes(9)? != b"TEXI0001\0" {
            return Err(corrupt("bad magic"));
        }
        let format_id = r.u32()?;
        let flags = TexFlags(r.u32()?);
        let texture_size = (r.u32()?, r.u32()?);
        let image_size = (r.u32()?, r.u32()?);
        let _unknown = r.u32()?;
        check_dims("texture size", texture_size.0, texture_size.1)?;
        check_dims("image size", image_size.0, image_size.1)?;
        let container = match r.bytes(9)? {
            b"TEXB0001\0" => 1,
            b"TEXB0002\0" => 2,
            b"TEXB0003\0" => 3,
            b"TEXB0004\0" => 4,
            other => {
                return Err(corrupt(format!(
                    "unknown container {:?}",
                    String::from_utf8_lossy(other)
                )));
            }
        };
        let image_count = r.u32()?;
        if image_count == 0 {
            return Err(corrupt("no images"));
        }
        let encoded_format = if container >= 3 { r.i32()? } else { -1 };
        let mp4 = if container >= 4 { r.u32()? } else { 0 };
        let payload = if mp4 != 0 || flags.is_video() {
            TexPayload::Video
        } else if encoded_format >= 0 {
            TexPayload::EncodedImage
        } else {
            TexPayload::Raw
        };
        let format = match TexFormat::from_u32(format_id) {
            Some(f) => f,
            // Encoded images and videos carry their own format.
            None if payload != TexPayload::Raw => TexFormat::Rgba8888,
            None => return Err(corrupt(format!("unsupported pixel format {format_id}"))),
        };

        let mut mipmaps = Vec::new();
        let mut total = 0usize;
        for image in 0..image_count {
            let mip_count = r.u32()?;
            if mip_count > MAX_MIPS {
                return Err(corrupt(format!("{mip_count} mipmaps")));
            }
            for _ in 0..mip_count {
                if container == 4 && encoded_format == 35 {
                    r.bytes(8)?;
                    r.skip_cstring()?;
                    r.bytes(4)?;
                }
                let (w, h) = (r.u32()?, r.u32()?);
                let (lz4, unpacked) = if container >= 2 {
                    (r.u32()?, r.i32()?)
                } else {
                    (0, 0)
                };
                let stored = nonneg(r.i32()?, "mipmap size")?;
                let raw = r.bytes(stored)?;
                if image != 0 {
                    continue;
                }
                if payload == TexPayload::Raw {
                    check_dims("mipmap", w, h)?;
                }
                let data = match lz4 {
                    0 => raw.to_vec(),
                    1 => {
                        let size = nonneg(unpacked, "unpacked size")?;
                        // LZ4 expands at most 255 times, so a claim beyond that is false
                        // and must not cause an allocation the file cannot fill.
                        if size > raw.len().saturating_mul(255).saturating_add(16) {
                            return Err(corrupt(format!(
                                "{} packed bytes cannot unpack to {size}",
                                raw.len()
                            )));
                        }
                        if size > MAX_UNPACKED || total + size > MAX_TOTAL {
                            return Err(corrupt(format!("unpacked size {size} is over the limit")));
                        }
                        if payload == TexPayload::Raw && size != format.data_size(w, h) {
                            return Err(corrupt(format!(
                                "unpacked size {size} does not match a {w}x{h} {format:?} mipmap"
                            )));
                        }
                        lz4_flex::block::decompress(raw, size)
                            .map_err(|e| corrupt(format!("LZ4: {e}")))?
                    }
                    other => return Err(corrupt(format!("unknown compression {other}"))),
                };
                if payload == TexPayload::Raw && data.len() < format.data_size(w, h) {
                    return Err(corrupt(format!(
                        "{w}x{h} {format:?} mipmap has only {} bytes",
                        data.len()
                    )));
                }
                total += data.len();
                if total > MAX_TOTAL {
                    return Err(corrupt("mipmaps are over the size limit"));
                }
                mipmaps.push(TexMipmap {
                    width: w,
                    height: h,
                    data,
                });
            }
        }
        if mipmaps.is_empty() {
            return Err(corrupt("image 0 has no mipmaps"));
        }

        let mut frames = Vec::new();
        if flags.is_sprite_sheet() && r.remaining() >= 9 {
            let version = match r.bytes(9)? {
                b"TEXS0001\0" => 1,
                b"TEXS0002\0" => 2,
                b"TEXS0003\0" => 3,
                _ => 0,
            };
            if version > 0 {
                let count = r.u32()?;
                if count > MAX_FRAMES {
                    return Err(corrupt(format!("{count} sprite frames")));
                }
                // Frame positions and sizes are in pixels of the image, as
                // anima reads them; version 3 also stores the frame size.
                let (fw, fh) = image_size;
                if version >= 3 {
                    let (gw, gh) = (r.u32()?, r.u32()?);
                    check_dims("sprite sheet", gw, gh)?;
                }
                for _ in 0..count {
                    let _image = r.u32()?;
                    let duration = r.f32()?;
                    let mut v = [0f32; 6];
                    for x in &mut v {
                        *x = if version == 1 {
                            r.i32()? as f32
                        } else {
                            r.f32()?
                        };
                    }
                    let [x, y, xa_x, xa_y, ya_x, ya_y] = v;
                    frames.push(SpriteFrame {
                        x: x / fw as f32,
                        y: y / fh as f32,
                        width: xa_x.hypot(xa_y) / fw as f32,
                        height: ya_x.hypot(ya_y) / fh as f32,
                        duration,
                    });
                }
            }
        }

        Ok(TexFile {
            format,
            flags,
            texture_size,
            image_size,
            payload,
            mipmaps,
            frames,
        })
    }

    /// Image size over texture size: the part of the texture's UV range
    /// the picture covers.
    pub fn uv_scale(&self) -> (f32, f32) {
        (
            self.image_size.0 as f32 / self.texture_size.0 as f32,
            self.image_size.1 as f32 / self.texture_size.1 as f32,
        )
    }

    /// Decodes a mipmap to 8-bit RGBA on the CPU. RG88 becomes
    /// (r, r, r, g) and R8 becomes (v, v, v, v), as anima does.
    pub fn rgba8(&self, mip: usize) -> Result<RgbaImage, FormatError> {
        let m = self
            .mipmaps
            .get(mip)
            .ok_or_else(|| corrupt(format!("no mipmap {mip}")))?;
        match self.payload {
            TexPayload::Video => Err(corrupt("video textures have no still image")),
            TexPayload::EncodedImage => {
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(MAX_DIM);
                limits.max_image_height = Some(MAX_DIM);
                limits.max_alloc = Some(MAX_UNPACKED as u64);
                let open = || {
                    image::ImageReader::new(std::io::Cursor::new(&m.data))
                        .with_guessed_format()
                        .map_err(|e| corrupt(format!("embedded image: {e}")))
                };
                // The RGBA result, not just the decoder's own buffer, must fit.
                let (w, h) = open()?
                    .into_dimensions()
                    .map_err(|e| corrupt(format!("embedded image: {e}")))?;
                if w as usize * h as usize * 4 > MAX_UNPACKED {
                    return Err(corrupt(format!(
                        "embedded {w}x{h} image is too large to decode"
                    )));
                }
                let mut reader = open()?;
                reader.limits(limits);
                reader
                    .decode()
                    .map(|i| i.to_rgba8())
                    .map_err(|e| corrupt(format!("embedded image: {e}")))
            }
            TexPayload::Raw => {
                let (w, h) = (m.width, m.height);
                let px = w as usize * h as usize;
                if px * 4 > MAX_UNPACKED {
                    return Err(corrupt(format!(
                        "{w}x{h} is too large to decode on the CPU"
                    )));
                }
                let out = match self.format {
                    TexFormat::Rgba8888 => m.data[..px * 4].to_vec(),
                    TexFormat::Rg88 => m.data[..px * 2]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .flat_map(|c| [c[0], c[0], c[0], c[1]])
                        .collect(),
                    TexFormat::R8 => m.data[..px].iter().flat_map(|&v| [v; 4]).collect(),
                    dxt => {
                        let mut buf = vec![0u32; px];
                        let res = match dxt {
                            TexFormat::Dxt1 => texture2ddecoder::decode_bc1a(
                                &m.data, w as usize, h as usize, &mut buf,
                            ),
                            TexFormat::Dxt3 => texture2ddecoder::decode_bc2(
                                &m.data, w as usize, h as usize, &mut buf,
                            ),
                            _ => texture2ddecoder::decode_bc3(
                                &m.data, w as usize, h as usize, &mut buf,
                            ),
                        };
                        res.map_err(|e| corrupt(format!("{dxt:?}: {e}")))?;
                        // The decoder packs pixels as little-endian BGRA.
                        buf.iter()
                            .flat_map(|p| {
                                let [b, g, r, a] = p.to_le_bytes();
                                [r, g, b, a]
                            })
                            .collect()
                    }
                };
                RgbaImage::from_raw(w, h, out).ok_or_else(|| corrupt("pixel buffer size"))
            }
        }
    }
}
