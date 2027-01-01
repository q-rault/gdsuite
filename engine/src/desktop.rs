//! Desktop host for the 320 × 180 software framebuffer. It asks for a frame
//! about 60 times a second, and one for every arrow key.

/// The pixels and the WAV file to play, or nothing once the project ends.
pub type Frame = Option<(Vec<u32>, Option<Vec<u8>>)>;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub use crate::sdl::play;

#[cfg(not(any(windows, all(target_os = "linux", target_arch = "x86_64"))))]
pub fn play(_: impl FnMut(&str) -> anyhow::Result<Frame>) -> anyhow::Result<()> {
    anyhow::bail!("desktop play requires Windows or x86-64 Linux")
}

#[cfg(windows)]
pub use windows::play;

#[cfg(windows)]
mod windows {
    use anyhow::{Result, ensure};
    use std::{ffi::c_void, io, mem, ptr};

    const WIDTH: i32 = 320;
    const HEIGHT: i32 = 180;
    const SCALE: i32 = 3;
    const WM_PAINT: u32 = 0xf;
    const WM_CLOSE: u32 = 0x10;
    const WM_KEYDOWN: u32 = 0x100;
    const WM_TIMER: u32 = 0x113;
    const EXIT: u32 = 0x8000; // WM_APP
    const ESCAPE: usize = 0x1b;

