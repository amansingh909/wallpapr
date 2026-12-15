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

impl Quad {
    pub fn new(gl: &glow::Context) -> anyhow::Result<Quad> {
        // SAFETY: a context is current; the buffer outlives the VAO setup.
        unsafe {
            let vao = gl.create_vertex_array().map_err(anyhow::Error::msg)?;
            let vbo = gl.create_buffer().map_err(anyhow::Error::msg)?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&VERTS),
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
