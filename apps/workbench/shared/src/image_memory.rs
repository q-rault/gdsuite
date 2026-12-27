//! Images that Godot and the editor share where there is no IOSurface: plain
//! shared memory. Godot reads its picture back from the graphics card, and the
//! editor uploads it again.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};

pub type Surface = Memory;
/// A counted reference to an image.
pub type SharedImage = Arc<Memory>;

/// The width and the height, before the pixels.
const HEADER: usize = 16;

/// Packed RGBA8 rows, after the size.
pub struct Memory {
    base: *mut u8,
    width: usize,
    height: usize,
    _mapping: system::Mapping,
}

// SAFETY: like an IOSurface, one process writes a slot while the other shows another
// one. The mapping lives as long as this.
unsafe impl Send for Memory {}
unsafe impl Sync for Memory {}

impl Memory {
    fn pixels(&self) -> *mut u8 {
        // SAFETY: every mapping is longer than its header.
        unsafe { self.base.add(HEADER) }
    }
}

/// The images this process opened: their names may be gone since.
static OPENED: Mutex<Vec<(u32, Weak<Memory>)>> = Mutex::new(Vec::new());

fn new_id() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.subsec_nanos());
    let id = std::process::id().wrapping_mul(0x9E37_79B1)
        ^ time
        ^ NEXT
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_mul(0x85EB_CA6B);
    id.max(1)
}

/// An RGBA image that the other processes of this user can open by ID.
pub fn create_surface(width: u32, height: u32) -> (SharedImage, u32) {
    let (width, height) = (width as usize, height as usize);
    let (id, (mapping, base)) = (0..16)
        .map(|_| new_id())
        .find_map(|id| {
            Some((
                id,
                system::Mapping::create(id, HEADER + width * height * 4)?,
            ))
        })
        .expect("the shared image was not created");
    // SAFETY: the header is part of the mapping, which is aligned to a page.
    unsafe {
        base.cast::<u32>().write(width as u32);
        base.cast::<u32>().add(1).write(height as u32);
    }
    let memory = Memory {
        base,
        width,
        height,
        _mapping: mapping,
    };
    (Arc::new(memory), id)
}

pub fn open_surface(id: u32) -> Option<SharedImage> {
    let mut opened = OPENED.lock().unwrap();
    opened.retain(|(_, memory)| memory.strong_count() > 0);
    if let Some(memory) = opened
        .iter()
        .find(|(other, _)| *other == id)
        .and_then(|(_, memory)| memory.upgrade())
    {
        return Some(memory);
    }
    let (mapping, base, length) = system::Mapping::open(id)?;
    // SAFETY: a mapping has at least one page, which holds the header.
    let (width, height) = unsafe {
        (
            base.cast::<u32>().read() as usize,
            base.cast::<u32>().add(1).read() as usize,
        )
    };
    if HEADER + width * height * 4 > length {
        return None;
    }
    let memory = Arc::new(Memory {
        base,
        width,
        height,
        _mapping: mapping,
    });
    opened.push((id, Arc::downgrade(&memory)));
    Some(memory)
}

pub fn image_size(surface: &Memory) -> (usize, usize) {
    (surface.width, surface.height)
}

/// One pixel as RGBA. Proves what a finished image contains.
pub fn read_pixel(surface: &Memory, x: u32, y: u32) -> [u8; 4] {
    let (x, y) = (x as usize, y as usize);
    assert!(x < surface.width && y < surface.height);
    // SAFETY: the pixel is inside, checked above.
    unsafe {
        surface
            .pixels()
            .add((y * surface.width + x) * 4)
            .cast::<[u8; 4]>()
            .read()
    }
}

/// The whole image as packed RGBA8 rows.
pub fn read_rgba(surface: &Memory) -> Vec<u8> {
    // SAFETY: the mapping holds this many bytes, checked when it was opened.
    unsafe {
        std::slice::from_raw_parts(surface.pixels(), surface.width * surface.height * 4).to_vec()
    }
}

/// Writes a rectangle of packed RGBA8 rows into a shared image.
pub fn write_rgba(surface: &Memory, at: (usize, usize), size: (usize, usize), data: &[u8]) -> bool {
    let row_bytes = size.0 * 4;
    if row_bytes == 0
        || data.len() < row_bytes * size.1
        || at.0 + size.0 > surface.width
        || at.1 + size.1 > surface.height
    {
        return false;
    }
    for (row, pixels) in data.chunks_exact(row_bytes).take(size.1).enumerate() {
        // SAFETY: the rectangle is inside the image, checked above.
        unsafe {
            let dest = surface
                .pixels()
                .add(((at.1 + row) * surface.width + at.0) * 4);
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), dest, row_bytes);
        }
    }
    true
}

#[cfg(unix)]
mod system {
    use std::ffi::CString;
    use std::fs::File;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::sync::Once;

    /// Where `shm_open` keeps the names on Linux.
    pub const NAMES: &str = "/dev/shm";
    pub const PREFIX: &str = "gdsuite-workbench-";

    pub struct Mapping {
        base: *mut u8,
        length: usize,
        /// Whoever opens the image removes its name, so a crash leaves nothing.
        name: CString,
        /// Locked by the process that made the image, for as long as it runs: see `sweep`.
        _made: Option<File>,
    }

