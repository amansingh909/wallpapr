//! Draws Wallpaper Engine scenes with OpenGL ES 3.

pub mod camera;
pub mod device;
pub mod effect;
pub mod egl;
pub mod gl;
pub mod layer;
pub mod material;
pub mod particles;
pub mod present;
pub mod scene;
pub mod textures;
pub mod transform;

pub use present::Presenter;
pub use scene::SceneRenderer;

/// A drawn frame: a texture with the picture's top in row 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drawn {
    pub tex: glow::Texture,
    pub width: u32,
    pub height: u32,
}

/// One frame's timing and input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Target size in pixels.
    pub width: u32,
    pub height: u32,
    /// Seconds since the scene started.
    pub time: f64,
    /// Seconds since the previous frame.
    pub delta: f64,
    pub frame: u64,
    /// Pointer position in target pixels, y down.
    pub mouse: [f32; 2],
}

/// A piece of the scene that is not drawn, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub what: String,
    pub reason: String,
}

/// What loading found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diagnostics {
    pub skipped: Vec<Skipped>,
    /// Image layers that will draw.
    pub layers: usize,
    /// Particle systems that will draw.
    pub particle_systems: usize,
}

/// Choices made when a scene loads.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadOptions {
    /// Caps every particle system's count; `Some(0)` turns particles off.
    pub max_particles: Option<u32>,
    /// How fast particle time runs: 1.0 is the scene's own speed.
    pub particle_speed: f32,
    /// How wide particles are drawn: 1.0 is the scene's own size.
    pub particle_size: f32,
    /// Each particle effect's size by its name, times `particle_size`.
    pub effect_sizes: std::collections::BTreeMap<String, f32>,
    /// The wallpaper's options over its creator's values.
    pub options: std::collections::BTreeMap<String, serde_json::Value>,
}

impl Default for LoadOptions {
    fn default() -> LoadOptions {
        LoadOptions {
            max_particles: None,
            particle_speed: 1.0,
            particle_size: 1.0,
            effect_sizes: Default::default(),
            options: Default::default(),
        }
    }
}
