//! What differs from one system to another, behind the same functions.
//! macOS shows Godot's images in a native view over the window. On Linux and Windows, GPUI paints them.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

#[cfg(any(target_os = "linux", windows))]
mod painted;
#[cfg(any(target_os = "linux", windows))]
pub(crate) use painted::*;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub(crate) use unix::*;

/// Paths as Godot and the editor write them.
pub(crate) trait PathText {
    /// The path without links, in the form that other paths are compared with.
    fn real(&self) -> std::io::Result<std::path::PathBuf>;
    /// The path as text, with `/` as in `res://`.
    fn slashed(&self) -> String;
}

impl PathText for std::path::Path {
    fn real(&self) -> std::io::Result<std::path::PathBuf> {
        self.canonicalize().map(plain)
    }

    fn slashed(&self) -> String {
        let text = self.to_string_lossy();
        if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() }
    }
}
