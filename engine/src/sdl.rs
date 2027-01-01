//! Linux x86-64 desktop host. Resolve the SDL2 ABI at runtime so headless
//! commands work without SDL installed.

use anyhow::{Context, Result, ensure};
use libloading::{Library, Symbol};
use std::{
    ffi::{CStr, c_char, c_void},
    ptr,
    time::{Duration, Instant},
};

use crate::desktop::Frame;

const WIDTH: i32 = 320;
const HEIGHT: i32 = 180;
const SCALE: i32 = 3;
const RGB888: u32 = 0x1616_1804; // SDL_PIXELFORMAT_RGB888 (0x00RRGGBB)
type Handle = *mut c_void;

#[repr(C)]
struct AudioSpec {
    freq: i32,
    format: u16,
    channels: u8,
    silence: u8,
    samples: u16,
    padding: u16,
    size: u32,
    callback: Option<unsafe extern "C" fn(Handle, *mut u8, i32)>,
    userdata: Handle,
}

// SDL_Event is a 56-byte union on x86-64. Only read the active member's
// fields, never padding or the unused tail of a shorter event.
#[repr(C)]
union Event {
    kind: u32,
    key: KeyboardEvent,
    storage: [u64; 7],
}

#[derive(Clone, Copy)]
#[repr(C)]
struct KeyboardEvent {
    kind: u32,
    timestamp: u32,
    window_id: u32,
    state: u8,
    repeat: u8,
    padding: [u8; 2],
    scancode: i32,
    sym: i32,
}

// Keep each SDL symbol beside its C signature. Symbol borrows the library
// through shutdown, including when a step fails or unwinds.
macro_rules! bindings {
    ($($name:ident($($arg:ty),*) $(-> $ret:ty)?;)+) => {
        #[allow(non_snake_case)]
        struct Sdl<'a> {
            $($name: Symbol<'a, unsafe extern "C" fn($($arg),*) $(-> $ret)?>,)+
        }

        impl<'a> Sdl<'a> {
            fn load(lib: &'a Library) -> Result<Self> {
                // SAFETY: signatures below match the SDL2 headers. Opaque
                // objects and optional SDL_Rect pointers are never dereferenced.
                unsafe {
                    Ok(Self {
                        $($name: lib.get(concat!("SDL_", stringify!($name)).as_bytes())?,)+
                    })
                }
            }
        }
    };
}

bindings! {
    Init(u32) -> i32;
    Quit();
    GetError() -> *const c_char;
    CreateWindow(*const c_char, i32, i32, i32, i32, u32) -> Handle;
    DestroyWindow(Handle);
    CreateRenderer(Handle, i32, u32) -> Handle;
    DestroyRenderer(Handle);
    CreateTexture(Handle, u32, i32, i32, i32) -> Handle;
    DestroyTexture(Handle);
    SetTextureScaleMode(Handle, i32) -> i32;
    UpdateTexture(Handle, *const c_void, *const c_void, i32) -> i32;
    RenderCopy(Handle, Handle, *const c_void, *const c_void) -> i32;
    RenderPresent(Handle);
    WaitEventTimeout(*mut Event, i32) -> i32;
    OpenAudioDevice(*const c_char, i32, *const AudioSpec, *mut AudioSpec, i32) -> u32;
    CloseAudioDevice(u32);
    QueueAudio(u32, *const c_void, u32) -> i32;
    PauseAudioDevice(u32, i32);
}

impl Sdl<'_> {
    fn check(&self, success: bool, operation: &str) -> Result<()> {
        if !success {
            // SAFETY: SDL owns this thread's NUL-terminated error until the
            // next SDL call. Copy it into the error before cleanup.
            let error = unsafe { CStr::from_ptr((self.GetError)()) };
            anyhow::bail!("{operation}: {}", error.to_string_lossy());
        }
        Ok(())
    }
}

struct Desktop<'a> {
    sdl: Sdl<'a>,
    window: Handle,
    renderer: Handle,
    texture: Handle,
    audio: u32,
}

