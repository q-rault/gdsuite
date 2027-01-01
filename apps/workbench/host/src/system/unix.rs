//! What macOS and Linux have in common.

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};

/// Whether two paths are the same file, as `Coin` and `coin` on a Mac.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (a.symlink_metadata(), b.symlink_metadata()) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    }
}

/// When a file's content and its entry changed: seconds, nanoseconds, seconds.
pub(crate) fn changed(data: &std::fs::Metadata) -> (i64, i64, i64) {
    (data.mtime(), data.mtime_nsec(), data.ctime())
}

/// Lets nobody else in this folder. It fails for a folder of someone else.
pub(crate) fn only_me(folder: &Path) -> std::io::Result<()> {
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
}

/// Whether this is a folder of this user, and not a link, where nobody else can write.
pub(crate) fn mine(folder: &Path) -> bool {
    // SAFETY: it only reads the user of this process.
    let me = unsafe { libc::geteuid() };
    folder.symlink_metadata().is_ok_and(|found| found.is_dir() && found.uid() == me && found.mode() & 0o022 == 0)
}

pub(crate) fn executable(info: &std::fs::Metadata) -> bool {
    info.permissions().mode() & 0o111 != 0
}

/// A program and all that it starts, to stop together.
pub(crate) struct Group(libc::pid_t);

impl Group {
    /// To call before the program starts.
    pub(crate) fn prepare(command: &mut Command) {
        command.process_group(0);
    }

    pub(crate) fn of(child: &Child) -> std::io::Result<Self> {
        Ok(Self(child.id() as libc::pid_t))
    }

    pub(crate) fn kill(&self) {
        // SAFETY: process_group(0) gave this child a group of its own. A negative
        // PID addresses that group. The positive PID is representable on macOS.
        unsafe { libc::kill(-self.0, libc::SIGKILL) };
    }
}

/// Stops a process where it is, or lets it go on. Whether that worked.
pub(crate) fn freeze(process: u32, frozen: bool) -> bool {
    // SAFETY: a process that the test started.
    unsafe { libc::kill(process.cast_signed(), if frozen { libc::SIGSTOP } else { libc::SIGCONT }) == 0 }
}

/// The command that unpacks an archive into a folder.
pub(crate) fn unzip(file: &Path, folder: &Path) -> Command {
    let mut command = Command::new("/usr/bin/unzip");
    command.args(["-q", "-o"]).arg(file).arg("-d").arg(folder);
    command
}

/// Ends this process at once, as a crash would.
pub(crate) fn die() {
    // SAFETY: only this process.
    unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
}

/// What `canonicalize` gives, as people write it.
pub(super) fn plain(path: std::path::PathBuf) -> std::path::PathBuf {
    path
}

/// Runs a shell script.
pub(crate) fn script(script: &Path) -> Command {
    Command::new(script)
}

/// The platform that draws text for an editor without a window.
#[cfg(feature = "testing")]
pub(crate) fn headless_platform() -> std::rc::Rc<dyn gpui::Platform> {
    gpui_platform::current_platform(true)
}

/// The process that started this one.
#[cfg(feature = "testing")]
pub(crate) use std::os::unix::process::parent_id;
