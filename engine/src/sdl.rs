//! Linux x86-64 desktop host. Resolve the SDL2 ABI at runtime so headless
//! commands work without SDL installed.

use anyhow::{Context, Result, ensure};
use libloading::{Library, Symbol};
use std::{
    ffi::{CStr, c_char, c_void},
    ptr,
    time::Instant,
};

use crate::{
    desktop::{
        CAPTURED, Event, FRAME, Frame, Key, LEFT, MIDDLE, Modifiers, Mouse, RIGHT, THUMB_1,
        THUMB_2, WHEEL_DOWN, WHEEL_LEFT, WHEEL_RIGHT, WHEEL_UP, wheel,
    },
    keymap,
};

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
#[derive(Clone, Copy)]
#[repr(C)]
union Raw {
    kind: u32,
    key: KeyboardEvent,
    text: TextEvent,
    window: WindowEvent,
    motion: MotionEvent,
    button: ButtonEvent,
    wheel: WheelEvent,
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
    scancode: u32,
    sym: u32,
    modifiers: u16,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct TextEvent {
    kind: u32,
    timestamp: u32,
    window_id: u32,
    text: [u8; 32],
}

#[derive(Clone, Copy)]
#[repr(C)]
struct WindowEvent {
    kind: u32,
    timestamp: u32,
    window_id: u32,
    event: u8,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct MotionEvent {
    kind: u32,
    timestamp: u32,
    window_id: u32,
    which: u32,
    state: u32,
    at: [i32; 2],
    by: [i32; 2],
}

#[derive(Clone, Copy)]
#[repr(C)]
struct ButtonEvent {
    kind: u32,
    timestamp: u32,
    window_id: u32,
    which: u32,
    button: u8,
    state: u8,
    clicks: u8,
    padding: u8,
    at: [i32; 2],
}

#[derive(Clone, Copy)]
#[repr(C)]
struct WheelEvent {
    kind: u32,
    timestamp: u32,
    window_id: u32,
    which: u32,
    by: [i32; 2],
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
    WaitEventTimeout(*mut Raw, i32) -> i32;
    PollEvent(*mut Raw) -> i32;
    GetMouseState(*mut i32, *mut i32) -> u32;
    GetModState() -> u32;
    SetRelativeMouseMode(i32) -> i32;
    SetWindowGrab(Handle, i32);
    ShowCursor(i32) -> i32;
    CreateSystemCursor(u32) -> Handle;
    SetCursor(Handle);
    FreeCursor(Handle);
    WarpMouseInWindow(Handle, i32, i32);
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
    cursor: Handle,
}

impl<'a> Desktop<'a> {
    fn open(lib: &'a Library) -> Result<Self> {
        let mut host = Self {
            sdl: Sdl::load(lib).context("expected SDL2 2.0.12 or newer")?,
            window: ptr::null_mut(),
            renderer: ptr::null_mut(),
            texture: ptr::null_mut(),
            audio: 0,
            cursor: ptr::null_mut(),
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

    /// Every event until the next frame.
    fn gather(&self, frame: Instant, events: &mut Vec<Raw>) -> Result<()> {
        loop {
            let mut event = Raw { storage: [0; 7] };
            // SAFETY: the union has SDL_Event size and alignment.
            while unsafe { (self.sdl.PollEvent)(&mut event) } != 0 {
                events.push(event);
            }
            let left = frame.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            // SAFETY: as above.
            if unsafe { (self.sdl.WaitEventTimeout)(&mut event, left.as_millis() as i32 + 1) } != 0
            {
                events.push(event);
            }
        }
    }

    /// Does what the project wants of the mouse.
    fn set_mouse(&mut self, mouse: &Mouse) {
        // The cursors of SDL for the shapes of Godot.
        const SHAPES: [u32; 17] = [0, 1, 11, 3, 2, 4, 9, 0, 10, 8, 7, 6, 5, 9, 8, 7, 0];
        let shape = usize::try_from(mouse.cursor).ok();
        let shape = shape.and_then(|i| SHAPES.get(i)).copied().unwrap_or(0);
        let s = &self.sdl;
        // SAFETY: the window is open, and the old cursor is no longer in use
        // when it is freed.
        unsafe {
            (s.SetRelativeMouseMode)((mouse.mode == CAPTURED).into());
            (s.SetWindowGrab)(self.window, mouse.is_held().into());
            (s.ShowCursor)(mouse.is_shown().into());
            let cursor = (s.CreateSystemCursor)(shape);
            if !cursor.is_null() {
                (s.SetCursor)(cursor);
                if !self.cursor.is_null() {
                    (s.FreeCursor)(self.cursor);
                }
                self.cursor = cursor;
            }
        }
    }
    fn held(&self) -> Held {
        let mut at = [0; 2];
        let [x, y] = &mut at;
        // SAFETY: both pointers are to integers.
        let (buttons, modifiers) =
            unsafe { ((self.sdl.GetMouseState)(x, y), (self.sdl.GetModState)()) };
        Held {
            at,
            buttons: mask(buttons),
            modifiers: modifiers_of(modifiers),
        }
    }
}

/// What is pressed, and where the mouse is.
#[derive(Clone, Copy, Default)]
struct Held {
    at: [i32; 2],
    buttons: i64,
    modifiers: Modifiers,
}

const CENTER: [i32; 2] = [WIDTH * SCALE / 2, HEIGHT * SCALE / 2];

/// The buttons of SDL are left, middle, right and the two of the thumb.
fn button(sdl: u32) -> Option<i64> {
    [LEFT, MIDDLE, RIGHT, THUMB_1, THUMB_2]
        .get(sdl.checked_sub(1)? as usize)
        .copied()
}
fn mask(state: u32) -> i64 {
    (1..=5)
        .filter(|i| state & 1 << (i - 1) != 0)
        .filter_map(button)
        .fold(0, |mask, button| mask | 1 << (button - 1))
}
fn modifiers_of(state: u32) -> Modifiers {
    Modifiers {
        shift: state & 0x3 != 0,
        ctrl: state & 0xc0 != 0,
        alt: state & 0x300 != 0,
        meta: state & 0xc00 != 0,
    }
}

/// A key, and the characters that came with it.
fn key(event: &KeyboardEvent, text: &str) -> Vec<Event> {
    const PLACE: u32 = 1 << 30; // SDLK_SCANCODE_MASK
    let place = keymap::at_usb(event.scancode);
    let code = match event.sym {
        0x20..=0x7e => keymap::label(event.sym, 0),
        sym if sym & PLACE != 0 => keymap::at_usb(sym & !PLACE),
        // Backspace, tab, enter, escape and delete are where they always are.
        _ => place,
    };
    let label = match event.sym & PLACE {
        0 => keymap::label(event.sym, code),
        _ => code,
    };
    if code == 0 && place == 0 && text.is_empty() {
        return vec![];
    }
    let pressed = event.kind == 0x300;
    let key = |character: Option<char>| {
        Event::Key(Key {
            pressed,
            echo: event.repeat != 0,
            code,
            place,
            label,
            unicode: character.map_or(0, |c| keymap::written(c.into())),
            location: match event.scancode {
                224..=227 => 1,
                228..=231 => 2,
                _ => 0,
            },
            modifiers: modifiers_of(event.modifiers.into()),
        })
    };
    let mut events: Vec<_> = text.chars().map(|c| key(Some(c))).collect();
    if events.is_empty() {
        events.push(key(None));
    }
    events
}
/// The text of an event, up to its zero.
fn text(event: &Raw) -> String {
    // SAFETY: the caller has read the kind of an SDL_TEXTINPUT.
    let bytes = unsafe { event.text.text };
    let bytes = bytes.split(|byte| *byte == 0).next().unwrap_or_default();
    String::from_utf8_lossy(bytes).into_owned()
}

/// The events of Godot in those of SDL.
fn translate(raw: &[Raw], held: Held, is_captured: bool) -> Vec<Event> {
    let mut events = vec![];
    let mut raw = raw.iter().peekable();
    while let Some(event) = raw.next() {
        // SAFETY: each kind is read through its own member.
        unsafe {
            match event.kind {
                0x100 => events.push(Event::Close),
                0x200 => match event.window.event {
                    10 => events.push(Event::Hover(true)),
                    11 => events.push(Event::Hover(false)),
                    12 => events.push(Event::Focus(true)),
                    13 => events.push(Event::Focus(false)),
                    _ => {}
                },
                0x300 | 0x301 => {
                    let next = raw.next_if(|next| event.kind == 0x300 && next.kind == 0x303);
                    let text = next.map(text).unwrap_or_default();
                    events.extend(key(&event.key, &text));
                }
                // What an input method wrote.
                0x303 => events.extend(text(event).chars().map(|c| {
                    Event::Key(Key {
                        pressed: true,
                        unicode: keymap::written(c.into()),
                        ..Default::default()
                    })
                })),
                0x400 => {
                    let motion = event.motion;
                    let at = if is_captured { CENTER } else { motion.at };
                    events.push(Event::Motion {
                        at: at.map(|v| v as f32),
                        by: motion.by.map(|v| v as f32),
                        mask: mask(motion.state),
                        modifiers: held.modifiers,
                    });
                }
                0x401 | 0x402 => {
                    let Some(button) = button(event.button.button.into()) else {
                        continue;
                    };
                    let pressed = event.kind == 0x401;
                    events.push(Event::Button {
                        button,
                        pressed,
                        double: pressed && event.button.clicks.is_multiple_of(2),
                        mask: held.buttons,
                        factor: 1.,
                        at: event.button.at.map(|v| v as f32),
                        modifiers: held.modifiers,
                    });
                }
                0x403 => {
                    let [x, y] = event.wheel.by;
                    for (by, negative, positive) in
                        [(x, WHEEL_LEFT, WHEEL_RIGHT), (y, WHEEL_DOWN, WHEEL_UP)]
                    {
                        let button = if by < 0 { negative } else { positive };
                        for _ in 0..by.unsigned_abs().min(100) {
                            let at = held.at.map(|v| v as f32);
                            events.extend(wheel(button, 1., at, held.buttons, held.modifiers));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    events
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
            if !self.cursor.is_null() {
                (s.FreeCursor)(self.cursor);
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

pub fn play(mut step: impl FnMut(Vec<Event>) -> Result<Option<Frame>>) -> Result<()> {
    let Some(mut frame) = step(vec![])? else {
        return Ok(());
    };
    check_frame(&frame.pixels)?;
    // SAFETY: load the system SDL2 SONAME on the desktop thread. All SDL
    // resources and symbols drop before the library can be unloaded.
    let lib = unsafe { Library::new("libSDL2-2.0.so.0") }
        .context("install the SDL2 runtime (libSDL2-2.0.so.0) for desktop play")?;
    let mut host = Desktop::open(&lib)?;
    host.draw(&frame.pixels)?;
    if frame.mouse != Mouse::default() {
        host.set_mouse(&frame.mouse);
    }
    let mut next = Instant::now();
    loop {
        if let Some(wav) = frame.sound.take() {
            host.queue(&wav)?;
        }
        let mut raw = vec![];
        host.gather(next, &mut raw)?;
        next = (next + FRAME).max(Instant::now());
        let events = translate(&raw, host.held(), frame.mouse.mode == CAPTURED);
        let Some(new) = step(events)? else {
            return Ok(());
        };
        check_frame(&new.pixels)?;
        if new.mouse != frame.mouse {
            host.set_mouse(&new.mouse);
        }
        if let Some([x, y]) = new.warp
            && new.mouse.mode != CAPTURED
        {
            // SAFETY: the window is open.
            unsafe { (host.sdl.WarpMouseInWindow)(host.window, x as i32, y as i32) };
        }
        // SAFETY: every event starts with its kind. SDL_WINDOWEVENT covers
        // a window that needs to be drawn again.
        if new.pixels != frame.pixels || raw.iter().any(|event| unsafe { event.kind } == 0x200) {
            host.draw(&new.pixels)?;
        }
        frame = new;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::gdscript::keys::find;

    fn pressed(kind: u32, scancode: u32, sym: u32, modifiers: u16, repeat: u8) -> Raw {
        let key = KeyboardEvent {
            kind,
            timestamp: 0,
            window_id: 1,
            state: 0,
            repeat,
            padding: [0; 2],
            scancode,
            sym,
            modifiers,
        };
        Raw { key }
    }
    fn typed(written: &str) -> Raw {
        let mut text = [0; 32];
        text[..written.len()].copy_from_slice(written.as_bytes());
        let text = TextEvent {
            kind: 0x303,
            timestamp: 0,
            window_id: 1,
            text,
        };
        Raw { text }
    }

    #[test]
    fn keys_have_their_code_their_place_and_their_text() {
        let raw = [
            pressed(0x300, 20, u32::from('a'), 1, 0),
            typed("A"),
            pressed(0x301, 20, u32::from('a'), 0, 0),
            pressed(0x300, 31, 0xe9, 0, 1),
            typed("é"),
            pressed(0x300, 82, 1 << 30 | 82, 0, 0),
            pressed(0x300, 228, 1 << 30 | 228, 0xc0, 0),
            typed("ô"),
            pressed(0x300, 41, 27, 0, 0),
        ];
        let keys: Vec<_> = translate(&raw, Held::default(), false)
            .into_iter()
            .map(|event| match event {
                Event::Key(key) => key,
                other => panic!("{other:?}"),
            })
            .collect();
        let of = |f: fn(&Key) -> i64| keys.iter().map(f).collect::<Vec<_>>();
        let (a, two) = (find("A"), find("2"));
        let (up, ctrl, escape) = (find("Up"), find("Ctrl"), find("Escape"));
        assert_eq!(of(|k| k.code), [a, a, two, up, ctrl, escape]);
        assert_eq!(
            of(|k| k.place),
            [find("Q"), find("Q"), two, up, ctrl, escape]
        );
        assert_eq!(of(|k| k.label), [a, a, 0xc9, up, ctrl, escape]);
        assert_eq!(of(|k| k.unicode), [0x41, 0, 0xe9, 0, 0xf4, 0]);
        assert_eq!(of(|k| k.location), [0, 0, 0, 0, 2, 0]);
        assert_eq!(of(|k| k.pressed.into()), [1, 0, 1, 1, 1, 1]);
        assert_eq!(of(|k| k.echo.into()), [0, 0, 1, 0, 0, 0]);
        assert!(keys[0].modifiers.shift && keys[4].modifiers.ctrl);
    }

    #[test]
    fn the_mouse_has_the_buttons_of_godot() {
        let button = |kind, button, clicks| Raw {
            button: ButtonEvent {
                kind,
                timestamp: 0,
                window_id: 1,
                which: 0,
                button,
                state: 0,
                clicks,
                padding: 0,
                at: [3, 4],
            },
        };
        let wheel = Raw {
            wheel: WheelEvent {
                kind: 0x403,
                timestamp: 0,
                window_id: 1,
                which: 0,
                by: [0, -2],
            },
        };
        let held = Held {
            buttons: mask(0b110),
            ..Default::default()
        };
        assert_eq!(held.buttons, 0b110);
        let raw = [button(0x401, 3, 2), button(0x402, 2, 1), wheel];
        let found: Vec<_> = translate(&raw, held, false)
            .into_iter()
            .map(|event| match event {
                Event::Button {
                    button,
                    pressed,
                    double,
                    mask,
                    ..
                } => (button, pressed, double, mask),
                other => panic!("{other:?}"),
            })
            .collect();
        let turn = [
            (WHEEL_DOWN, true, false, 0b10110),
            (WHEEL_DOWN, false, false, 0b110),
        ];
        let clicks = [(RIGHT, true, true, 0b110), (MIDDLE, false, false, 0b110)];
        assert_eq!(found, [&clicks[..], &turn, &turn].concat());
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
        let error = play(|events| {
            assert!(events.is_empty());
            Ok(Some(Frame {
                pixels: vec![],
                sound: None,
                mouse: Mouse::default(),
                warp: None,
            }))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "expected a 320x180 frame");
    }
}
