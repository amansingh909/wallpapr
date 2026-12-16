//! Putting a drawn frame on a screen of any size.

use glow::HasContext;

use crate::Drawn;
use crate::gl::{Program, Quad};

const VS: &str = "#version 300 es
uniform vec4 u_uv_rect;
uniform float u_flip;
in vec3 a_Position;
in vec2 a_TexCoord;
out vec2 v_uv;
void main() {
    vec2 uv = vec2(a_TexCoord.x, mix(a_TexCoord.y, 1.0 - a_TexCoord.y, u_flip));
    v_uv = u_uv_rect.xy + uv * u_uv_rect.zw;
    gl_Position = vec4(a_Position, 1.0);
}
";
const FS: &str = "#version 300 es
precision highp float;
uniform sampler2D u_tex;
in vec2 v_uv;
out vec4 o_color;
void main() { o_color = vec4(texture(u_tex, v_uv).rgb, 1.0); }
";

/// The part of the source to show, as `(u0, v0, du, dv)`: all of it when
/// the shapes match within 1%, else the centered part with the target's
/// shape (cover, never stretched).
pub fn cover_uv(src: (u32, u32), dst: (u32, u32)) -> [f32; 4] {
    let sa = src.0.max(1) as f32 / src.1.max(1) as f32;
    let da = dst.0.max(1) as f32 / dst.1.max(1) as f32;
    if (sa / da - 1.0).abs() <= 0.01 {
        [0.0, 0.0, 1.0, 1.0]
    } else if sa > da {
        let f = da / sa;
        [0.5 - f / 2.0, 0.0, f, 1.0]
    } else {
        let f = sa / da;
        [0.0, 0.5 - f / 2.0, 1.0, f]
    }
}

/// Draws a [`Drawn`] frame onto a target, scaled to fill it.
pub struct Presenter {
    program: Program,
    quad: Quad,
}

impl Presenter {
    pub fn new(gl: &glow::Context) -> anyhow::Result<Presenter> {
        let program =
            Program::new(gl, VS, FS).map_err(|e| anyhow::anyhow!("present shader: {e}"))?;
        let quad = Quad::new(gl)?;
        Ok(Presenter { program, quad })
    }

    /// Fills `target` (`None` is the default framebuffer), `size` pixels,
    /// with `src`, fully opaque. `flip_y` is for window surfaces, whose row 0 is the
    /// bottom of the screen.
    pub fn draw(
        &self,
        gl: &glow::Context,
        src: &Drawn,
        target: Option<glow::Framebuffer>,
        size: (u32, u32),
        flip_y: bool,
    ) {
        let rect = cover_uv((src.width, src.height), size);
        // SAFETY: a context is current; the target is `size` pixels and
        // the source texture is alive.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
            gl.viewport(0, 0, size.0.max(1) as i32, size.1.max(1) as i32);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(src.tex));
            self.program.bind(gl);
            let id = self.program.id;
            let loc = |n: &str| gl.get_uniform_location(id, n);
            gl.uniform_1_i32(loc("u_tex").as_ref(), 0);
            gl.uniform_1_f32(loc("u_flip").as_ref(), if flip_y { 1.0 } else { 0.0 });
            gl.uniform_4_f32(
                loc("u_uv_rect").as_ref(),
                rect[0],
                rect[1],
                rect[2],
                rect[3],
            );
        }
        self.quad.draw(gl);
    }

    pub fn destroy(self, gl: &glow::Context) {
        self.program.destroy(gl);
        self.quad.destroy(gl);
    }
}

#[cfg(test)]
mod tests {
    use super::cover_uv;

    #[test]
    fn cover_uv_cases() {
        assert_eq!(cover_uv((2560, 1440), (1920, 1080)), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(cover_uv((400, 100), (200, 100)), [0.25, 0.0, 0.5, 1.0]);
        assert_eq!(cover_uv((100, 400), (100, 200)), [0.0, 0.25, 1.0, 0.5]);
    }
}
