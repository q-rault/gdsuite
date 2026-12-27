//! Keeps the Godot that the editor starts in the background: Linux has no Dock.

use crate::GAME_LIMIT;
use std::path::Path;
use std::process::Command;

/// The project copy asks for a minimized window without focus: see `prepare.gd`.
pub fn in_background(command: &mut Command, _godot: &Path, library: &Path) {
    // Only the launcher of the test build sets it, after this.
    command.env_remove(GAME_LIMIT);
    // The library also ends the games of the tests: see `GAME_LIMIT`.
    command.env("LD_PRELOAD", library);
}

pub fn without_dock_icon() {}