impl<'a> Desktop<'a> {
    fn open(lib: &'a Library) -> Result<Self> {
        let mut host = Self {
            sdl: Sdl::load(lib).context("expected SDL2 2.0.12 or newer")?,
            window: ptr::null_mut(),
            renderer: ptr::null_mut(),
            texture: ptr::null_mut(),
            audio: 0,
        };
        let s = &host.sdl;
        const CENTERED: i32 = 0x2fff_0000;
        // SAFETY: play owns SDL on the main thread. Each successful creation
        // is guarded before the next call, with parents alive until Drop.
        unsafe {
            s.check((s.Init)(0x20 | 0x10) == 0, "init video and audio")?;
            host.window = (s.CreateWindow)(
                c"GDSuite Engine".as_ptr(),
                CENTERED,
                CENTERED,
                WIDTH * SCALE,
                HEIGHT * SCALE,
                0,
            );
            s.check(!host.window.is_null(), "create window")?;
            host.renderer = (s.CreateRenderer)(host.window, -1, 0);
            s.check(!host.renderer.is_null(), "create renderer")?;
            host.texture = (s.CreateTexture)(host.renderer, RGB888, 1, WIDTH, HEIGHT);
            s.check(!host.texture.is_null(), "create streaming texture")?;
            s.check(
                (s.SetTextureScaleMode)(host.texture, 0) == 0,
                "set nearest scaling",
            )?;
        }
        Ok(host)
    }

    fn queue(&mut self, wav: &[u8]) -> Result<()> {
        let pcm = samples(wav)?;
        let s = &self.sdl;
        // SAFETY: a null callback selects queued audio. SDL copies the spec
        // and the checked PCM slice before returning. No format changes allowed.
        unsafe {
            if self.audio == 0 {
                let spec = AudioSpec {
                    freq: 8000,
                    format: 8, // AUDIO_U8
                    channels: 1,
                    silence: 0,
                    samples: 256,
                    padding: 0,
                    size: 0,
                    callback: None,
                    userdata: ptr::null_mut(),
                };
                self.audio = (s.OpenAudioDevice)(ptr::null(), 0, &spec, ptr::null_mut(), 0);
                s.check(self.audio != 0, "open audio device")?;
            }
            s.check(
                (s.QueueAudio)(self.audio, pcm.as_ptr().cast(), pcm.len() as u32) == 0,
                "queue audio",
            )?;
            (s.PauseAudioDevice)(self.audio, 0);
        }
        Ok(())
    }

    fn draw(&self, pixels: &[u32]) -> Result<()> {
        check_frame(pixels)?;
        let s = &self.sdl;
        // SAFETY: the slice covers HEIGHT rows of WIDTH packed u32 pixels.
        // SDL copies them synchronously. Null rectangles select full extents.
        unsafe {
            s.check(
                (s.UpdateTexture)(self.texture, ptr::null(), pixels.as_ptr().cast(), WIDTH * 4)
                    == 0,
                "upload frame",
            )?;
            s.check(
                (s.RenderCopy)(self.renderer, self.texture, ptr::null(), ptr::null()) == 0,
                "draw frame",
            )?;
            (s.RenderPresent)(self.renderer);
        }
        Ok(())
    }

    /// The next event, or the next frame when its time comes.
    fn wait(&self, frame: Instant) -> Input {
        let mut event = Event { storage: [0; 7] };
        let left = frame.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Input::Action("frame");
        }
        // SAFETY: the union has SDL_Event size and alignment. WaitEventTimeout
        // initializes the tag on success and key fields only for key events.
        unsafe {
            if (self.sdl.WaitEventTimeout)(&mut event, left.as_millis() as i32 + 1) == 0 {
                return Input::Action("frame");
            }
            match event.kind {
                0x100 => Input::Exit,   // SDL_QUIT
                0x200 => Input::Redraw, // SDL_WINDOWEVENT, including expose
                0x300 => keydown(event.key.sym, event.key.repeat),
                _ => Input::Ignore,
            }
        }
    }
}

