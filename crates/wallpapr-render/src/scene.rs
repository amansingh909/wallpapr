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
use crate::particles::Particles;
use crate::textures::TextureCache;
use crate::transform::{layer_matrix, world_matrices};
use crate::{Diagnostics, Drawn, Frame, LoadOptions, Skipped};
use wallpapr_formats::particle::ParticleDef;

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

/// One thing to draw, in scene object order.
#[derive(Debug, Clone, Copy)]
enum DrawItem {
    Layer(usize),
    Particles(usize),
}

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
    /// Pixels per scene unit past which drawing shows no more detail, or
    /// `None` when more pixels always show more. See [`detail_ppu`].
    detail_ppu: Option<f32>,
    zoom: f32,
    /// Particle time per second of frame time.
    particle_speed: f32,
    clear: [f32; 4],
    layers: Vec<ImageLayer>,
    systems: Vec<(usize, Particles)>,
    /// Layers and particle systems in scene object order.
    draw_order: Vec<DrawItem>,
    diagnostics: Diagnostics,
    scene_canvas: Option<Canvas>,
    frame_copy: Option<Canvas>,
    /// The canvas size each effect layer used in the last frame.
    effect_sizes: Vec<(u32, u32)>,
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
        let mut props = project.properties.clone();
        props.apply_preset_json(&opts.options.clone().into_iter().collect());
        let caps = GlCaps::query(gl);
        let mut cache = TextureCache::default();
        let mut diagnostics = Diagnostics::default();
        let mut layers = Vec::new();
        let mut systems: Vec<(usize, Particles)> = Vec::new();
        let mut first_error: Option<anyhow::Error> = None;
        let mut drawable = 0usize;
        let op = &scene.general.orthogonal_projection;
        let ortho = Vec2::new(op.width.max(1.0), op.height.max(1.0));
        let load_worlds = world_matrices(&scene.objects, &props, ortho);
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
                ObjectKind::Particle(p) => {
                    if opts.max_particles != Some(0) {
                        drawable += 1;
                        let def = match (&p.particle_path, &p.inline_particle) {
                            (Some(path), _) => vfs
                                .read(path)
                                .map_err(anyhow::Error::from)
                                .and_then(|b| Ok(ParticleDef::parse(&b)?)),
                            (None, Some(v)) => {
                                ParticleDef::from_json(v).map_err(anyhow::Error::from)
                            }
                            _ => Err(anyhow::anyhow!("no particle file")),
                        };
                        let mut ctx = LoadCtx {
                            gl,
                            vfs,
                            caps: &caps,
                            cache: &mut cache,
                            props: &props,
                        };
                        // A fixed seed per object: the same scene always
                        // starts the same, and its systems differ.
                        let seed = 0x9E37_79B9_7F4A_7C15u64.wrapping_mul(i as u64 + 1);
                        let loaded = def.and_then(|d| {
                            Particles::load(&mut ctx, obj, &d, seed, opts.max_particles)
                        });
                        match loaded {
                            Ok((mut sys, skipped)) => {
                                sys.set_world(load_worlds[i]);
                                let name = wallpapr_formats::reads::effect_name(
                                    &obj.name,
                                    p.particle_path.as_deref(),
                                );
                                let own = opts.effect_sizes.get(&name).copied().unwrap_or(1.0);
                                sys.set_size_scale(opts.particle_size * own);
                                diagnostics.skipped.extend(skipped);
                                systems.push((i, sys));
                            }
                            Err(e) => {
                                skip(&mut diagnostics, format!("particles {label}"), one_line(&e));
                                first_error.get_or_insert(e);
                            }
                        }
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
        if layers.is_empty() && systems.is_empty() && drawable > 0 {
            cache.destroy(gl);
            return Err(first_error
                .unwrap_or_else(|| anyhow::anyhow!("nothing in {} can be drawn", project.file)));
        }
        diagnostics.layers = layers.len();
        diagnostics.particle_systems = systems.len();
        let mut draw_order: Vec<(usize, DrawItem)> = layers
            .iter()
            .enumerate()
            .map(|(li, l)| (l.object, DrawItem::Layer(li)))
            .chain(
                systems
                    .iter()
                    .enumerate()
                    .map(|(pi, (oi, _))| (*oi, DrawItem::Particles(pi))),
            )
            .collect();
        draw_order.sort_by_key(|(oi, _)| *oi);
        let draw_order = draw_order.into_iter().map(|(_, d)| d).collect();
        let g = &scene.general;
        let cc = g.clear_color.resolve(&props);
        let clear = if g.clear_enabled {
            [cc.x, cc.y, cc.z, 1.0]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        };
        let detail_ppu = detail_ppu(&layers, &load_worlds);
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
            detail_ppu,
            zoom: g.zoom,
            particle_speed: opts.particle_speed.max(0.0),
            clear,
            layers,
            systems,
            draw_order,
            diagnostics,
            scene_canvas: None,
            frame_copy: None,
            effect_sizes: Vec::new(),
        })
    }

    pub fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    /// Simulated seconds of each particle system, in load order.
    pub fn particle_elapsed(&self) -> Vec<f32> {
        self.systems
            .iter()
            .map(|(_, s)| s.sys.elapsed_time())
            .collect()
    }

    /// The canvas size each effect layer used in the last frame.
    pub fn effect_canvas_sizes(&self) -> Vec<(u32, u32)> {
        self.effect_sizes.clone()
    }

    /// The scene units the target shows.
    pub fn visible_rect(&self, size: (u32, u32)) -> Rect {
        zoomed(cover_rect((self.ortho.x, self.ortho.y), size), self.zoom)
    }

    /// The size to draw at for a `size` target: `size` itself, or smaller
    /// (same shape) when the scene holds less detail than that many pixels
    /// show, so drawing finer would only stretch its pictures.
    ///
    /// Only up to a 4:3 stretch (1920x1080 for 2560x1440, as measured):
    /// past that the particles, drawn at screen resolution, visibly soften.
    /// And only when the crop starts on a whole picture pixel: half a pixel
    /// off, every picture pixel would be blurred before the stretch.
    pub fn useful_size(&self, size: (u32, u32)) -> (u32, u32) {
        let (w, h) = (size.0.max(1), size.1.max(1));
        let Some(ppu) = self.detail_ppu else {
            return (w, h);
        };
        let visible = self.visible_rect((w, h));
        let f = (visible.w * ppu / w as f32).max(visible.h * ppu / h as f32);
        if f >= 1.0 || f < 0.75 - 1e-3 {
            return (w, h);
        }
        let whole = |v: f32| (v - v.round()).abs() < 0.01;
        if !whole(visible.x * ppu) || !whole(visible.y * ppu) {
            return (w, h);
        }
        (
            ((w as f32 * f).round() as u32).max(1),
            ((h as f32 * f).round() as u32).max(1),
        )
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
        let drawn = self.draw(gl, frame)?;
        // SAFETY: a context is current; the target is w x h.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
            gl.viewport(0, 0, drawn.width as i32, drawn.height as i32);
            gl.disable(glow::BLEND);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(drawn.tex));
        }
        self.copy.bind(gl);
        self.copy.set_i32(gl, "u_tex", 0);
        self.quad.draw(gl);
        Ok(())
    }

    /// Draws one frame into the renderer's own canvas, `frame.width` by
    /// `frame.height`, and returns it. The picture's top is in row 0. The
    /// canvas is reused by the next `draw`.
    pub fn draw(&mut self, gl: &glow::Context, frame: &Frame) -> anyhow::Result<Drawn> {
        let (w, h) = (frame.width.max(1), frame.height.max(1));
        self.effect_sizes.clear();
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
        for item in self.draw_order.clone() {
            let li = match item {
                DrawItem::Layer(li) => li,
                DrawItem::Particles(pi) => {
                    let oi = self.systems[pi].0;
                    if !self.objects[oi].visible.resolve(&self.props) {
                        continue;
                    }
                    let pointer_world =
                        [pointer[0] * self.ortho.x, (1.0 - pointer[1]) * self.ortho.y];
                    let sys = &mut self.systems[pi].1;
                    sys.set_world(worlds[oi]);
                    sys.update(frame.delta as f32 * self.particle_speed, pointer_world);
                    let copy = if sys.refract() {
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
                        Some(dst.tex)
                    } else {
                        None
                    };
                    self.scene_canvas.as_ref().unwrap().bind(gl);
                    let base = DrawUniforms {
                        mvp: view_proj,
                        model: Mat4::IDENTITY,
                        view_proj,
                        time: frame.time as f32,
                        frametime: frame.delta as f32,
                        daytime,
                        pointer,
                        target_size: (w, h),
                        color: [1.0, 1.0, 1.0],
                        alpha: 1.0,
                        brightness: 1.0,
                        texture_sizes: [(0, 0); 8],
                        effect_projection_inverse: Mat4::IDENTITY,
                    };
                    let centre = Vec2::new(self.ortho.x * 0.5, self.ortho.y * 0.5);
                    self.systems[pi]
                        .1
                        .draw(gl, &base, centre, copy, (w, h), &self.props);
                    continue;
                }
            };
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
                // Effects run at the layer's resolution on screen, but at no
                // more than one pixel per scene unit: past that they only
                // cost more without showing more detail.
                let world = worlds[self.layers[li].object];
                let ppw = (w as f32 / visible.w.max(1.0)).min(1.0);
                let size = self.layers[li].size;
                let sx = world.x_axis.truncate().length().max(1e-6);
                let sy = world.y_axis.truncate().length().max(1e-6);
                let cw = (size.x * sx * ppw).ceil().clamp(1.0, 4096.0) as u32;
                let ch = (size.y * sy * ppw).ceil().clamp(1.0, 4096.0) as u32;
                self.effect_sizes.push((cw, ch));
                let (layers, props, scene_canvas, composite, layer_quad, ortho) = (
                    &mut self.layers,
                    &self.props,
                    &self.scene_canvas,
                    &mut self.composite,
                    &self.layer_quad,
                    self.ortho,
                );
                // The pool takes both canvases back even when an effect fails.
                self.pool.with_pair(gl, cw, ch, |a, b| {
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
                        &mut layers[li].pass,
                        content,
                        frame_copy,
                        (w, h),
                        Blend::Replace,
                        layer_quad,
                        props,
                    );
                    let mut canvases = LayerCanvases { a, b };
                    let inputs = EffectInputs {
                        time: frame.time as f32,
                        delta: frame.delta as f32,
                        daytime,
                        mouse: pointer,
                        projection_inverse: Mat4::from_scale(glam::Vec3::new(
                            ortho.x / size.x.max(1.0),
                            ortho.y / size.y.max(1.0),
                            1.0,
                        )),
                    };
                    if let Some(chain) = layers[li].effects.as_mut() {
                        chain.apply(gl, &inputs, &mut canvases, props)?;
                    }
                    let scene_canvas = scene_canvas.as_ref().unwrap();
                    scene_canvas.bind(gl);
                    layers[li].pass.blend.apply(gl);
                    // SAFETY: a context is current; the canvas texture is alive.
                    unsafe {
                        gl.active_texture(glow::TEXTURE0);
                        gl.bind_texture(glow::TEXTURE_2D, Some(canvases.a.tex));
                    }
                    composite.bind(gl);
                    composite.set_i32(gl, "u_tex", 0);
                    composite.set_mat4(gl, "u_mvp", &(view_proj * model).to_cols_array());
                    layer_quad.draw(gl);
                    Ok(())
                })?;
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
        let scene_canvas = self.scene_canvas.as_ref().unwrap();
        Ok(Drawn {
            tex: scene_canvas.tex,
            width: w,
            height: h,
        })
    }

    /// Frees every GPU object.
    pub fn destroy(self, gl: &glow::Context) {
        for (_, sys) in self.systems {
            sys.destroy(gl);
        }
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

/// Pixels per scene unit past which a scene shows no more detail: when
/// every layer is a plain picture (Wallpaper Engine's generic image
/// shaders), the densest picture, and never under one pixel per unit so
/// particles stay crisp. `None` when a layer draws its own detail (any other
/// shader), has no picture, or there is no layer.
fn detail_ppu(layers: &[ImageLayer], worlds: &[Mat4]) -> Option<f32> {
    if layers.is_empty() {
        return None;
    }
    let mut ppu = 1.0f32;
    for l in layers {
        let shader = l.pass.shader.to_ascii_lowercase();
        let plain = shader
            .strip_prefix("genericimage")
            .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()));
        if !plain {
            return None;
        }
        let (tw, th) = l
            .pass
            .textures
            .iter()
            .find_map(|(slot, src)| match (slot, src) {
                (0, TextureSource::File(t)) => Some(t.image_size),
                _ => None,
            })?;
        let world = worlds.get(l.object)?;
        let sx = world.x_axis.truncate().length() * l.size.x;
        let sy = world.y_axis.truncate().length() * l.size.y;
        if sx <= 0.0 || sy <= 0.0 {
            continue;
        }
        ppu = ppu.max(tw as f32 / sx).max(th as f32 / sy);
    }
    Some(ppu)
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