    /// Removes the images that nobody opened before the process that made them was killed.
    pub fn sweep() {
        for entry in std::fs::read_dir(NAMES).into_iter().flatten().flatten() {
            if !entry.file_name().to_string_lossy().starts_with(PREFIX) {
                continue;
            }
            // Empty: it is being made, and has no lock yet.
            if let Ok(file) = File::open(entry.path())
                && file.metadata().is_ok_and(|data| data.len() > 0)
                && file.try_lock().is_ok()
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    fn name(id: u32) -> CString {
        CString::new(format!("/{PREFIX}{id:08x}")).expect("no zero in it")
    }

    fn map(file: &File, length: usize) -> Option<*mut u8> {
        // SAFETY: a new mapping of an open file, as long as this one.
        let base = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                length,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        (base != libc::MAP_FAILED).then_some(base.cast())
    }

    impl Mapping {
        pub fn create(id: u32, length: usize) -> Option<(Self, *mut u8)> {
            static SWEPT: Once = Once::new();
            SWEPT.call_once(sweep);
            let name = name(id);
            // SAFETY: the name ends with a zero. Only this user can open the image.
            let file = unsafe {
                libc::shm_open(
                    name.as_ptr(),
                    libc::O_CREAT | libc::O_EXCL | libc::O_RDWR,
                    0o600,
                )
            };
            if file < 0 {
                return None;
            }
            // SAFETY: `shm_open` just gave this descriptor.
            let file = unsafe { File::from_raw_fd(file) };
            let _ = file.lock_shared();
            let sized = file.set_len(length as u64).is_ok();
            let base = sized.then(|| map(&file, length)).flatten();
            let Some(base) = base else {
                // SAFETY: the name ends with a zero.
                unsafe { libc::shm_unlink(name.as_ptr()) };
                return None;
            };
            Some((Self { base, length, name, _made: Some(file) }, base))
        }

        pub fn open(id: u32) -> Option<(Self, *mut u8, usize)> {
            let name = name(id);
            // SAFETY: the name ends with a zero.
            let file = unsafe { libc::shm_open(name.as_ptr(), libc::O_RDWR, 0) };
            if file < 0 {
                return None;
            }
            // SAFETY: `shm_open` just gave this descriptor.
            let file = unsafe { File::from_raw_fd(file) };
            let length = file.metadata().ok()?.len() as usize;
            let base = map(&file, length)?;
            // SAFETY: the name ends with a zero.
            unsafe { libc::shm_unlink(name.as_ptr()) };
            Some((Self { base, length, name, _made: None }, base, length))
        }
    }

    impl Drop for Mapping {
        fn drop(&mut self) {
            // SAFETY: made by `map`, with this length. The name may be gone already.
            unsafe {
                libc::munmap(self.base.cast(), self.length);
                libc::shm_unlink(self.name.as_ptr());
            }
        }
    }
}

#[cfg(windows)]
mod system {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_BASIC_INFORMATION,
        MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE,
        UnmapViewOfFile, VirtualQuery,
    };

    /// Windows drops the image with its last handle, also after a crash.
    pub struct Mapping {
        handle: HANDLE,
        view: MEMORY_MAPPED_VIEW_ADDRESS,
    }

    fn name(id: u32) -> Vec<u16> {
        format!("Local\\gdsuite-workbench-{id:08x}\0")
            .encode_utf16()
            .collect()
    }

    fn map(handle: HANDLE) -> Option<(Mapping, *mut u8)> {
        // SAFETY: the whole of a mapping that is open.
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, 0) };
        if view.Value.is_null() {
            // SAFETY: open, and not used after this.
            unsafe { CloseHandle(handle) };
            return None;
        }
        Some((Mapping { handle, view }, view.Value.cast()))
    }

    impl Mapping {
        pub fn create(id: u32, length: usize) -> Option<(Self, *mut u8)> {
            // SAFETY: the name ends with a zero.
            unsafe {
                let handle = CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    (length as u64 >> 32) as u32,
                    length as u32,
                    name(id).as_ptr(),
                );
                if handle.is_null() {
                    return None;
                }
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    CloseHandle(handle);
                    return None;
                }
                map(handle)
            }
        }

        pub fn open(id: u32) -> Option<(Self, *mut u8, usize)> {
            // SAFETY: the name ends with a zero.
            let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, name(id).as_ptr()) };
            if handle.is_null() {
                return None;
            }
            let (mapping, base) = map(handle)?;
            let mut info = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: only reads what Windows knows of this view.
            let known = unsafe { VirtualQuery(base.cast(), &mut info, size_of_val(&info)) };
            (known > 0).then_some((mapping, base, info.RegionSize))
        }
    }

    impl Drop for Mapping {
        fn drop(&mut self) {
            // SAFETY: both made by `map`.
            unsafe {
                UnmapViewOfFile(self.view);
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_shared_by_its_id() {
        let (image, id) = create_surface(5, 4);
        let other = open_surface(id).expect("the same image");
        assert_eq!(image_size(&other), (5, 4));
        assert!(write_rgba(&image, (3, 2), (2, 2), &[7; 16]));
        assert_eq!(read_pixel(&other, 4, 3), [7; 4]);
        assert_eq!(read_pixel(&other, 2, 2), [0; 4]);
        assert_eq!(
            read_rgba(&other).iter().filter(|byte| **byte == 7).count(),
            16
        );
        assert!(!write_rgba(&image, (4, 2), (2, 2), &[7; 16]), "outside");
        // It stays open here once its name is gone.
        assert!(Arc::ptr_eq(&other, &open_surface(id).unwrap()));
        drop((image, other));
        assert!(open_surface(id).is_none());
    }

    // Windows leaves nothing: see its `Mapping`.
    #[cfg(unix)]
    #[test]
    fn what_a_killed_process_left_is_removed() {
        let left = std::path::Path::new(system::NAMES).join(format!("{}test-{}", system::PREFIX, std::process::id()));
        std::fs::write(&left, [1]).unwrap();
        let (_image, id) = create_surface(5, 4);
        system::sweep();
        assert!(!left.exists());
        assert!(open_surface(id).is_some(), "its maker still runs");
    }
}
