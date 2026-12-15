//! OpenGL ES helpers: programs, textures, render targets and the quad.

mod canvas;
pub mod program;
mod quad;
mod texture;

pub use canvas::{Canvas, CanvasPool};
pub use program::Program;
pub use quad::Quad;
pub use texture::GpuTexture;

use glow::HasContext;

/// What the driver supports beyond core GLES 3.0.
#[derive(Debug, Clone, Copy, Default)]
pub struct GlCaps {
    /// DXT1, DXT3 and DXT5 textures can be uploaded compressed.
    pub s3tc: bool,
    /// Half float render targets work.
    pub float_targets: bool,
}

impl GlCaps {
    pub fn query(gl: &glow::Context) -> GlCaps {
        let ext = gl.supported_extensions();
        GlCaps {
            s3tc: ext.contains("GL_EXT_texture_compression_s3tc"),
            float_targets: ext.contains("GL_EXT_color_buffer_half_float")
                || ext.contains("GL_EXT_color_buffer_float"),
        }
    }
}

/// Returns and clears every pending GL error.
pub fn take_errors(gl: &glow::Context) -> Vec<u32> {
    let mut out = Vec::new();
    // SAFETY: a context is current; glGetError has no other preconditions.
    unsafe {
        loop {
            let e = gl.get_error();
            if e == glow::NO_ERROR || out.len() > 16 {
                break;
            }
            out.push(e);
        }
    }
    out
}
