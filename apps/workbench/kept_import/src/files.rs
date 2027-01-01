//! The files of a project: their list, their signatures and their copies.

use crate::Files;
use sha2::{Digest, Sha256};
use std::fs::{self, Metadata};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Folders of a project that its copy leaves out.
const SKIPPED: [&str; 3] = [".git", ".godot", ".build"];

pub fn hash(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn nanoseconds(time: SystemTime) -> i128 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_nanos() as i128,
        Err(before) => -(before.duration().as_nanos() as i128),
    }
}

/// An error that names its file.
fn at<T>(path: &Path, result: io::Result<T>) -> io::Result<T> {
    result.map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
}

/// The files under a folder, with `/`. Like Godot, `seen` leaves out the folders whose name
/// starts with a dot and those with a `.gdignore`, but not the file that says so.
pub fn list(root: &Path, seen: bool) -> Vec<String> {
    fn add(folder: &Path, inside: &str, seen: bool, found: &mut Vec<String>) {
        // As Godot: what cannot be read is not there.
        let Ok(entries) = fs::read_dir(folder) else { return };
        let entries: Vec<_> = entries.flatten().collect();
        if seen && entries.iter().any(|entry| entry.file_name() == ".gdignore" && !entry.path().is_dir()) {
            found.push(format!("{inside}.gdignore"));
            return;
        }
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if !path.is_dir() {
                if !(seen && name == ".DS_Store") {
                    found.push(format!("{inside}{name}"));
                }
            } else if !path.is_symlink() && !(seen && name.starts_with('.')) {
                add(&path, &format!("{inside}{name}/"), seen, found);
            }
        }
    }
    let mut found = Vec::new();
    add(root, "", seen, &mut found);
    found
}

/// Each file Godot may import, with what changes when it is written.
pub fn signatures(project: &Path, by_content: bool) -> io::Result<Files> {
    let mut found = Files::new();
    for name in list(project, true) {
        let path = project.join(&name);
        let info = match path.symlink_metadata() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            info => at(&path, info)?,
        };
        // A copy has its own dates: only what the file holds counts.
        let signature = if !by_content {
            format!("{} {}", nanoseconds(info.modified()?), changed(&info)?)
        } else if info.is_symlink() {
            hash(at(&path, fs::read_link(&path))?.as_os_str().as_encoded_bytes())
        } else if info.is_file() {
            hash(&at(&path, fs::read(&path))?)
        } else {
            // Reading a pipe would never end.
            String::new()
        };
        found.insert(name, format!("{} {signature}", info.len()));
    }
    Ok(found)
}

/// When the entry of a file changed, which no program can set back.
#[cfg(unix)]
fn changed(info: &Metadata) -> io::Result<i128> {
    use std::os::unix::fs::MetadataExt;
    Ok(i128::from(info.ctime()) * 1_000_000_000 + i128::from(info.ctime_nsec()))
}

/// When the file was created: Windows gives nothing better.
#[cfg(windows)]
fn changed(info: &Metadata) -> io::Result<i128> {
    info.created().map(nanoseconds)
}

/// Whether two files hold the same.
pub fn same(a: &Path, b: &Path) -> io::Result<bool> {
    Ok(a.is_file() && at(a, fs::read(a))? == at(b, fs::read(b))?)
}

/// Copies a file with its date, which Godot compares.
pub fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    at(from, fs::copy(from, to))?;
    // Windows copies the date too, and does not change that of a file opened to read.
    #[cfg(unix)]
    at(to, fs::File::open(to)?.set_modified(from.metadata()?.modified()?))?;
    Ok(())
}

/// Copies files and folders into a folder, or one of them under another name.
#[cfg(unix)]
pub fn clone(from: &[PathBuf], to: &Path) -> io::Result<()> {
    // -c clones on APFS: no data is copied. -p keeps the dates Godot compares.
    // GNU's own word for a clone falls back to a copy.
    let how: &[&str] = if cfg!(target_os = "macos") { &["-cRp"] } else { &["--reflink=auto", "-Rp"] };
    run(std::process::Command::new("cp").args(how).args(from).arg(to))
}

#[cfg(unix)]
fn run(command: &mut std::process::Command) -> io::Result<()> {
    let status = command.status()?;
    if status.success() { Ok(()) } else { Err(io::Error::other(format!("{}: {status}", command.get_program().display()))) }
}

