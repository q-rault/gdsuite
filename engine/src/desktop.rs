//! Event-driven desktop host for the 320 × 180 software framebuffer.

#[cfg(not(windows))]
pub fn play(_: impl FnMut(&str) -> anyhow::Result<(Vec<u32>, bool)>) -> anyhow::Result<()> {
    anyhow::bail!("desktop play is currently supported only on Windows")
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

    fn frame((pixels, sound): (Vec<u32>, bool)) -> Result<Vec<u32>> {
        ensure!(
            pixels.len() == (WIDTH * HEIGHT) as usize,
            "expected a 320x180 frame"
        );
        if sound {
            // SND_MEMORY | SND_ASYNC | SND_NODEFAULT. The buffer lives for the
            // entire process, including if the window closes during playback.
            unsafe { PlaySoundW(CLICK.as_ptr().cast(), ptr::null_mut(), 7) };
        }
        Ok(pixels)
    }

    pub fn play(mut step: impl FnMut(&str) -> Result<(Vec<u32>, bool)>) -> Result<()> {
        let mut pixels = frame(step("start")?)?;
        let window = Window::open()?;
        // SAFETY: this thread owns the window until the guard drops. All input
        // and game code runs outside the Win32 callback, including on errors.
        unsafe {
            ShowWindow(window.handle, 5); // SW_SHOW
            InvalidateRect(window.handle, ptr::null(), 0);
            let mut msg: Message = mem::zeroed();
            loop {
                match GetMessageW(&mut msg, window.handle, 0, 0) {
                    -1 => return Err(io::Error::last_os_error().into()),
                    0 => return Ok(()),
                    _ => {}
                }
                match msg.id {
                    EXIT => return Ok(()),
                    WM_KEYDOWN if msg.wparam == ESCAPE => return Ok(()),
                    WM_KEYDOWN => {
                        if let Some(name) = action(msg.wparam) {
                            pixels = frame(step(name)?)?;
                            InvalidateRect(window.handle, ptr::null(), 0);
                        }
                    }
                    WM_PAINT => window.paint(&pixels)?,
                    _ => {
                        DispatchMessageW(&msg);
                    }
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

    // 50 ms of fading noise, mono unsigned 8-bit PCM at 8 kHz.
    static CLICK: [u8; 444] = {
        let header = b"RIFF\xb4\x01\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x90\x01\0\0";
        let mut wav = [0; 444];
        let mut i = 0;
        while i < header.len() {
            wav[i] = header[i];
            i += 1;
        }
        let mut seed = 1u32;
        while i < wav.len() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (seed >> 25) as i32 - 64;
            wav[i] = (128 + noise * (444 - i as i32) / 400) as u8;
            i += 1;
        }
        wav
    };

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
            let field = |i| u32::from_le_bytes(CLICK[i..i + 4].try_into().unwrap()) as usize;
            assert_eq!(field(4) + 8, CLICK.len());
            assert_eq!(&CLICK[36..40], b"data");
            assert_eq!(field(40) + 44, CLICK.len());
            assert_eq!(field(40) * 1000 / field(28), 50);
            assert!(CLICK[44..].iter().any(|&sample| sample != 128));
            assert_eq!(CLICK.last(), Some(&128));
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
            let result = play(|name| {
                calls.push(name.to_owned());
                Ok((vec![], false))
            });
            assert!(result.is_err());
            assert_eq!(calls, ["start"]);
        }
    }
}
