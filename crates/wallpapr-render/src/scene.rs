//! The scene renderer.

use glam::{Mat4, Vec2};
use glow::HasContext;
use wallpapr_formats::scene::{ObjectKind, Scene, SceneObject};
use wallpapr_formats::{Project, UserProperties, Vfs, WallpaperKind};

use crate::camera::{Rect, cover_rect, pointer_uv, projection, zoomed};
use crate::effect::{EffectInputs, LayerCanvases};
use crate::gl::{Canvas, CanvasPool, GlCaps, Program, Quad};
use crate::layer::ImageLayer;
use crate::material::{Blend, CompiledPass, DrawUniforms, LoadCtx, TextureSource};
use crate::textures::TextureCache;
use crate::transform::{layer_matrix, world_matrices};
use crate::{Diagnostics, Frame, LoadOptions, Skipped};

const COPY_VS: &str = "#version 300 es
in vec3 a_Position;
in vec2 a_TexCoord;
out vec2 v_uv;
void main() { v_uv = a_TexCoord; gl_Position = vec4(a_Position, 1.0); }
";
const COMPOSITE_VS: &str = "#version 300 es
uniform mat4 u_mvp;
in vec3 a_Position;
in vec2 a_TexCoord;
out vec2 v_uv;
void main() { v_uv = a_TexCoord; gl_Position = u_mvp * vec4(a_Position, 1.0); }
";
const COPY_FS: &str = "#version 300 es
precision highp float;
uniform sampler2D u_tex;
in vec2 v_uv;
out vec4 o_color;
void main() { o_color = texture(u_tex, v_uv); }
";

/// A loaded scene that draws frames into any framebuffer.
pub struct SceneRenderer {
    caps: GlCaps,
    cache: TextureCache,
    pool: CanvasPool,
    quad: Quad,
    layer_quad: Quad,
    copy: Program,
    composite: Program,
    objects: Vec<SceneObject>,
    props: UserProperties,
    ortho: Vec2,
    zoom: f32,
    clear: [f32; 4],
    layers: Vec<ImageLayer>,
    diagnostics: Diagnostics,
    scene_canvas: Option<Canvas>,
    frame_copy: Option<Canvas>,
}

fn skip(diag: &mut Diagnostics, what: impl Into<String>, reason: impl Into<String>) {
    diag.skipped.push(Skipped {
        what: what.into(),
        reason: reason.into(),
    });
}

fn one_line(e: &anyhow::Error) -> String {
    format!("{e:#}").replace('\n', " ")
}

fn now_daytime() -> f32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (secs % 86_400) as f32 / 86_400.0
}

impl SceneRenderer {
    /// Loads a scene wallpaper. Pieces that cannot be drawn are skipped and
    /// listed in [`SceneRenderer::diagnostics`]; loading fails only when
    /// the scene file cannot be read or nothing in it can be drawn, and
    /// then the first error (often a missing file) is returned.
    pub fn load(
        gl: &glow::Context,
        project: &Project,
        vfs: &Vfs,
        opts: &LoadOptions,
    ) -> anyhow::Result<SceneRenderer> {
        if project.kind != WallpaperKind::Scene {
            anyhow::bail!(
                "{} is a {:?} wallpaper, not a scene",
                project.title,
                project.kind
            );
        }
        let scene = Scene::parse(&vfs.read(&project.file)?)?;
        let props = project.properties.clone();
        let caps = GlCaps::query(gl);
        let mut cache = TextureCache::default();
        let mut diagnostics = Diagnostics::default();
        let mut layers = Vec::new();
        let mut first_error: Option<anyhow::Error> = None;
        let mut drawable = 0usize;
        for (i, obj) in scene.objects.iter().enumerate() {
            let label = if obj.name.is_empty() {
                format!("object {}", obj.id)
            } else {
                obj.name.clone()
            };
            match &obj.kind {
                ObjectKind::Image(img) => {
                    drawable += 1;
                    let mut ctx = LoadCtx {
                        gl,
                        vfs,
                        caps: &caps,
                        cache: &mut cache,
                        props: &props,
                    };
                    match ImageLayer::load(&mut ctx, i, &label, img) {
                        Ok((layer, skipped)) => {
                            diagnostics.skipped.extend(skipped);
                            layers.push(layer);
                        }
                        Err(e) => {
                            skip(&mut diagnostics, format!("layer {label}"), one_line(&e));
                            first_error.get_or_insert(e);
                        }
                    }
                }
                ObjectKind::Particle(_) => {
                    if opts.max_particles != Some(0) {
                        drawable += 1;
                        skip(
                            &mut diagnostics,
                            format!("particles {label}"),
                            "particles are not supported yet",
                        );
                    }
                }
                ObjectKind::Sound(_) => skip(
                    &mut diagnostics,
                    format!("sound {label}"),
                    "sound is not supported yet",
                ),
                ObjectKind::Text(_) => skip(
                    &mut diagnostics,
                    format!("text {label}"),
                    "text layers are not supported yet",
                ),
                ObjectKind::Other => {}
            }
        }
        if layers.is_empty() && drawable > 0 {
            cache.destroy(gl);
            return Err(first_error
                .unwrap_or_else(|| anyhow::anyhow!("nothing in {} can be drawn", project.file)));
        }
        diagnostics.layers = layers.len();
        let g = &scene.general;
        let cc = g.clear_color.resolve(&props);
        let clear = if g.clear_enabled {
            [cc.x, cc.y, cc.z, 1.0]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        };
        let ortho = Vec2::new(
            g.orthogonal_projection.width.max(1.0),
            g.orthogonal_projection.height.max(1.0),
        );
        let copy = Program::new(gl, COPY_VS, COPY_FS).map_err(anyhow::Error::msg)?;
        let composite = Program::new(gl, COMPOSITE_VS, COPY_FS).map_err(anyhow::Error::msg)?;
        Ok(SceneRenderer {
            caps,
            cache,
            pool: CanvasPool::default(),
            quad: Quad::new(gl)?,
            layer_quad: Quad::layer(gl)?,
            copy,
            composite,
            objects: scene.objects,
            props,
            ortho,
            zoom: g.zoom,
            clear,
            layers,
            diagnostics,
            scene_canvas: None,
            frame_copy: None,
        })
    }

