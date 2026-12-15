// Ported from anima src/render/scene.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Drawing packed particle instances with anima's particle shader.

use glam::Mat4;
use glow::HasContext;

use super::ParticleSystem;
use crate::gl::Program;
use crate::material::Blend;

/// Floats per instance: center (2), axes (4), color (4), uv rect (4).
pub const INSTANCE_FLOATS: usize = 14;

const PARTICLE_VS: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec2 a_quad;
layout(location = 1) in vec2 a_center;  // scene x, y
layout(location = 2) in vec4 a_axes;    // right.x, right.y, up.x, up.y
layout(location = 3) in vec4 a_color;
layout(location = 4) in vec4 a_uv_rect; // u0, v0, u_size, v_size
uniform mat4 u_view_proj;
out vec2 v_uv;
out vec2 v_local_uv;
out vec4 v_color;
out vec2 v_screen_uv;
out vec2 v_tangent_right;
out vec2 v_tangent_up;
void main() {
    vec2 world = a_center + a_quad.x * a_axes.xy + a_quad.y * a_axes.zw;
    gl_Position = u_view_proj * vec4(world, 0.0, 1.0);
    vec2 ndc = gl_Position.xy / gl_Position.w;
    vec2 quad_uv = vec2(a_quad.x * 0.5 + 0.5, 0.5 - a_quad.y * 0.5);
    v_local_uv = quad_uv;
    v_uv = a_uv_rect.xy + quad_uv * a_uv_rect.zw;
    v_color = a_color;
    v_screen_uv = ndc * 0.5 + 0.5;
    float lx = max(length(a_axes.xy), 1e-4);
    float ly = max(length(a_axes.zw), 1e-4);
    v_tangent_right = a_axes.xy / lx;
    v_tangent_up = a_axes.zw / ly;
}
"#;

const PARTICLE_FS: &str = r#"#version 300 es
precision highp float;
in vec2 v_uv;
in vec2 v_local_uv;
in vec4 v_color;
in vec2 v_screen_uv;
in vec2 v_tangent_right;
in vec2 v_tangent_up;
uniform int u_shape;
uniform int u_has_tex;
uniform int u_is_r8;
uniform int u_refract;
uniform int u_has_normal;
uniform float u_refract_amount;
uniform float u_overbright;
uniform int u_premul;
uniform sampler2D u_tex;
uniform sampler2D u_scene;
uniform sampler2D u_normal;
out vec4 fragColor;
void main() {
    if (u_has_tex == 1) {
        vec4 color = texture(u_tex, v_uv);
        if (u_is_r8 == 1) {
            color = vec4(1.0, 1.0, 1.0, color.r);
        }
        color *= v_color;
        if (u_refract == 1) {
            vec2 off = vec2(0.0);
            if (u_has_normal == 1) {
                vec4 n = texture(u_normal, v_uv);
                n.xw = n.wx;
                n.xy = n.xy * 2.0 - 1.0;
                vec2 disp = v_tangent_right * n.x + v_tangent_up * n.y;
                off = vec2(disp.x, -disp.y) * u_refract_amount * n.a * v_color.a;
            }
            vec2 ruv = clamp(v_screen_uv + off, vec2(0.001), vec2(0.999));
            color.rgb *= texture(u_scene, ruv).rgb;
        }
        color.rgb *= u_overbright;
        if (u_premul == 1) {
            color.rgb *= color.a;
        }
        fragColor = color;
        return;
    }
    vec2 p = v_local_uv * 2.0 - 1.0;
    float alpha = 1.0;
    if (u_shape == 1) {
        float d = abs(p.x) * 3.5 + abs(p.y);
        alpha = smoothstep(1.0, 0.1, d);
    } else if (u_shape == 2) {
        float r = length(p);
        float rays = max(0.0, 1.0 - abs(p.x * p.y * 6.0));
        alpha = smoothstep(1.0, 0.0, r) * 0.7 + rays * smoothstep(1.0, 0.0, r) * 0.5;
    } else {
        float r = length(p);
        alpha = smoothstep(1.0, 0.05, r);
    }
    vec4 out_c = vec4(v_color.rgb * u_overbright, v_color.a * alpha);
    if (u_premul == 1) {
        out_c.rgb *= out_c.a;
    }
    fragColor = out_c;
}
"#;

