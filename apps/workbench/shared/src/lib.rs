//! What both sides of the bridge need: shared images, one clock and the host's
//! connection to Godot. Messages are lines of text on a Unix socket.

mod host;
pub mod net;
pub use host::{BRIDGE, DOCK_ICON, DOCK_REPORT, Engine, Event, GAME_LIMIT, SILENT};

// Each system has its own images, and its own way to keep Godot in the background.
#[cfg_attr(target_os = "macos", path = "background_macos.rs")]
#[cfg_attr(target_os = "linux", path = "background_linux.rs")]
#[cfg_attr(windows, path = "background_windows.rs")]
mod background;
#[cfg_attr(target_os = "macos", path = "image_macos.rs")]
#[cfg_attr(any(target_os = "linux", windows), path = "image_memory.rs")]
mod image;
pub use background::{in_background, without_dock_icon};
pub use image::*;

/// Images in the ring. Godot writes one while the host shows another.
pub const SLOTS: usize = 3;
