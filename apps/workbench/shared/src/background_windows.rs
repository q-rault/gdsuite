//! Keeps the Godot that the editor starts in the background: Windows has no Dock.

use crate::GAME_LIMIT;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::OnceLock;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

/// The project copy asks for a minimized window without focus: see `prepare.gd`.
/// The host ends the games of the tests itself, with a job object.
pub fn in_background(command: &mut Command, _godot: &Path, _library: &Path) {
    command.env_remove(GAME_LIMIT);
    // Without it, a Godot started by a windowed program opens a console.
    command.creation_flags(CREATE_NO_WINDOW);
}

pub fn without_dock_icon() {}

/// The preview ends at once with this process, however this one ends.
pub(crate) fn end_with_this(child: &Child) {
    /// The handle of the job. Windows closes it with this process.
    static JOB: OnceLock<usize> = OnceLock::new();
    // SAFETY: a job without a name, never closed, and a child that is still held.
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
