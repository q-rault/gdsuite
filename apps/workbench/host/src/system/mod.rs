//! What differs from one system to another, behind the same functions.
//! macOS shows Godot's images in a native view over the window. On Linux, GPUI paints them.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod painted;
#[cfg(target_os = "linux")]
pub(crate) use {linux::*, painted::*};

mod unix;
pub(crate) use unix::*;
