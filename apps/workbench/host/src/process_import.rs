//! Godot imports what changed in the preview's copy, in a process of its own.

use crate::launch::Process;
use crate::output::Stream;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Waits for the import: never call it from the window's thread.
pub(crate) fn import_copy(godot: &Path, preview: &Path, stream: &Stream) -> Result<(), String> {
    let mut command = Command::new(godot);
    command.current_dir(preview).args(["--headless", "--import", "--path"]).arg(preview);
    let failed = |error: std::io::Error| format!("Impossible d’importer les fichiers modifiés. {error}");
    let mut process = Process::start(command, stream).map_err(failed)?;
    loop {
        match process.poll().map_err(failed)? {
            Some(status) if status.success() => return Ok(()),
            Some(_) => return Err("Godot n’a pas pu importer les fichiers modifiés. Le détail est dans la Sortie.".into()),
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}