impl Drop for Desktop<'_> {
    fn drop(&mut self) {
        let s = &self.sdl;
        // SAFETY: release only acquired resources, children first. SDL_Quit
        // is also valid after partial initialization.
        unsafe {
            if self.audio != 0 {
                (s.CloseAudioDevice)(self.audio);
            }
            if !self.texture.is_null() {
                (s.DestroyTexture)(self.texture);
            }
            if !self.renderer.is_null() {
                (s.DestroyRenderer)(self.renderer);
            }
            if !self.window.is_null() {
                (s.DestroyWindow)(self.window);
            }
            (s.Quit)();
        }
    }
}

// Both engine importers emit a canonical 44-byte header. Exclude any
// trailing RIFF alignment byte from odd-length effects.
fn samples(wav: &[u8]) -> Result<&[u8]> {
    let (header, data) = wav.split_at_checked(44).context("truncated WAV header")?;
    let len = u32::from_le_bytes(header[40..44].try_into()?) as usize;
    data.get(..len).context("truncated WAV samples")
}

fn check_frame(pixels: &[u32]) -> Result<()> {
    ensure!(
        pixels.len() == (WIDTH * HEIGHT) as usize,
        "expected a 320x180 frame"
    );
    Ok(())
}

#[derive(Debug, PartialEq)]
enum Input {
    Exit,
    Redraw,
    Action(&'static str),
    Ignore,
}

fn keydown(sym: i32, repeat: u8) -> Input {
    if repeat != 0 {
        return Input::Ignore;
    }
    // SDL arrow keycodes are scancodes with SDLK_SCANCODE_MASK set.
    match sym {
        27 => Input::Exit,
        0x4000_004f => Input::Action("ui_right"),
        0x4000_0050 => Input::Action("ui_left"),
        0x4000_0051 => Input::Action("ui_down"),
        0x4000_0052 => Input::Action("ui_up"),
        _ => Input::Ignore,
    }
}

pub fn play(mut step: impl FnMut(&str) -> Result<Frame>) -> Result<()> {
    let Some((mut pixels, mut sound)) = step("start")? else {
        return Ok(());
    };
    check_frame(&pixels)?;
    // SAFETY: load the system SDL2 SONAME on the desktop thread. All SDL
    // resources and symbols drop before the library can be unloaded.
    let lib = unsafe { Library::new("libSDL2-2.0.so.0") }
        .context("install the SDL2 runtime (libSDL2-2.0.so.0) for desktop play")?;
    let mut host = Desktop::open(&lib)?;
    host.draw(&pixels)?;
    let mut next_frame = Instant::now();
    loop {
        if let Some(wav) = sound.take() {
            host.queue(&wav)?;
        }
        match host.wait(next_frame) {
            Input::Exit => return Ok(()),
            Input::Redraw => host.draw(&pixels)?,
            Input::Action(name) => {
                if name == "frame" {
                    next_frame = Instant::now() + Duration::from_millis(16);
                }
                let Some((new, heard)) = step(name)? else {
                    return Ok(());
                };
                check_frame(&new)?;
                sound = heard;
                if new != pixels {
                    pixels = new;
                    host.draw(&pixels)?;
                }
            }
            Input::Ignore => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_actions_ignore_repeats() {
        for (code, action) in ["ui_right", "ui_left", "ui_down", "ui_up"]
            .into_iter()
            .enumerate()
        {
            let sym = 0x4000_004f + code as i32;
            assert_eq!(keydown(sym, 0), Input::Action(action));
            assert_eq!(keydown(sym, 1), Input::Ignore);
        }
        assert_eq!(keydown(27, 0), Input::Exit);
        assert_eq!(keydown(32, 0), Input::Ignore);
    }

    #[test]
    fn queue_excludes_header_and_padding() {
        let mut wav = vec![0; 44];
        wav[40] = 3;
        wav.extend([1, 128, 255, 0]);
        assert_eq!(samples(&wav).unwrap(), [1, 128, 255]);
        assert_eq!(samples(&wav[..47]).unwrap(), [1, 128, 255]);
        assert!(samples(&wav[..46]).is_err());
        assert!(samples(&[]).is_err());
    }

    #[test]
    fn invalid_start_frame_fails_before_loading_sdl() {
        let error = play(|name| {
            assert_eq!(name, "start");
            Ok(Some((vec![], None)))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "expected a 320x180 frame");
    }
}