/// The shared program and buffers every particle system draws with.
pub struct ParticleDraw {
    program: Program,
    vao: glow::VertexArray,
    quad_vbo: glow::Buffer,
    inst_vbo: glow::Buffer,
}

impl ParticleDraw {
    pub fn new(gl: &glow::Context) -> anyhow::Result<ParticleDraw> {
        let program = Program::new(gl, PARTICLE_VS, PARTICLE_FS).map_err(anyhow::Error::msg)?;
        const QUAD: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
        // SAFETY: a context is current; the buffers outlive the VAO setup.
        unsafe {
            let vao = gl.create_vertex_array().map_err(anyhow::Error::msg)?;
            let quad_vbo = gl.create_buffer().map_err(anyhow::Error::msg)?;
            let inst_vbo = gl.create_buffer().map_err(anyhow::Error::msg)?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(quad_vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&QUAD),
                glow::STATIC_DRAW,
            );
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(inst_vbo));
            let stride = (INSTANCE_FLOATS * 4) as i32;
            for (loc, size, offset) in [(1u32, 2, 0), (2, 4, 8), (3, 4, 24), (4, 4, 40)] {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, size, glow::FLOAT, false, stride, offset);
                gl.vertex_attrib_divisor(loc, 1);
            }
            gl.bind_vertex_array(None);
            Ok(ParticleDraw {
                program,
                vao,
                quad_vbo,
                inst_vbo,
            })
        }
    }

    /// Draws a system's packed instances into the bound framebuffer.
    /// `scene_copy` is the scene so far, for refracting systems.
    pub fn draw(
        &mut self,
        gl: &glow::Context,
        sys: &ParticleSystem,
        view_proj: &Mat4,
        scene_copy: Option<glow::Texture>,
    ) {
        if sys.scratch.is_empty() {
            return;
        }
        let e = &sys.emitter;
        e.blend.apply(gl);
        let p = &mut self.program;
        p.bind(gl);
        p.set_mat4(gl, "u_view_proj", &view_proj.to_cols_array());
        p.set_i32(gl, "u_shape", e.kind.shape_id());
        p.set_i32(gl, "u_is_r8", i32::from(e.tex_is_r8));
        p.set_i32(
            gl,
            "u_premul",
            i32::from(matches!(e.blend, Blend::Screen | Blend::Multiply)),
        );
        p.set_f32(gl, "u_refract_amount", e.refract_amount);
        p.set_f32(gl, "u_overbright", e.overbright);
        // SAFETY: a context is current; textures and buffers are alive.
        unsafe {
            if let Some(tex) = e.texture {
                p.set_i32(gl, "u_has_tex", 1);
                p.set_i32(gl, "u_tex", 0);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            } else {
                p.set_i32(gl, "u_has_tex", 0);
            }
            match scene_copy {
                Some(sc) if e.refract => {
                    p.set_i32(gl, "u_refract", 1);
                    p.set_i32(gl, "u_scene", 1);
                    gl.active_texture(glow::TEXTURE1);
                    gl.bind_texture(glow::TEXTURE_2D, Some(sc));
                    if let Some(n) = e.normal_tex {
                        p.set_i32(gl, "u_has_normal", 1);
                        p.set_i32(gl, "u_normal", 2);
                        gl.active_texture(glow::TEXTURE2);
                        gl.bind_texture(glow::TEXTURE_2D, Some(n));
                    } else {
                        p.set_i32(gl, "u_has_normal", 0);
                    }
                    gl.active_texture(glow::TEXTURE0);
                }
                _ => {
                    p.set_i32(gl, "u_refract", 0);
                    p.set_i32(gl, "u_has_normal", 0);
                }
            }
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.inst_vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&sys.scratch),
                glow::STREAM_DRAW,
            );
            gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, sys.instances() as i32);
            gl.bind_vertex_array(None);
        }
    }

    pub fn destroy(self, gl: &glow::Context) {
        self.program.destroy(gl);
        // SAFETY: a context is current; the objects are not used afterwards.
        unsafe {
            gl.delete_vertex_array(self.vao);
            gl.delete_buffer(self.quad_vbo);
            gl.delete_buffer(self.inst_vbo);
        }
    }
}
