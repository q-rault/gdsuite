//! What the editor asks of Linux directly.

use gpui::Window;
use std::io;
use std::path::{Path, PathBuf};

/// Where the key is, whatever the layout prints on it: not known yet.
pub(crate) fn key_code() -> Option<u16> {
    None
}

pub(crate) fn discard_marked_text(_: &Window) {}

pub(crate) fn trash(file: &Path) -> io::Result<()> {
    trash::delete(file).map_err(io::Error::other)
}

/// Where the applications of this user keep their files.
pub(crate) fn support(home: &Path) -> PathBuf {
    home.join(".local/share")
}

/// The projects that Godot's own list knows.
pub(crate) fn godot_projects(home: &Path) -> PathBuf {
    home.join(".local/share/godot/projects.cfg")
}

pub(crate) fn logs(home: &Path) -> PathBuf {
    home.join(".local/state/GDSuite Workbench")
}

#[cfg(feature = "testing")]
pub(crate) fn stay_hidden() {}

#[cfg(feature = "testing")]
pub(crate) use gpui_platform::current_headless_renderer as headless_renderer;
