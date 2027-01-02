//! What files and folders ask the system: C's streams, as Godot uses them, attributes and links.
use super::settings::{is_absolute, simplify};
use anyhow::Result;
#[cfg(not(any(windows, target_os = "linux")))]
use anyhow::bail;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const FAILED: i64 = 1;
pub const UNAVAILABLE: i64 = 2;
pub const NOT_FOUND: i64 = 7;
pub const CANT_OPEN: i64 = 12;

/// A full path for the system. Windows gets one that it doesn't read again.
pub fn native(path: &str) -> PathBuf {
    if !cfg!(windows) {
        return path.into();
    }
    let path = path.replace('/', "\\");
    match path.starts_with("\\\\") {
        true => path.into(),
        false => format!("\\\\?\\{path}").into(),
    }
}
/// A path from a folder.
pub fn from(folder: &str, path: &str) -> String {
    match is_absolute(path) {
        true => path.into(),
        false => join(folder, path),
    }
}
/// `String::path_join`.
pub fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        return name.into();
    }
    match folder.ends_with('/') || name.starts_with('/') {
        true => format!("{folder}{name}"),
        false => format!("{folder}/{name}"),
    }
}

/// `FileAccessWindows::is_path_invalid`.
pub fn is_reserved(path: &str) -> bool {
    if !cfg!(windows) {
        return false;
    }
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.to_lowercase();
    if name.ends_with(['.', ' ']) {
        return true;
    }
    let name = name.split('.').next().unwrap_or_default();
    let numbered = |name: &str| {
        let number = name
            .strip_prefix("com")
            .or_else(|| name.strip_prefix("lpt"));
        let mut number = number.unwrap_or_default().chars();
        matches!((number.next(), number.next()), (Some(c), None) if "0123456789¹²³".contains(c))
    };
    matches!(name, "con" | "prn" | "aux" | "nul") || numbered(name)
}