    fn action(key: usize) -> Option<&'static str> {
        match key {
            0x25 => Some("ui_left"),
            0x26 => Some("ui_up"),
            0x27 => Some("ui_right"),
            0x28 => Some("ui_down"),
            _ => None,
        }
    }

    fn check((pixels, sound): (Vec<u32>, Option<Vec<u8>>)) -> Result<Vec<u32>> {
        ensure!(
            pixels.len() == (WIDTH * HEIGHT) as usize,
            "expected a 320x180 frame"
        );
        if let Some(wav) = sound {
            // SND_MEMORY | SND_NODEFAULT. Synchronous playback keeps the
            // project-owned PCM buffer alive for the entire call.
            ensure!(
                unsafe { PlaySoundW(wav.as_ptr().cast(), ptr::null_mut(), 6) } != 0,
                "audio playback failed"
            );
        }
        Ok(pixels)
    }

    pub fn play(mut step: impl FnMut(&str) -> Result<super::Frame>) -> Result<()> {
        let Some(first) = step("start")? else {
            return Ok(());
        };
        let mut pixels = check(first)?;
        let window = Window::open()?;
        // SAFETY: this thread owns the window until the guard drops. All input
        // and game code runs outside the Win32 callback, including on errors.
        unsafe {
            ShowWindow(window.handle, 5); // SW_SHOW
            InvalidateRect(window.handle, ptr::null(), 0);
            ensure!(
                SetTimer(window.handle, 1, 16, ptr::null()) != 0,
                "the frame timer failed"
            );
            let mut msg: Message = mem::zeroed();
            loop {
                match GetMessageW(&mut msg, window.handle, 0, 0) {
                    -1 => return Err(io::Error::last_os_error().into()),
                    0 => return Ok(()),
                    _ => {}
                }
                let event = match msg.id {
                    WM_TIMER => Some("frame"),
                    EXIT => return Ok(()),
                    WM_KEYDOWN if msg.wparam == ESCAPE => return Ok(()),
                    WM_KEYDOWN if msg.lparam & (1 << 30) == 0 => action(msg.wparam),
                    WM_KEYDOWN => None,
                    WM_PAINT => {
                        window.paint(&pixels)?;
                        None
                    }
                    _ => {
                        DispatchMessageW(&msg);
                        None
                    }
                };
                let Some(event) = event else {
                    continue;
                };
                let Some(next) = step(event)? else {
                    return Ok(());
                };
                let next = check(next)?;
                if next != pixels {
                    pixels = next;
                    InvalidateRect(window.handle, ptr::null(), 0);
                }
            }
        }
    }

    unsafe extern "system" fn procedure(hwnd: Handle, id: u32, w: usize, l: isize) -> isize {
        // Defer destruction to the owner even when Close arrives synchronously
        // inside a system menu or the title bar's modal loop.
        unsafe {
            if id == WM_CLOSE {
                PostMessageW(hwnd, EXIT, 0, 0);
                return 0;
            }
            DefWindowProcW(hwnd, id, w, l)
        }
    }

    struct Window {
        handle: Handle,
        instance: Handle,
        name: Vec<u16>,
    }

    impl Window {
        fn open() -> Result<Self> {
            // Caption, system menu and minimize button, with a fixed client size.
            const STYLE: u32 = 0x00ca0000;
            let mut rect = Rect {
                left: 0,
                top: 0,
                right: WIDTH * SCALE,
                bottom: HEIGHT * SCALE,
            };
            let name: Vec<u16> = "GDSuite Engine\0".encode_utf16().collect();
            // SAFETY: the class name is NUL terminated and retained until
            // unregistration. No Rust state is passed to the window procedure.
            unsafe {
                if AdjustWindowRect(&mut rect, STYLE, 0) == 0 {
                    return Err(io::Error::last_os_error().into());
                }
                let instance = GetModuleHandleW(ptr::null());
                let class = WindowClass {
                    style: 0,
                    procedure,
                    class_extra: 0,
                    window_extra: 0,
                    instance,
                    icon: ptr::null_mut(),
                    cursor: LoadCursorW(ptr::null_mut(), 32512 as *const u16), // IDC_ARROW
                    background: ptr::null_mut(),
                    menu: ptr::null(),
                    name: name.as_ptr(),
                };
                if RegisterClassW(&class) == 0 {
                    return Err(io::Error::last_os_error().into());
                }
                let mut window = Self {
                    handle: ptr::null_mut(),
                    instance,
                    name,
                };
                window.handle = CreateWindowExW(
                    0,
                    window.name.as_ptr(),
                    window.name.as_ptr(),
                    STYLE,
                    i32::MIN,
                    i32::MIN,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    instance,
                    ptr::null_mut(),
                );
                if window.handle.is_null() {
                    return Err(io::Error::last_os_error().into());
                }
                Ok(window)
            }
        }

        fn paint(&self, pixels: &[u32]) -> Result<()> {
            assert_eq!(pixels.len(), (WIDTH * HEIGHT) as usize);
            // A negative height selects top-down rows. BI_RGB reads little-endian
            // 0x00RRGGBB directly, without a palette or a channel conversion.
            let header = BitmapHeader {
                size: mem::size_of::<BitmapHeader>() as u32,
                width: WIDTH,
                height: -HEIGHT,
                planes: 1,
                bits: 32,
                compression: 0,
                image_size: 0,
                x_resolution: 0,
                y_resolution: 0,
                colors: 0,
                important: 0,
            };
            // SAFETY: the checked slice covers the complete source rectangle.
            // The DC is borrowed only between BeginPaint and EndPaint.
            unsafe {
                let mut paint: Paint = mem::zeroed();
                let dc = BeginPaint(self.handle, &mut paint);
                ensure!(!dc.is_null(), "BeginPaint failed");
                SetStretchBltMode(dc, 3); // COLORONCOLOR (nearest neighbor)
                let rows = StretchDIBits(
                    dc,
                    0,
                    0,
                    WIDTH * SCALE,
                    HEIGHT * SCALE,
                    0,
                    0,
                    WIDTH,
                    HEIGHT,
                    pixels.as_ptr().cast(),
                    &header,
                    0,
                    0x00cc0020,
                ); // SRCCOPY
                EndPaint(self.handle, &paint);
                ensure!(rows != -1, "StretchDIBits failed");
            }
            Ok(())
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: only constructed after registration, on the owning thread.
            unsafe {
                if !self.handle.is_null() {
                    DestroyWindow(self.handle);
                }
                UnregisterClassW(self.name.as_ptr(), self.instance);
            }
        }
    }

    type Handle = *mut c_void;

    #[repr(C)]
    struct WindowClass {
        style: u32,
        procedure: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
        class_extra: i32,
        window_extra: i32,
        instance: Handle,
        icon: Handle,
        cursor: Handle,
        background: Handle,
        menu: *const u16,
        name: *const u16,
    }

    #[repr(C)]
    struct Message {
        hwnd: Handle,
        id: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        point: [i32; 2],
        private: u32,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct Paint {
        dc: Handle,
        erase: i32,
        rect: Rect,
        restore: i32,
        update: i32,
        reserved: [u8; 32],
    }

    #[repr(C)]
    struct BitmapHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bits: u16,
        compression: u32,
        image_size: u32,
        x_resolution: i32,
        y_resolution: i32,
        colors: u32,
        important: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Handle;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(class: *const WindowClass) -> u16;
        fn UnregisterClassW(name: *const u16, instance: Handle) -> i32;
        fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
        fn AdjustWindowRect(rect: *mut Rect, style: u32, menu: i32) -> i32;
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: Handle,
            menu: Handle,
            instance: Handle,
            param: Handle,
        ) -> Handle;
        fn SetTimer(hwnd: Handle, id: usize, milliseconds: u32, callback: *const c_void) -> usize;
        fn ShowWindow(hwnd: Handle, command: i32) -> i32;
        fn DestroyWindow(hwnd: Handle) -> i32;
        fn DefWindowProcW(hwnd: Handle, id: u32, w: usize, l: isize) -> isize;
        fn PostMessageW(hwnd: Handle, id: u32, w: usize, l: isize) -> i32;
        fn GetMessageW(msg: *mut Message, hwnd: Handle, min: u32, max: u32) -> i32;
        fn DispatchMessageW(msg: *const Message) -> isize;
        fn InvalidateRect(hwnd: Handle, rect: *const Rect, erase: i32) -> i32;
        fn BeginPaint(hwnd: Handle, paint: *mut Paint) -> Handle;
        fn EndPaint(hwnd: Handle, paint: *const Paint) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn SetStretchBltMode(dc: Handle, mode: i32) -> i32;
        fn StretchDIBits(
            dc: Handle,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            sx: i32,
            sy: i32,
            sw: i32,
            sh: i32,
            bits: *const c_void,
            info: *const BitmapHeader,
            usage: u32,
            operation: u32,
        ) -> i32;
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(sound: *const u16, module: Handle, flags: u32) -> i32;
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn click_has_a_complete_pcm_payload() {
            let click =
                crate::canvas::wave(include_str!("../conformance/relay/click.tres")).unwrap();
            let field = |i| u32::from_le_bytes(click[i..i + 4].try_into().unwrap()) as usize;
            assert_eq!(field(4) + 8, click.len());
            assert_eq!(&click[36..40], b"data");
            assert_eq!(field(40) + 44, click.len());
            assert_eq!(field(40) * 1000 / field(28), 50);
            assert!(click[44..].iter().any(|&sample| sample != 128));
            assert_eq!(click.last(), Some(&128));
        }

        #[test]
        fn arrow_keys_use_godot_actions() {
            assert_eq!(
                [0x25, 0x26, 0x27, 0x28].map(action),
                [
                    Some("ui_left"),
                    Some("ui_up"),
                    Some("ui_right"),
                    Some("ui_down")
                ]
            );
            assert_eq!(action(ESCAPE), None);
        }

        #[test]
        fn malformed_start_frame_fails_before_opening_a_window() {
            let mut calls = Vec::new();
            let result = play(&[], |name| {
                calls.push(name.to_owned());
                Ok((vec![], false))
            });
            assert!(result.is_err());
            assert_eq!(calls, ["start"]);
        }
    }
}
