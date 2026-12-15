// Ported from anima src/render/we_effect.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Offscreen render targets.

use glow::HasContext;

/// A texture with a framebuffer drawing into it.
#[derive(Debug)]
pub struct Canvas {
    pub tex: glow::Texture,
    pub fbo: glow::Framebuffer,
    pub w: u32,
    pub h: u32,
    /// The texture is RGBA16F (else RGBA8).
    pub hdr: bool,
}

impl Canvas {
    /// Makes a `w` by `h` target (at least 1x1), cleared to transparent.
    /// An HDR target uses RGBA16F and falls back to RGBA8 when the driver
    /// cannot render to it.
    pub fn new(gl: &glow::Context, w: u32, h: u32, hdr: bool) -> anyhow::Result<Canvas> {
        let (w, h) = (w.max(1), h.max(1));
        if hdr {
            match alloc(gl, w, h, glow::RGBA16F, glow::HALF_FLOAT) {
                Ok((tex, fbo)) => {
                    return Ok(Canvas {
                        tex,
                        fbo,
                        w,
                        h,
                        hdr: true,
                    });
                }
                Err(e) => tracing::debug!("RGBA16F target unavailable ({e}), using RGBA8"),
            }
        }
        let (tex, fbo) = alloc(gl, w, h, glow::RGBA8, glow::UNSIGNED_BYTE)?;
        Ok(Canvas {
            tex,
            fbo,
            w,
            h,
            hdr: false,
        })
    }

    /// Binds the framebuffer and sets the viewport to cover it.
    pub fn bind(&self, gl: &glow::Context) {
        // SAFETY: a context is current and the framebuffer is alive.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
            gl.viewport(0, 0, self.w as i32, self.h as i32);
        }
    }

    /// Clears to the given color.
    pub fn clear(&self, gl: &glow::Context, rgba: [f32; 4]) {
        self.bind(gl);
        // SAFETY: a context is current and this canvas is bound.
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.clear_color(rgba[0], rgba[1], rgba[2], rgba[3]);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
    }

    /// Frees the GPU objects. Needs a current context, so it is not `Drop`.
    pub fn destroy(self, gl: &glow::Context) {
        // SAFETY: a context is current; the objects are not used afterwards.
        unsafe {
            gl.delete_framebuffer(self.fbo);
            gl.delete_texture(self.tex);
        }
    }
}

fn alloc(
    gl: &glow::Context,
    w: u32,
    h: u32,
    internal: u32,
    ty: u32,
) -> anyhow::Result<(glow::Texture, glow::Framebuffer)> {
    // SAFETY: a context is current; objects are deleted when incomplete.
    unsafe {
        let tex = gl.create_texture().map_err(anyhow::Error::msg)?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            internal as i32,
            w as i32,
            h as i32,
            0,
            glow::RGBA,
            ty,
            glow::PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_S,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_T,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        let fbo = gl.create_framebuffer().map_err(anyhow::Error::msg)?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(tex),
            0,
        );
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        if status == glow::FRAMEBUFFER_COMPLETE {
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        if status != glow::FRAMEBUFFER_COMPLETE {
            gl.delete_framebuffer(fbo);
            gl.delete_texture(tex);
            anyhow::bail!("framebuffer incomplete: {status:#x}");
        }
        Ok((tex, fbo))
    }
}

/// Reuses canvases of the same size and kind between frames and layers.
#[derive(Debug, Default)]
pub struct CanvasPool {
    free: Vec<Canvas>,
}

impl CanvasPool {
    /// A free canvas of this size and kind, or a new one.
    pub fn take(
        &mut self,
        gl: &glow::Context,
        w: u32,
        h: u32,
        hdr: bool,
    ) -> anyhow::Result<Canvas> {
        let (w, h) = (w.max(1), h.max(1));
        if let Some(i) = self
            .free
            .iter()
            .position(|c| c.w == w && c.h == h && c.hdr == hdr)
        {
            return Ok(self.free.swap_remove(i));
        }
        Canvas::new(gl, w, h, hdr)
    }

    /// Returns a canvas for reuse.
    pub fn give(&mut self, canvas: Canvas) {
        self.free.push(canvas);
    }

    /// Lends two canvases of one size to `f` and takes both back, whether
    /// `f` succeeds or not.
    pub fn with_pair<T>(
        &mut self,
        gl: &glow::Context,
        w: u32,
        h: u32,
        f: impl FnOnce(&mut Canvas, &mut Canvas) -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        let mut a = self.take(gl, w, h, false)?;
        let mut b = match self.take(gl, w, h, false) {
            Ok(b) => b,
            Err(e) => {
                self.give(a);
                return Err(e);
            }
        };
        let result = f(&mut a, &mut b);
        self.give(a);
        self.give(b);
        result
    }

    /// Canvases waiting for reuse.
    pub fn free_count(&self) -> usize {
        self.free.len()
    }

    /// Frees every pooled canvas.
    pub fn destroy(self, gl: &glow::Context) {
        for c in self.free {
            c.destroy(gl);
        }
    }
}
