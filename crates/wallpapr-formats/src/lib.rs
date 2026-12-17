//! Readers for Wallpaper Engine wallpaper files: project.json, `.pkg`
//! archives, textures, scenes, materials, effects and particles.

pub mod error;
pub mod material;
pub mod particle;
pub mod pkg;
pub mod project;
pub mod props;
pub mod reads;
pub mod scene;
pub mod tex;
pub mod util;
pub mod value;
pub mod vfs;

pub use error::FormatError;
pub use pkg::PkgArchive;
pub use project::{Project, WallpaperKind, infer_kind};
pub use props::{Choice, PropertyDef, PropertyType, UserPropValue, UserProperties};
pub use util::normalize_path;
pub use vfs::Vfs;
