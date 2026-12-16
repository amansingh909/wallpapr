//! Wallpapr's side of Wayland: one background layer surface per screen,
//! drawn with OpenGL ES 3 on the compositor's GPU.

mod closing;
mod cosmic;
mod desktop;
mod gl;
mod overlap;
mod windows;

pub use closing::{CLOSING_GRACE, ClosingWindows};
pub use desktop::{Desktop, DesktopEvent, ScreenInfo, buffer_size, connect};
pub use overlap::{OverlapTracker, Rect, covered_fraction};
pub use smithay_client_toolkit::reexports::calloop;
pub use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
pub use wayland_client::{Connection, EventQueue};
pub use windows::{ScreenWindows, WindowTracker};
