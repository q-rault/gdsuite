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

/// The preview stops by itself when its socket closes.
#[cfg(not(windows))]
pub fn end_with_this(_: &std::process::Child) {}

/// The preview ends at once with this process, however it ends: until then, its
/// files cannot be removed.
#[cfg(windows)]
pub fn end_with_this(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    /// The handle of the job. Windows closes it with this process.
    static JOB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    // Safety: a job without a name, never closed, and a child that is still held.
    unsafe {
        let job = *JOB.get_or_init(|| {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            );
            job as usize
        });
        AssignProcessToJobObject(job as _, child.as_raw_handle());
    }
}