#[cfg(windows)]
pub fn clone(from: &[PathBuf], to: &Path) -> io::Result<()> {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    fn one(from: &Path, to: &Path) -> io::Result<()> {
        let info = at(from, from.symlink_metadata())?;
        if info.is_symlink() {
            let target = at(from, fs::read_link(from))?;
            // `tidy` would remove the others, and Windows lets few people make a link.
            return match (target.has_root(), from.is_dir()) {
                (true, _) => Ok(()),
                (_, true) => at(to, symlink_dir(target, to)),
                (_, false) => at(to, symlink_file(target, to)),
            };
        }
        if !info.is_dir() {
            return copy_file(from, to);
        }
        at(to, fs::create_dir(to))?;
        for entry in at(from, fs::read_dir(from))? {
            let entry = entry?;
            one(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    }
    let into = to.is_dir();
    for path in from {
        match path.file_name().filter(|_| into) {
            Some(name) => one(path, &to.join(name))?,
            None => one(path, to)?,
        }
    }
    Ok(())
}

pub fn copy_project(project: &Path, target: &Path) -> io::Result<()> {
    at(target, fs::create_dir(target))?;
    let mut names = Vec::new();
    for entry in at(project, fs::read_dir(project))? {
        let entry = entry?;
        if !SKIPPED.iter().any(|skipped| entry.file_name() == *skipped) {
            names.push(entry.path());
        }
    }
    let copied = clone(&names, target);
    // cp stops on what it cannot copy, like a socket.
    #[cfg(unix)]
    let copied = copied.or_else(|_| {
        let folder = |path: &Path| {
            let mut path = path.as_os_str().to_owned();
            path.push("/");
            path
        };
        let skipped = SKIPPED.map(|name| format!("--exclude={name}"));
        run(std::process::Command::new("rsync").args(["-a", "--safe-links"]).args(skipped).args([folder(project), folder(target)]))
    });
    copied?;
    tidy(target, target)
}

/// Takes out of a copy the folders of Git and Godot and the links that lead out, and
/// makes the rest writable.
fn tidy(root: &Path, folder: &Path) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(folder) else { return Ok(()) };
    for entry in entries.collect::<io::Result<Vec<_>>>()? {
        let path = entry.path();
        let info = at(&path, path.symlink_metadata())?;
        if info.is_dir() && SKIPPED.iter().any(|skipped| entry.file_name() == *skipped) {
            at(&path, fs::remove_dir_all(&path))?;
            continue;
        }
        unlock(&path, &info)?;
        if info.is_symlink() {
            if leaves(root, &path, &fs::read_link(&path)?) {
                // Windows has links that are folders.
                at(&path, fs::remove_file(&path).or_else(|_| fs::remove_dir(&path)))?;
            }
        } else if info.is_dir() {
            tidy(root, &path)?;
        }
    }
    Ok(())
}

/// A file locked in the Finder: the copy must stay writable.
#[cfg(target_os = "macos")]
fn unlock(path: &Path, info: &Metadata) -> io::Result<()> {
    use std::os::macos::fs::MetadataExt;
    use std::os::unix::ffi::OsStrExt;
    if info.st_flags() & libc::UF_IMMUTABLE == 0 {
        return Ok(());
    }
    let name = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: a path that ends with a zero, and lives until the call returns.
    let done = unsafe { libc::lchflags(name.as_ptr(), info.st_flags() & !libc::UF_IMMUTABLE) };
    if done == 0 { Ok(()) } else { at(path, Err(io::Error::last_os_error())) }
}

#[cfg(not(target_os = "macos"))]
fn unlock(_: &Path, _: &Metadata) -> io::Result<()> {
    Ok(())
}

/// Whether a link leads out of the copy, where a write would reach the user's files.
pub fn leaves(root: &Path, link: &Path, to: &Path) -> bool {
    let mut inside = link.parent().unwrap_or(root).to_owned();
    for part in to.components() {
        match part {
            Component::ParentDir => _ = inside.pop(),
            Component::CurDir => {}
            part => inside.push(part),
        }
    }
    to.has_root() || to.is_absolute() || !inside.starts_with(root)
}
