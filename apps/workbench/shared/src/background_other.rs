//! Keeps the Godot that the editor starts in the background, where there is no Dock.

use crate::GAME_LIMIT;
use std::path::Path;
use std::process::Command;

/// The project copy asks for a minimized window without focus: see `prepare.gd`.
pub fn in_background(command: &mut Command, _godot: &Path, library: &Path) {
    // Only the launcher of the test build sets it, after this.
    command.env_remove(GAME_LIMIT);
    // The library also ends the games of the tests: see `GAME_LIMIT`.
    #[cfg(target_os = "linux")]
    command.env("LD_PRELOAD", library);
    #[cfg(windows)]
    {
        let _ = library;
        use std::os::windows::process::CommandExt;
        // Without it, a Godot started by a windowed program opens a console.
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
}

pub fn without_dock_icon() {}