/// The path as the file system stores it, when only its case differs.
pub fn stored_as(path: &Path) -> Option<String> {
    let clean = |path: &Path| {
        let path = path.to_string_lossy();
        path.strip_prefix(r"\\?\")
            .unwrap_or(&path)
            .replace('\\', "/")
    };
    let stored = clean(&fs::canonicalize(path).ok()?);
    let asked = clean(path);
    (stored != asked && stored.to_lowercase() == asked.to_lowercase()).then_some(stored)
}

// ---- Streams ----

mod c {
    use std::ffi::{c_int, c_void};
    pub type File = c_void;
    unsafe extern "C" {
        pub fn fclose(file: *mut File) -> c_int;
        pub fn fread(to: *mut u8, size: usize, count: usize, file: *mut File) -> usize;
        pub fn fwrite(from: *const u8, size: usize, count: usize, file: *mut File) -> usize;
        pub fn fflush(file: *mut File) -> c_int;
        pub fn feof(file: *mut File) -> c_int;
        pub fn ferror(file: *mut File) -> c_int;
    }
    #[cfg(windows)]
    unsafe extern "C" {
        pub fn _wfsopen(path: *const u16, mode: *const u16, share: c_int) -> *mut File;
        #[link_name = "_fseeki64"]
        pub fn seek(file: *mut File, offset: i64, from: c_int) -> c_int;
        #[link_name = "_ftelli64"]
        pub fn tell(file: *mut File) -> i64;
        #[link_name = "_fileno"]
        pub fn fileno(file: *mut File) -> c_int;
        pub fn _chsize_s(file: c_int, size: i64) -> c_int;
        pub fn _errno() -> *mut c_int;
    }
    #[cfg(unix)]
    unsafe extern "C" {
        pub fn fopen(path: *const std::ffi::c_char, mode: *const std::ffi::c_char) -> *mut File;
        pub fn fileno(file: *mut File) -> c_int;
        // Linux on x86-64 and macOS have 64-bit offsets.
        #[link_name = "fseeko"]
        pub fn seek(file: *mut File, offset: i64, from: c_int) -> c_int;
        #[link_name = "ftello"]
        pub fn tell(file: *mut File) -> i64;
        pub fn ftruncate(file: c_int, size: i64) -> c_int;
    }
}

/// An open `FILE`.
pub struct Stream(*mut c::File);

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe { c::fclose(self.0) };
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum From {
    Start = 0,
    Here = 1,
    End = 2,
}

impl Stream {
    pub fn open(path: &Path, mode: &str) -> Result<Self, i64> {
        #[cfg(windows)]
        let (file, error) = {
            use std::os::windows::ffi::OsStrExt;
            const SHARED: i32 = 0x40;
            let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let mode: Vec<u16> = mode.encode_utf16().chain([0]).collect();
            unsafe {
                let file = c::_wfsopen(path.as_ptr(), mode.as_ptr(), SHARED);
                (file, *c::_errno())
            }
        };
        #[cfg(unix)]
        let (file, error) = {
            // `e` keeps the file from the programs that the project starts.
            let c_text = |text: &str| std::ffi::CString::new(text).map_err(|_| CANT_OPEN);
            let (path, mode) = (
                c_text(&path.to_string_lossy())?,
                c_text(&format!("{mode}e"))?,
            );
            let file = unsafe { c::fopen(path.as_ptr(), mode.as_ptr()) };
            (file, io::Error::last_os_error().raw_os_error().unwrap_or(0))
        };
        match file.is_null() {
            false => Ok(Self(file)),
            true if error == libc::ENOENT => Err(NOT_FOUND),
            true => Err(CANT_OPEN),
        }
    }
    pub fn read(&self, to: &mut [u8]) -> usize {
        unsafe { c::fread(to.as_mut_ptr(), 1, to.len(), self.0) }
    }
    pub fn write(&self, bytes: &[u8]) -> usize {
        unsafe { c::fwrite(bytes.as_ptr(), 1, bytes.len(), self.0) }
    }
    pub fn flush(&self) {
        unsafe { c::fflush(self.0) };
    }
    pub fn at_end(&self) -> bool {
        unsafe { c::feof(self.0) != 0 }
    }
    pub fn failed(&self) -> bool {
        unsafe { c::ferror(self.0) != 0 }
    }
    /// Tells whether it could.
    pub fn seek(&self, offset: i64, from: From) -> bool {
        unsafe { c::seek(self.0, offset, from as i32) == 0 }
    }
    pub fn tell(&self) -> i64 {
        unsafe { c::tell(self.0) }
    }
    /// Godot's error for it.
    pub fn resize(&self, size: i64) -> i64 {
        #[cfg(windows)]
        {
            const INVALID_PARAMETER: i64 = 31;
            const OUT_OF_MEMORY: i64 = 6;
            // The C library stops the program for a negative size.
            if size < 0 {
                return INVALID_PARAMETER;
            }
            match unsafe { c::_chsize_s(c::fileno(self.0), size) } {
                0 => 0,
                libc::EACCES | libc::EBADF => CANT_OPEN,
                libc::ENOSPC => OUT_OF_MEMORY,
                libc::EINVAL => INVALID_PARAMETER,
                _ => FAILED,
            }
        }
        // Godot compares what ftruncate returns, which is never the error itself.
        #[cfg(unix)]
        {
            i64::from(unsafe { c::ftruncate(c::fileno(self.0), size) } != 0)
        }
    }
}

// ---- Attributes ----

pub fn is_file(path: &Path) -> bool {
    match cfg!(windows) {
        // A link counts as a file even when it leads nowhere.
        true => attributes(path).is_some_and(|a| a & DIRECTORY == 0),
        false => path.is_file(),
    }
}
pub fn is_folder(path: &Path) -> bool {
    match cfg!(windows) {
        true => attributes(path).is_some_and(|a| a & DIRECTORY != 0),
        false => path.is_dir(),
    }
}

pub const READ_ONLY: u32 = 1;
pub const HIDDEN: u32 = 2;
const DIRECTORY: u32 = 0x10;
#[cfg(windows)]
const REPARSE_POINT: u32 = 0x400;

/// Those of Windows, for the link itself.
#[cfg(windows)]
pub fn attributes(path: &Path) -> Option<u32> {
    use std::os::windows::fs::MetadataExt;
    fs::symlink_metadata(path).ok().map(|m| m.file_attributes())
}
#[cfg(not(windows))]
pub fn attributes(_: &Path) -> Option<u32> {
    None
}

pub fn is_link(path: &Path) -> bool {
    #[cfg(windows)]
    return attributes(path).is_some_and(|a| a & REPARSE_POINT != 0);
    #[cfg(not(windows))]
    path.is_symlink()
}

/// When a file was changed and read, in seconds.
pub fn times(path: &Path) -> Option<[i64; 2]> {
    let known = fs::metadata(path).ok()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const EPOCH: u64 = 116_444_736_000_000_000;
        let time = |time: u64| {
            let time = if time == 0 {
                known.creation_time()
            } else {
                time
            };
            time.saturating_sub(EPOCH) as i64 / 10_000_000
        };
        Some([
            time(known.last_write_time()),
            time(known.last_access_time()),
        ])
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some([known.mtime(), known.atime()])
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::{ffi::c_void, os::windows::ffi::OsStrExt, os::windows::io::AsRawHandle};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetFileAttributesW(path: *const u16, attributes: u32) -> i32;
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(path: *const u16) -> u32;
        fn GetVolumeInformationW(
            path: *const u16,
            label: *mut u16,
            label_size: u32,
            serial: *mut u32,
            longest: *mut u32,
            flags: *mut u32,
            system: *mut u16,
            system_size: u32,
        ) -> i32;
        fn GetDiskFreeSpaceExW(path: *const u16, free: *mut u64, a: *mut u64, b: *mut u64) -> i32;
        fn GetFileInformationByHandleEx(
            file: *mut c_void,
            class: i32,
            to: *mut c_void,
            size: u32,
        ) -> i32;
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationFile(
            file: *mut c_void,
            status: *mut [usize; 2],
            to: *mut c_void,
            size: u32,
            class: i32,
        ) -> i32;
    }

    fn wide(path: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        path.as_ref().encode_wide().chain([0]).collect()
    }
    fn narrow(text: &[u16]) -> String {
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        String::from_utf16_lossy(&text[..end])
    }
    /// A file or a folder, only to ask about it.
    fn ask(path: &Path) -> Option<fs::File> {
        use std::os::windows::fs::OpenOptionsExt;
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let mut options = fs::OpenOptions::new();
        let options = options.access_mode(0).custom_flags(BACKUP_SEMANTICS);
        options.open(path).ok()
    }

    pub fn set_attributes(path: &Path, attributes: u32) -> bool {
        unsafe { SetFileAttributesW(wide(path).as_ptr(), attributes) != 0 }
    }
    /// The letters of the drives, with what each is named.
    pub fn drives() -> Result<Vec<(String, String)>> {
        const REMOTE: u32 = 4;
        let mask = unsafe { GetLogicalDrives() };
        let there = (b'A'..=b'Z').filter(|letter| mask >> (letter - b'A') & 1 != 0);
        Ok(there
            .map(|letter| {
                let drive = format!("{}:", char::from(letter));
                let root = format!("{drive}\\");
                let label = match unsafe { GetDriveTypeW(wide(&root).as_ptr()) } {
                    REMOTE => "<network>".into(),
                    _ => volume(&root).map_or_else(String::new, |(label, _)| label),
                };
                (drive, label)
            })
            .collect())
    }
    /// The name of a drive, and its file system.
    fn volume(root: &str) -> Option<(String, String)> {
        let (mut label, mut system) = ([0u16; 261], [0u16; 261]);
        let none = std::ptr::null_mut;
        let found = unsafe {
            GetVolumeInformationW(
                wide(root).as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                none(),
                none(),
                none(),
                system.as_mut_ptr(),
                system.len() as u32,
            )
        };
        (found != 0).then(|| (narrow(&label), narrow(&system)))
    }
    pub fn space_left(folder: &str) -> Result<i64> {
        let folder = format!("{}/", folder.trim_end_matches('/'));
        let (mut free, none) = (0, std::ptr::null_mut);
        let path = wide(native(&folder));
        let found = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, none(), none()) };
        Ok(if found != 0 { free as i64 } else { 0 })
    }
    pub fn file_system(folder: &str) -> Result<String> {
        if folder.starts_with("//") {
            return Ok("Network Share".into());
        }
        let drive = folder.split(':').next().unwrap_or_default();
        let found = volume(&format!("{drive}:\\"));
        let found = found.ok_or_else(|| anyhow::anyhow!("the drive of {folder} gives no name"))?;
        Ok(found.1.to_uppercase())
    }
    pub fn is_case_sensitive(path: &Path) -> Result<bool> {
        const CASE_SENSITIVE_INFORMATION: i32 = 71;
        let Some(file) = ask(path) else {
            return Ok(false);
        };
        let (mut status, mut flags) = ([0; 2], 0u32);
        let to = (&raw mut flags).cast();
        let found = unsafe {
            NtQueryInformationFile(
                file.as_raw_handle(),
                &mut status,
                to,
                4,
                CASE_SENSITIVE_INFORMATION,
            )
        };
        Ok(found >= 0 && flags & 1 != 0)
    }
    /// What makes a file itself.
    pub fn identity(path: &Path) -> Option<[u64; 3]> {
        const FILE_ID: i32 = 0x12;
        let file = ask(path)?;
        let mut id = [0u64; 3];
        let to = (&raw mut id).cast();
        let found = unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FILE_ID, to, 24) };
        (found != 0).then_some(id)
    }

    /// The name of a stream of a file, where Windows keeps an extended attribute.
    fn stream(path: &Path, name: &str) -> PathBuf {
        let mut path = path.as_os_str().to_owned();
        path.push(format!(":{name}"));
        path.into()
    }
    pub fn extended(path: &Path, name: &str) -> Result<Option<Vec<u8>>> {
        Ok(fs::read(stream(path, name)).ok())
    }
    pub fn set_extended(path: &Path, name: &str, value: &[u8]) -> Result<bool> {
        Ok(fs::write(stream(path, name), value).is_ok())
    }
    pub fn remove_extended(path: &Path, name: &str) -> Result<bool> {
        Ok(fs::remove_file(stream(path, name)).is_ok())
    }
    pub fn all_extended(path: &Path) -> Result<Vec<String>> {
        const STREAMS: i32 = 7;
        // Godot doesn't open folders for this.
        let Some(file) = ask(path).filter(|_| !path.is_dir()) else {
            return Ok(vec![]);
        };
        let mut block = vec![0u64; 8192];
        let (to, size) = (block.as_mut_ptr().cast(), 65536);
        if unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), STREAMS, to, size) } == 0 {
            return Ok(vec![]);
        }
        let bytes: Vec<u8> = block.iter().flat_map(|n| n.to_le_bytes()).collect();
        let int = |at: usize| {
            let found = bytes[at..].first_chunk().copied().unwrap_or_default();
            u32::from_le_bytes(found) as usize
        };
        let (mut at, mut found) = (0, vec![]);
        loop {
            let name = &bytes[at + 24..at + 24 + int(at + 4)];
            let units = name.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c));
            let name = String::from_utf16_lossy(&units.collect::<Vec<_>>());
            if let Some(name) = name.strip_suffix(":$DATA") {
                let name = name.strip_prefix(':').unwrap_or(name);
                if !name.is_empty() {
                    found.push(name.to_owned());
                }
            }
            match int(at) {
                0 => return Ok(found),
                next => at += next,
            }
        }
    }

    pub fn permissions(_: &Path) -> Option<i64> {
        Some(0)
    }
    pub fn set_permissions(_: &Path, _: i64) -> i64 {
        UNAVAILABLE
    }
    /// Where a link leads, or the path itself.
    pub fn read_link(path: &Path) -> String {
        let found = fs::canonicalize(path);
        let (path, is_there) = match &found {
            Ok(found) => (found.as_path(), true),
            Err(_) => (path, false),
        };
        let path = path.to_string_lossy();
        match is_there {
            true => path
                .strip_prefix(r"\\?\")
                .unwrap_or(&path)
                .replace('\\', "/"),
            false => path.into(),
        }
    }
    pub fn link(source: &Path, target: &Path) -> bool {
        // Nothing has every attribute, for Godot.
        let is_folder = attributes(source).is_none_or(|a| a & DIRECTORY != 0);
        let made = match is_folder {
            true => std::os::windows::fs::symlink_dir(source, target),
            false => std::os::windows::fs::symlink_file(source, target),
        };
        made.is_ok()
    }
    /// What a folder holds, in the order the system gives.
    pub fn list(folder: &Path) -> Option<Vec<Entry>> {
        use std::os::windows::fs::MetadataExt;
        let entry = |name: String, attributes: u32| Entry {
            name,
            is_folder: attributes & DIRECTORY != 0,
            is_hidden: attributes & HIDDEN != 0,
        };
        let mut found = vec![];
        // The root of a drive has neither.
        if let Some(parent) = folder.parent() {
            found.push(entry(".".into(), attributes(folder).unwrap_or(DIRECTORY)));
            found.push(entry("..".into(), attributes(parent).unwrap_or(DIRECTORY)));
        }
        for item in fs::read_dir(folder).ok()?.flatten() {
            let attributes = item.metadata().map_or(0, |m| m.file_attributes());
            found.push(entry(item.file_name().to_string_lossy().into(), attributes));
        }
        Some(found)
    }
}
#[cfg(windows)]
pub use win::*;

