//! Wallpapr's side of Wayland: one background layer surface per screen,
//! drawn with OpenGL ES 3 on the compositor's GPU.

mod desktop;
mod gl;

pub use desktop::{Desktop, DesktopEvent, ScreenInfo, buffer_size, connect};
pub use smithay_client_toolkit::reexports::calloop;
pub use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
pub use wayland_client::{Connection, EventQueue};
