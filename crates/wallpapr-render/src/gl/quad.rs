// Ported from anima src/render/we_effect.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! A unit quad with position and texture coordinate attributes.

use glow::HasContext;

use super::program::{ATTR_POSITION, ATTR_TEXCOORD};

/// Two triangles covering clip space. Wallpapr keeps the top of the
/// picture in framebuffer row 0, and Wallpaper Engine shaders treat
/// `v = 0` as the top, so NDC `y = -1` (row 0) samples `v = 0`.
pub struct Quad {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
}

#[rustfmt::skip]
const VERTS: [f32; 20] = [
    -1.0, -1.0, 0.0, 0.0, 0.0,
     1.0, -1.0, 0.0, 1.0, 0.0,
    -1.0,  1.0, 0.0, 0.0, 1.0,
     1.0,  1.0, 0.0, 1.0, 1.0,
];

/// The same quad with `v = 0` at local `y = +1`: for layers placed in the
/// scene's y-up space, whose picture top is at the quad's top.
#[rustfmt::skip]
const LAYER_VERTS: [f32; 20] = [
    -1.0, -1.0, 0.0, 0.0, 1.0,
     1.0, -1.0, 0.0, 1.0, 1.0,
    -1.0,  1.0, 0.0, 0.0, 0.0,
     1.0,  1.0, 0.0, 1.0, 0.0,
];

impl Quad {
    /// The fullscreen quad for passes and copies.
    pub fn new(gl: &glow::Context) -> anyhow::Result<Quad> {
        Self::with_verts(gl, &VERTS)
    }

    /// The quad for drawing a layer into the scene.
    pub fn layer(gl: &glow::Context) -> anyhow::Result<Quad> {
        Self::with_verts(gl, &LAYER_VERTS)
    }

    fn with_verts(gl: &glow::Context, verts: &[f32; 20]) -> anyhow::Result<Quad> {
        // SAFETY: a context is current; the buffer outlives the VAO setup.
        unsafe {
            let vao = gl.create_vertex_array().map_err(anyhow::Error::msg)?;
            let vbo = gl.create_buffer().map_err(anyhow::Error::msg)?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(verts),
                glow::STATIC_DRAW,
            );
            gl.enable_vertex_attrib_array(ATTR_POSITION);
            gl.vertex_attrib_pointer_f32(ATTR_POSITION, 3, glow::FLOAT, false, 20, 0);
            gl.enable_vertex_attrib_array(ATTR_TEXCOORD);
            gl.vertex_attrib_pointer_f32(ATTR_TEXCOORD, 2, glow::FLOAT, false, 20, 12);
            gl.bind_vertex_array(None);
            Ok(Quad { vao, vbo })
        }
    }

    pub fn draw(&self, gl: &glow::Context) {
        // SAFETY: a context is current and the VAO is alive.
        unsafe {
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_vertex_array(None);
        }
    }

    pub fn destroy(self, gl: &glow::Context) {
        // SAFETY: a context is current; the objects are not used afterwards.
        unsafe {
            gl.delete_vertex_array(self.vao);
            gl.delete_buffer(self.vbo);
        }
    }
}