    pub fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    /// The scene units the target shows.
    pub fn visible_rect(&self, size: (u32, u32)) -> Rect {
        zoomed(cover_rect((self.ortho.x, self.ortho.y), size), self.zoom)
    }

    fn canvas_for(
        slot: &mut Option<Canvas>,
        pool: &mut CanvasPool,
        gl: &glow::Context,
        w: u32,
        h: u32,
    ) -> anyhow::Result<()> {
        if slot
            .as_ref()
            .is_some_and(|c| c.w != w.max(1) || c.h != h.max(1))
        {
            pool.give(slot.take().unwrap());
        }
        if slot.is_none() {
            *slot = Some(pool.take(gl, w, h, false)?);
        }
        Ok(())
    }

    /// Draws one frame into `target` (`None` is the default framebuffer),
    /// which must be `frame.width` by `frame.height`. The picture's top is
    /// written to row 0.
    pub fn render(
        &mut self,
        gl: &glow::Context,
        frame: &Frame,
        target: Option<glow::Framebuffer>,
    ) -> anyhow::Result<()> {
        let (w, h) = (frame.width.max(1), frame.height.max(1));
        Self::canvas_for(&mut self.scene_canvas, &mut self.pool, gl, w, h)?;
        let scene_canvas = self.scene_canvas.as_ref().unwrap();
        scene_canvas.clear(gl, self.clear);
        let visible = self.visible_rect((w, h));
        let view_proj = projection(visible);
        let worlds = world_matrices(&self.objects, &self.props, self.ortho);
        let pointer = pointer_uv(frame.mouse, (w, h), visible, (self.ortho.x, self.ortho.y));
        let daytime = now_daytime();
        // SAFETY: a context is current for every GL call below.
        unsafe {
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::SCISSOR_TEST);
        }
        for li in 0..self.layers.len() {
            let layer = &self.layers[li];
            let obj = &self.objects[layer.object];
            if !obj.visible.resolve(&self.props) {
                continue;
            }
            let ObjectKind::Image(img) = &obj.kind else {
                continue;
            };
            let model = layer_matrix(worlds[layer.object], layer.size, layer.alignment);
            let needs_copy =
                layer.pass.textures.iter().any(
                    |(_, s)| matches!(s, TextureSource::Target(n) if n.contains("FrameBuffer")),
                );
            if needs_copy {
                Self::canvas_for(&mut self.frame_copy, &mut self.pool, gl, w, h)?;
                let (src, dst) = (
                    self.scene_canvas.as_ref().unwrap(),
                    self.frame_copy.as_ref().unwrap(),
                );
                // SAFETY: both framebuffers are complete and w x h.
                unsafe {
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(src.fbo));
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(dst.fbo));
                    gl.blit_framebuffer(
                        0,
                        0,
                        w as i32,
                        h as i32,
                        0,
                        0,
                        w as i32,
                        h as i32,
                        glow::COLOR_BUFFER_BIT,
                        glow::NEAREST,
                    );
                }
            }
            let color = img.color.resolve(&self.props).to_array();
            let alpha = img.alpha.resolve(&self.props);
            let brightness = img.brightness.resolve(&self.props);
            let frame_copy = self.frame_copy.as_ref().map(|c| c.tex);
            let base = DrawUniforms {
                mvp: view_proj * model,
                model,
                view_proj,
                time: frame.time as f32,
                frametime: frame.delta as f32,
                daytime,
                pointer,
                target_size: (w, h),
                color,
                alpha,
                brightness,
                texture_sizes: [(0, 0); 8],
                effect_projection_inverse: Mat4::IDENTITY,
            };
            if self.layers[li].effects.is_some() {
                // Effects run at the layer's own resolution on screen.
                let world = worlds[self.layers[li].object];
                let ppw = w as f32 / visible.w.max(1.0);
                let size = self.layers[li].size;
                let sx = world.x_axis.truncate().length().max(1e-6);
                let sy = world.y_axis.truncate().length().max(1e-6);
                let cw = (size.x * sx * ppw).ceil().clamp(1.0, 4096.0) as u32;
                let ch = (size.y * sy * ppw).ceil().clamp(1.0, 4096.0) as u32;
                let a = self.pool.take(gl, cw, ch, false)?;
                let b = self.pool.take(gl, cw, ch, false)?;
                a.clear(gl, [0.0; 4]);
                let fill = Mat4::from_scale(glam::Vec3::new(1.0, -1.0, 1.0));
                let content = DrawUniforms {
                    mvp: fill,
                    model: Mat4::IDENTITY,
                    view_proj: fill,
                    target_size: (cw, ch),
                    ..base
                };
                draw_pass(
                    gl,
                    &mut self.layers[li].pass,
                    content,
                    frame_copy,
                    (w, h),
                    Blend::Replace,
                    &self.layer_quad,
                    &self.props,
                );
                let mut canvases = LayerCanvases { a, b };
                let inputs = EffectInputs {
                    time: frame.time as f32,
                    delta: frame.delta as f32,
                    daytime,
                    mouse: pointer,
                    projection_inverse: Mat4::from_scale(glam::Vec3::new(
                        self.ortho.x / size.x.max(1.0),
                        self.ortho.y / size.y.max(1.0),
                        1.0,
                    )),
                };
                let props = &self.props;
                if let Some(chain) = self.layers[li].effects.as_mut() {
                    chain.apply(gl, &inputs, &mut canvases, props)?;
                }
                let scene_canvas = self.scene_canvas.as_ref().unwrap();
                scene_canvas.bind(gl);
                self.layers[li].pass.blend.apply(gl);
                // SAFETY: a context is current; the canvas texture is alive.
                unsafe {
                    gl.active_texture(glow::TEXTURE0);
                    gl.bind_texture(glow::TEXTURE_2D, Some(canvases.a.tex));
                }
                self.composite.bind(gl);
                self.composite.set_i32(gl, "u_tex", 0);
                self.composite
                    .set_mat4(gl, "u_mvp", &(view_proj * model).to_cols_array());
                self.layer_quad.draw(gl);
                self.pool.give(canvases.a);
                self.pool.give(canvases.b);
            } else {
                self.scene_canvas.as_ref().unwrap().bind(gl);
                let blend = self.layers[li].pass.blend;
                draw_pass(
                    gl,
                    &mut self.layers[li].pass,
                    base,
                    frame_copy,
                    (w, h),
                    blend,
                    &self.layer_quad,
                    &self.props,
                );
            }
        }
        // Copy the scene to the target.
        let scene_canvas = self.scene_canvas.as_ref().unwrap();
        // SAFETY: a context is current; the target is w x h.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
            gl.viewport(0, 0, w as i32, h as i32);
            gl.disable(glow::BLEND);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(scene_canvas.tex));
        }
        self.copy.bind(gl);
        self.copy.set_i32(gl, "u_tex", 0);
        self.quad.draw(gl);
        Ok(())
    }

    /// Frees every GPU object.
    pub fn destroy(self, gl: &glow::Context) {
        for l in self.layers {
            l.destroy(gl);
        }
        for c in [self.scene_canvas, self.frame_copy].into_iter().flatten() {
            c.destroy(gl);
        }
        self.pool.destroy(gl);
        self.cache.destroy(gl);
        self.quad.destroy(gl);
        self.layer_quad.destroy(gl);
        self.copy.destroy(gl);
        self.composite.destroy(gl);
        let _ = (Mat4::IDENTITY, self.caps);
    }
}

/// Binds a layer pass's textures and uniforms and draws the layer quad into
/// the bound framebuffer.
#[allow(clippy::too_many_arguments)]
fn draw_pass(
    gl: &glow::Context,
    pass: &mut CompiledPass,
    mut u: DrawUniforms,
    frame_copy: Option<glow::Texture>,
    frame_size: (u32, u32),
    blend: Blend,
    quad: &Quad,
    props: &UserProperties,
) {
    // SAFETY: a context is current; texture units 0..8 exist in GLES 3.
    unsafe {
        for (slot, src) in &pass.textures {
            let (tex, size) = match src {
                TextureSource::File(t) => (Some(t.tex), t.image_size),
                TextureSource::Target(n) if n.contains("FrameBuffer") => (frame_copy, frame_size),
                TextureSource::Target(_) => (None, (0, 0)),
            };
            if (*slot as usize) < 8 {
                gl.active_texture(glow::TEXTURE0 + slot);
                gl.bind_texture(glow::TEXTURE_2D, tex);
                u.texture_sizes[*slot as usize] = size;
            }
        }
        gl.active_texture(glow::TEXTURE0);
    }
    pass.set_uniforms(gl, &u, props);
    blend.apply(gl);
    quad.draw(gl);
}
