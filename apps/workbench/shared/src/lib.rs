//! What both sides of the bridge need: shared images, one clock and the host's
//! connection to Godot. Messages are lines of text on a Unix socket.

mod host;
pub mod net;
pub use host::{BRIDGE, DOCK_ICON, DOCK_REPORT, Engine, Event, GAME_LIMIT, SILENT};

// What another system would do its own way.
#[path = "background_macos.rs"]
mod background;
#[path = "image_macos.rs"]
mod image;
pub use background::{in_background, without_dock_icon};
pub use image::*;

/// Images in the ring. Godot writes one while the host shows another.
pub const SLOTS: usize = 3;