#[cfg(unix)]
mod unix {
    use super::*;
    use std::{
        ffi::{CStr, CString},
        os::unix::{ffi::OsStrExt, fs::MetadataExt, fs::PermissionsExt},
    };

    fn c_path(path: &Path) -> CString {
        // A path with a zero leads nowhere.
        CString::new(path.as_os_str().as_bytes()).unwrap_or_default()
    }

    pub fn set_attributes(_: &Path, _: u32) -> bool {
        false
    }
    pub fn drives() -> Result<Vec<(String, String)>> {
        anyhow::bail!("the drives of DirAccess are only supported on Windows")
    }
    pub fn identity(path: &Path) -> Option<[u64; 3]> {
        let known = fs::metadata(path).ok()?;
        Some([known.dev(), known.ino(), 0])
    }
    pub fn permissions(path: &Path) -> Option<i64> {
        let known = fs::metadata(path).ok()?;
        Some((known.mode() & 0xfff).into())
    }
    pub fn set_permissions(path: &Path, mode: i64) -> i64 {
        let mode = fs::Permissions::from_mode(mode as u32);
        i64::from(fs::set_permissions(path, mode).is_err())
    }
    pub fn read_link(path: &Path) -> String {
        fs::read_link(path).map_or_else(|_| String::new(), |p| p.to_string_lossy().into())
    }
    pub fn link(source: &Path, target: &Path) -> bool {
        std::os::unix::fs::symlink(source, target).is_ok()
    }
    pub fn list(folder: &Path) -> Option<Vec<Entry>> {
        let mut found = vec![];
        unsafe {
            let stream = libc::opendir(c_path(folder).as_ptr());
            if stream.is_null() {
                return None;
            }
            while let Some(entry) = libc::readdir(stream).as_ref() {
                let name = CStr::from_ptr(entry.d_name.as_ptr()).to_string_lossy();
                found.push(Entry {
                    is_folder: match entry.d_type {
                        libc::DT_UNKNOWN | libc::DT_LNK => folder.join(&*name).is_dir(),
                        kind => kind == libc::DT_DIR,
                    },
                    is_hidden: name.starts_with('.') && name != "." && name != "..",
                    name: name.into(),
                });
            }
            libc::closedir(stream);
        }
        Some(found)
    }

