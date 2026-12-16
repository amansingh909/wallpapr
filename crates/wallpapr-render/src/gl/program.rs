// Ported from anima src/render/gl.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! A linked GL program with cached uniform locations.

use std::collections::HashMap;

use glow::HasContext;

/// Attribute location every program gets for the vertex position.
pub const ATTR_POSITION: u32 = 0;
/// Attribute location every program gets for the texture coordinate.
pub const ATTR_TEXCOORD: u32 = 1;
/// Attribute location of `a_Color`.
pub const ATTR_COLOR: u32 = 2;
/// Attribute location of `a_TexCoordVec4C1`.
pub const ATTR_TEXCOORD_C1: u32 = 3;
/// Attribute location of `a_TexCoordC2`.
pub const ATTR_TEXCOORD_C2: u32 = 4;

pub struct Program {
    pub id: glow::Program,
    uniforms: HashMap<String, Option<glow::UniformLocation>>,
}

fn compile(gl: &glow::Context, kind: u32, source: &str) -> Result<glow::Shader, String> {
    // SAFETY: a context is current; the shader is deleted on failure.
    unsafe {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, source);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            let which = if kind == glow::VERTEX_SHADER {
                "vertex"
            } else {
                "fragment"
            };
            return Err(format!("{which} shader compile failed: {log}"));
        }
        Ok(shader)
    }
}

impl Program {
    /// Compiles and links. Position and texture coordinate attributes are
    /// bound to fixed locations so one quad works with every program.
    /// On failure the error is the driver's info log.
    pub fn new(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<Program, String> {
        // SAFETY: a context is current; every object made here is deleted on
        // the failure paths.
        unsafe {
            let vs = compile(gl, glow::VERTEX_SHADER, vertex)?;
            let fs = match compile(gl, glow::FRAGMENT_SHADER, fragment) {
                Ok(f) => f,
                Err(e) => {
                    gl.delete_shader(vs);
                    return Err(e);
                }
            };
            let program = gl.create_program()?;
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.bind_attrib_location(program, ATTR_POSITION, "a_Position");
            gl.bind_attrib_location(program, ATTR_TEXCOORD, "a_TexCoord");
            // genericparticle's inputs; a shader uses a_TexCoord or
            // a_TexCoordVec4, never both.
            gl.bind_attrib_location(program, ATTR_TEXCOORD, "a_TexCoordVec4");
            gl.bind_attrib_location(program, ATTR_COLOR, "a_Color");
            gl.bind_attrib_location(program, ATTR_TEXCOORD_C1, "a_TexCoordVec4C1");
            gl.bind_attrib_location(program, ATTR_TEXCOORD_C2, "a_TexCoordC2");
            gl.link_program(program);
            let linked = gl.get_program_link_status(program);
            let log = gl.get_program_info_log(program);
            gl.detach_shader(program, vs);
            gl.detach_shader(program, fs);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            if !linked {
                gl.delete_program(program);
                return Err(format!("shader link failed: {log}"));
            }
            Ok(Program {
                id: program,
                uniforms: HashMap::new(),
            })
        }
    }

    pub fn bind(&self, gl: &glow::Context) {
        // SAFETY: a context is current and the program is alive.
        unsafe { gl.use_program(Some(self.id)) };
    }

    /// The uniform's location, looked up once.
    pub fn uniform(&mut self, gl: &glow::Context, name: &str) -> Option<glow::UniformLocation> {
        if let Some(loc) = self.uniforms.get(name) {
            return *loc;
        }
        // SAFETY: a context is current and the program is alive.
        let loc = unsafe { gl.get_uniform_location(self.id, name) };
        self.uniforms.insert(name.to_string(), loc);
        loc
    }

    pub fn has_uniform(&mut self, gl: &glow::Context, name: &str) -> bool {
        self.uniform(gl, name).is_some()
    }

    pub fn set_f32(&mut self, gl: &glow::Context, name: &str, v: f32) {
        if let Some(loc) = self.uniform(gl, name) {
            // SAFETY: the program is bound by the caller.
            unsafe { gl.uniform_1_f32(Some(&loc), v) };
        }
    }

    pub fn set_i32(&mut self, gl: &glow::Context, name: &str, v: i32) {
        if let Some(loc) = self.uniform(gl, name) {
            // SAFETY: the program is bound by the caller.
            unsafe { gl.uniform_1_i32(Some(&loc), v) };
        }
    }

    pub fn set_vec2(&mut self, gl: &glow::Context, name: &str, v: [f32; 2]) {
        if let Some(loc) = self.uniform(gl, name) {
            // SAFETY: the program is bound by the caller.
            unsafe { gl.uniform_2_f32(Some(&loc), v[0], v[1]) };
        }
    }

    pub fn set_vec3(&mut self, gl: &glow::Context, name: &str, v: [f32; 3]) {
        if let Some(loc) = self.uniform(gl, name) {
            // SAFETY: the program is bound by the caller.
            unsafe { gl.uniform_3_f32(Some(&loc), v[0], v[1], v[2]) };
        }
    }

    pub fn set_vec4(&mut self, gl: &glow::Context, name: &str, v: [f32; 4]) {
        if let Some(loc) = self.uniform(gl, name) {
            // SAFETY: the program is bound by the caller.
            unsafe { gl.uniform_4_f32(Some(&loc), v[0], v[1], v[2], v[3]) };
        }
    }

    pub fn set_f32_array(&mut self, gl: &glow::Context, name: &str, v: &[f32]) {
        if let Some(loc) = self.uniform(gl, name) {
            // SAFETY: the program is bound by the caller.
            unsafe { gl.uniform_1_f32_slice(Some(&loc), v) };
        }
    }

    /// Sets a column-major 4x4 matrix.
    pub fn set_mat4(&mut self, gl: &glow::Context, name: &str, m: &[f32; 16]) {
        if let Some(loc) = self.uniform(gl, name) {
            // SAFETY: the program is bound by the caller.
            unsafe { gl.uniform_matrix_4_f32_slice(Some(&loc), false, m) };
        }
    }

    pub fn set_mat3(&mut self, gl: &glow::Context, name: &str, m: &[f32; 9]) {
        if let Some(loc) = self.uniform(gl, name) {
            // SAFETY: the program is bound by the caller.
            unsafe { gl.uniform_matrix_3_f32_slice(Some(&loc), false, m) };
        }
    }

    /// Deletes the program. Needs a current context, so it is not `Drop`.
    pub fn destroy(self, gl: &glow::Context) {
        // SAFETY: a context is current; the program is not used afterwards.
        unsafe { gl.delete_program(self.id) };
    }
}