    #[cfg(not(target_os = "linux"))]
    mod system {
        use super::*;
        const WHY: &str = "this method of files and folders is only supported on Windows and Linux";
        pub fn space_left(_: &str) -> Result<i64> {
            bail!(WHY)
        }
        pub fn file_system(_: &str) -> Result<String> {
            bail!(WHY)
        }
        pub fn is_case_sensitive(_: &Path) -> Result<bool> {
            bail!(WHY)
        }
        pub fn extended(_: &Path, _: &str) -> Result<Option<Vec<u8>>> {
            bail!(WHY)
        }
        pub fn set_extended(_: &Path, _: &str, _: &[u8]) -> Result<bool> {
            bail!(WHY)
        }
        pub fn remove_extended(_: &Path, _: &str) -> Result<bool> {
            bail!(WHY)
        }
        pub fn all_extended(_: &Path) -> Result<Vec<String>> {
            bail!(WHY)
        }
    }
    #[cfg(target_os = "linux")]
    mod system {
        use super::*;
        pub fn space_left(folder: &str) -> Result<i64> {
            unsafe {
                let mut found: libc::statvfs = std::mem::zeroed();
                Ok(
                    match libc::statvfs(c_path(folder.as_ref()).as_ptr(), &mut found) {
                        0 => (found.f_bavail * found.f_frsize) as i64,
                        _ => 0,
                    },
                )
            }
        }
        pub fn file_system(folder: &str) -> Result<String> {
            let kind = unsafe {
                let mut found: libc::statfs = std::mem::zeroed();
                match libc::statfs(c_path(folder.as_ref()).as_ptr(), &mut found) {
                    0 => found.f_type as u32,
                    _ => return Ok(String::new()),
                }
            };
            Ok(match kind {
                0x858458f6 => "RAMFS",
                0x01021994 => "TMPFS",
                0x73717368 => "SQUASHFS",
                0x0000ef53 => "EXTFS",
                0x9123683e => "BTRFS",
                0xf2f52010 => "F2FS",
                0x58465342 => "XFS",
                0x794c7630 => "OVERLAYFS",
                0x65735546 => "FUSE",
                0x00004d44 => "FAT32",
                0x2011bab0 => "EXFAT",
                0x00006969 => "NFS",
                0xff534d42 => "CIFS",
                _ => anyhow::bail!("the file system {kind:#x} is unsupported"),
            }
            .into())
        }
        pub fn is_case_sensitive(path: &Path) -> Result<bool> {
            const GET_FLAGS: libc::c_ulong = 0x8008_6601;
            const CASEFOLD: libc::c_long = 0x4000_0000;
            let Ok(file) = fs::File::open(path) else {
                return Ok(true);
            };
            let mut flags: libc::c_long = 0;
            let file = std::os::fd::AsRawFd::as_raw_fd(&file);
            let found = unsafe { libc::ioctl(file, GET_FLAGS as _, &mut flags) };
            Ok(found < 0 || flags & CASEFOLD == 0)
        }
        fn attribute(name: &str) -> CString {
            CString::new(format!("user.{name}")).unwrap_or_default()
        }
        pub fn extended(path: &Path, name: &str) -> Result<Option<Vec<u8>>> {
            let (path, name) = (c_path(path), attribute(name));
            let read = |to: *mut u8, size| unsafe {
                libc::getxattr(path.as_ptr(), name.as_ptr(), to.cast(), size)
            };
            let size = read(std::ptr::null_mut(), 0);
            if size <= 0 {
                return Ok(None);
            }
            let mut found = vec![0; size as usize];
            let read = read(found.as_mut_ptr(), found.len());
            anyhow::ensure!(
                read == size,
                "an extended attribute changed while it was read"
            );
            Ok(Some(found))
        }
        pub fn set_extended(path: &Path, name: &str, value: &[u8]) -> Result<bool> {
            let (path, name) = (c_path(path), attribute(name));
            let from = value.as_ptr().cast();
            let set = unsafe { libc::setxattr(path.as_ptr(), name.as_ptr(), from, value.len(), 0) };
            Ok(set == 0)
        }
        pub fn remove_extended(path: &Path, name: &str) -> Result<bool> {
            let (path, name) = (c_path(path), attribute(name));
            Ok(unsafe { libc::removexattr(path.as_ptr(), name.as_ptr()) } == 0)
        }
        pub fn all_extended(path: &Path) -> Result<Vec<String>> {
            let path = c_path(path);
            let mut names = vec![0u8; 65536];
            let to = names.as_mut_ptr().cast();
            let size = unsafe { libc::listxattr(path.as_ptr(), to, names.len()) };
            if size < 0 {
                // Godot makes room for that many bytes.
                let code = "Condition \"p_size < 0\" is true. Returning: ERR_INVALID_PARAMETER";
                super::super::super::faults::report(code, "");
            }
            let names = names[..size.max(0) as usize].split(|b| *b == 0);
            let names = names.map(|name| String::from_utf8_lossy(name).into_owned());
            Ok(names
                .filter_map(|name| name.strip_prefix("user.").map(str::to_owned))
                .collect())
        }
    }
    pub use system::*;
}
#[cfg(unix)]
pub use unix::*;

/// What a folder holds.
#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub is_folder: bool,
    pub is_hidden: bool,
}

// ---- Folders ----

/// Godot's error for making a folder.
pub fn make_folder(path: &Path) -> i64 {
    const CANT_CREATE: i64 = 20;
    const ALREADY_EXISTS: i64 = 32;
    match fs::create_dir(path) {
        Ok(()) => 0,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => ALREADY_EXISTS,
        Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied => ALREADY_EXISTS,
        Err(_) => CANT_CREATE,
    }
}
/// Removes a file, a link or an empty folder. Tells whether it could.
pub fn remove(path: &Path) -> bool {
    let Ok(known) = fs::symlink_metadata(path) else {
        return false;
    };
    let is_folder = match attributes(path) {
        Some(attributes) => attributes & DIRECTORY != 0,
        None => known.is_dir(),
    };
    let removed = match is_folder {
        true => fs::remove_dir(path),
        // Rust removes a read-only file of Windows, and Godot doesn't.
        false if attributes(path).is_some_and(|a| a & READ_ONLY != 0) => return false,
        false => fs::remove_file(path),
    };
    removed.is_ok()
}
/// Moves a file or a folder. Tells whether it could.
pub fn rename(from: &Path, to: &Path) -> bool {
    #[cfg(windows)]
    {
        let same = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
        if !same {
            if is_file(to) && !remove(to) {
                return false;
            }
            // Windows doesn't replace a folder, and Rust would.
            if attributes(to).is_some() {
                return false;
            }
        }
    }
    match fs::rename(from, to) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices && from.is_file() => {
            fs::copy(from, to).is_ok() && remove(from)
        }
        Err(_) => false,
    }
}

/// A path from a folder, without its turns.
pub fn full(folder: &str, path: &str) -> String {
    simplify(&from(folder, path))
}
