//! Desktop host for the 320 × 180 software framebuffer. It gathers what the
//! keyboard and the mouse do, and asks for a frame 60 times a second.
use std::time::Duration;

pub const FRAME: Duration = Duration::from_micros(16_667);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub meta: bool,
}

/// What the system tells the project, in pixels of the window and with the
/// codes of Godot.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Key(Key),
    Button {
        button: i64,
        pressed: bool,
        double: bool,
        mask: i64,
        factor: f32,
        at: [f32; 2],
        modifiers: Modifiers,
    },
    Motion {
        at: [f32; 2],
        by: [f32; 2],
        mask: i64,
        modifiers: Modifiers,
    },
    /// Whether the mouse is over the window.
    Hover(bool),
    Focus(bool),
    Close,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Key {
    pub pressed: bool,
    pub echo: bool,
    pub code: i64,
    pub place: i64,
    pub label: i64,
    pub unicode: i64,
    /// 1 on the left, 2 on the right, for the keys that are on both sides.
    pub location: i64,
    pub modifiers: Modifiers,
}

pub const LEFT: i64 = 1;
pub const RIGHT: i64 = 2;
pub const MIDDLE: i64 = 3;
pub const WHEEL_UP: i64 = 4;
pub const WHEEL_DOWN: i64 = 5;
pub const WHEEL_LEFT: i64 = 6;
pub const WHEEL_RIGHT: i64 = 7;
pub const THUMB_1: i64 = 8;
pub const THUMB_2: i64 = 9;

/// The modes of the mouse, as `Input` numbers them.
pub const VISIBLE: i64 = 0;
pub const HIDDEN: i64 = 1;
pub const CAPTURED: i64 = 2;
pub const CONFINED: i64 = 3;

/// What the project wants of the mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mouse {
    pub mode: i64,
    pub cursor: i64,
}
impl Mouse {
    pub fn is_shown(&self) -> bool {
        matches!(self.mode, VISIBLE | CONFINED)
    }
    pub fn is_held(&self) -> bool {
        !matches!(self.mode, VISIBLE | HIDDEN)
    }
}

pub struct Frame {
    pub pixels: Vec<u32>,
    /// A WAV file to play.
    pub sound: Option<Vec<u8>>,
    pub mouse: Mouse,
    /// Where to move the mouse.
    pub warp: Option<[f32; 2]>,
}

/// Turns of the wheel are presses, each with its release.
pub fn wheel(
    button: i64,
    factor: f32,
    at: [f32; 2],
    mask: i64,
    modifiers: Modifiers,
) -> impl Iterator<Item = Event> {
    [true, false].into_iter().map(move |pressed| Event::Button {
        button,
        pressed,
        double: false,
        mask: match pressed {
            true => mask | 1 << (button - 1),
            false => mask,
        },
        factor,
        at,
        modifiers,
    })
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub use crate::sdl::play;

#[cfg(not(any(windows, all(target_os = "linux", target_arch = "x86_64"))))]
pub fn play(_: impl FnMut(Vec<Event>) -> anyhow::Result<Option<Frame>>) -> anyhow::Result<()> {
    anyhow::bail!("desktop play requires Windows or x86-64 Linux")
}

#[cfg(windows)]
pub use windows::play;

#[cfg(windows)]
mod windows {
    use super::{
        CAPTURED, Event, FRAME, Frame, Key, LEFT, MIDDLE, Modifiers, Mouse, RIGHT, THUMB_1,
        THUMB_2, WHEEL_DOWN, WHEEL_LEFT, WHEEL_RIGHT, WHEEL_UP, wheel,
    };
    use crate::keymap;
    use anyhow::{Result, ensure};
    use std::{
        cell::{Cell, RefCell},
        ffi::c_void,
        io, mem, ptr,
        time::Instant,
    };

    const WIDTH: i32 = 320;
    const HEIGHT: i32 = 180;
    const SCALE: i32 = 3;
    const CENTER: [i32; 2] = [WIDTH * SCALE / 2, HEIGHT * SCALE / 2];
    const WM_ACTIVATE: u32 = 0x6;
    const WM_ACTIVATEAPP: u32 = 0x1c;
    const WM_SETCURSOR: u32 = 0x20;
    const WM_PAINT: u32 = 0xf;
    const WM_CLOSE: u32 = 0x10;
    const WM_KEYDOWN: u32 = 0x100;
    const WM_KEYUP: u32 = 0x101;
    const WM_CHAR: u32 = 0x102;
    const WM_SYSKEYDOWN: u32 = 0x104;
    const WM_SYSKEYUP: u32 = 0x105;
    const WM_SYSCOMMAND: u32 = 0x112;
    const WM_MOUSEMOVE: u32 = 0x200;
    const WM_MOUSEWHEEL: u32 = 0x20a;
    const WM_MOUSEHWHEEL: u32 = 0x20e;
    const WM_MOUSELEAVE: u32 = 0x2a3;
    const SC_KEYMENU: usize = 0xf100;
    const EXIT: u32 = 0x8000; // WM_APP
    const VK_RETURN: u32 = 0x0d;
    /// Of the `lParam` of a key.
    const IS_EXTENDED: u32 = 1 << 24;
    const WAS_DOWN: u32 = 1 << 30;

    /// A message about a key, and the modifiers when it came.
    #[derive(Clone, Copy)]
    struct RawKey {
        id: u32,
        code: u32,
        info: u32,
        modifiers: Modifiers,
    }

    /// What the keyboard layout says of a scancode.
    struct Layout<'a> {
        /// The virtual key.
        key: &'a dyn Fn(u32) -> u32,
        /// What the key writes without modifiers.
        writes: &'a dyn Fn(u32) -> Option<u16>,
    }

    /// `_process_key_events`. A character belongs to the key before it, unless
    /// that one already has one.
    fn translate(raw: &[RawKey], layout: &Layout) -> Vec<Event> {
        let mut events = vec![];
        let mut i = 0;
        while let Some(&first) = raw.get(i) {
            i += 1;
            let is_key = first.id != WM_CHAR;
            let mut unicode = if is_key { 0 } else { first.code };
            if is_key
                && let Some(next) = raw.get(i)
                && next.id == WM_CHAR
            {
                unicode = next.code;
                i += 1;
            }
            // The two halves of a character above U+FFFF.
            if (0xd800..0xdc00).contains(&unicode)
                && let Some(next) = raw.get(i)
                && next.id == WM_CHAR
                && (0xdc00..0xe000).contains(&next.code)
            {
                unicode = ((unicode - 0xd800) << 10) + next.code - 0xdc00 + 0x10000;
                i += 1;
            }
            let scan = (first.info >> 16) & 0xff;
            let is_extended = first.info & IS_EXTENDED != 0;
            let code = match is_key {
                true => first.code,
                false => (layout.key)(scan),
            };
            let mut key = match code {
                VK_RETURN if is_key && is_extended => keymap::at_place(0x1c, true),
                _ => keymap::of_virtual(code),
            };
            let mut label = key;
            if !is_extended && let Some(writes) = (layout.writes)(scan) {
                let writes = u32::from(writes);
                // Where keys with the same virtual key differ between layouts.
                if (0xb8..=0xe6).contains(&code) && (0x20..=0x7e).contains(&writes) {
                    key = keymap::label(writes, key);
                }
                label = keymap::label(writes, key);
            }
            let pressed = first.id != WM_KEYUP;
            let place = keymap::at_place(scan, is_extended);
            events.push(Event::Key(Key {
                pressed,
                echo: is_key && pressed && first.info & WAS_DOWN != 0,
                code: key,
                place,
                label,
                unicode: keymap::written(unicode),
                location: match scan {
                    _ if !is_key => 0,
                    0x1d | 0x38 => 1 + i64::from(is_extended),
                    0x2a | 0x5b => 1,
                    0x36 | 0x5c => 2,
                    _ => 0,
                },
                modifiers: without_itself(first.modifiers, key),
            }));
        }
        events
    }
    /// A modifier doesn't modify itself.
    fn without_itself(mut modifiers: Modifiers, key: i64) -> Modifiers {
        for (code, held) in [
            (0x10, &mut modifiers.shift),
            (0x11, &mut modifiers.ctrl),
            (0x12, &mut modifiers.alt),
            (0x5b, &mut modifiers.meta),
        ] {
            *held &= key != keymap::of_virtual(code);
        }
        modifiers
    }

    /// Which button a message is about, whether it is pressed, and twice.
    fn button(id: u32, high: i16) -> Option<(i64, bool, bool)> {
        let index = id.checked_sub(WM_MOUSEMOVE + 1)?;
        let button = match index / 3 {
            0 => LEFT,
            1 => RIGHT,
            2 => MIDDLE,
            _ if !(0x20b..=0x20d).contains(&id) => return None,
            _ if high == 1 => THUMB_1,
            _ => THUMB_2,
        };
        // The three messages of the other buttons come after the wheel.
        let what = if id >= 0x20b { id - 0x20b } else { index % 3 };
        Some((button, what != 1, what == 2))
    }

    thread_local! {
        /// Whether the window became active, since the last look.
        static ACTIVATED: RefCell<Vec<bool>> = const { RefCell::new(vec![]) };
        /// The cursor over the window, or null to hide it.
        static CURSOR: Cell<Handle> = const { Cell::new(ptr::null_mut()) };
    }

    fn is_down(key: i32) -> bool {
        // SAFETY: it only reads the state of the keyboard.
        unsafe { GetKeyState(key) < 0 }
    }
    fn modifiers() -> Modifiers {
        Modifiers {
            shift: is_down(0x10),
            ctrl: is_down(0x11),
            alt: is_down(0x12),
            meta: is_down(0x5b) || is_down(0x5c),
        }
    }
    fn buttons() -> i64 {
        [
            (0x01, LEFT),
            (0x02, RIGHT),
            (0x04, MIDDLE),
            (0x05, THUMB_1),
            (0x06, THUMB_2),
        ]
        .into_iter()
        .filter(|(key, _)| is_down(*key))
        .fold(0, |mask, (_, button)| mask | 1 << (button - 1))
    }

    #[derive(Default)]
    struct Gathered {
        events: Vec<Event>,
        keys: Vec<RawKey>,
        mouse: Mouse,
        is_focused: bool,
        is_over: bool,
        /// Where the mouse was.
        last: Option<[i32; 2]>,
    }

    impl Gathered {
        fn add(&mut self, window: &Window, msg: &Message) {
            let low = |v: isize| v as i16;
            let mut at = [low(msg.lparam), low(msg.lparam >> 16)].map(i32::from);
            let high = (msg.wparam >> 16) as i16;
            match msg.id {
                EXIT => self.events.push(Event::Close),
                WM_KEYDOWN | WM_KEYUP | WM_CHAR | WM_SYSKEYDOWN | WM_SYSKEYUP => {
                    self.keys.push(RawKey {
                        id: match msg.id {
                            WM_SYSKEYDOWN => WM_KEYDOWN,
                            WM_SYSKEYUP => WM_KEYUP,
                            id => id,
                        },
                        code: msg.wparam as u32,
                        info: msg.lparam as u32,
                        modifiers: modifiers(),
                    });
                }
                WM_MOUSELEAVE => self.hover(false),
                WM_MOUSEMOVE => self.move_to(window, at),
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL if high != 0 => {
                    // SAFETY: the window is open.
                    unsafe { ScreenToClient(window.handle, &mut at) };
                    let button = match (msg.id, high > 0) {
                        (WM_MOUSEWHEEL, true) => WHEEL_UP,
                        (WM_MOUSEWHEEL, false) => WHEEL_DOWN,
                        (_, true) => WHEEL_RIGHT,
                        (_, false) => WHEEL_LEFT,
                    };
                    let factor = (f32::from(high) / 120.).abs();
                    let at = at.map(|v| v as f32);
                    let turns = wheel(button, factor, at, buttons(), modifiers());
                    self.events.extend(turns);
                }
                id => {
                    let Some((button, pressed, double)) = button(id, high) else {
                        return;
                    };
                    let mask = buttons();
                    // SAFETY: the window is open. While a button is pressed it
                    // gets what the mouse does outside of it.
                    unsafe {
                        match (pressed, self.mouse.mode) {
                            (_, CAPTURED) => {}
                            (true, _) => _ = SetCapture(window.handle),
                            (false, _) if mask == 0 => _ = ReleaseCapture(),
                            _ => {}
                        }
                    }
                    self.events.push(Event::Button {
                        button,
                        pressed,
                        double,
                        mask,
                        factor: 1.,
                        at: at.map(|v| v as f32),
                        modifiers: modifiers(),
                    });
                }
            }
        }
        fn hover(&mut self, is_over: bool) {
            if !is_over {
                self.last = None;
            }
            if self.is_over != is_over {
                self.is_over = is_over;
                self.events.push(Event::Hover(is_over));
            }
        }
        fn move_to(&mut self, window: &Window, at: [i32; 2]) {
            let is_captured = self.mouse.mode == CAPTURED;
            let is_inside =
                (0..WIDTH * SCALE).contains(&at[0]) && (0..HEIGHT * SCALE).contains(&at[1]);
            if !self.is_over && is_inside {
                window.follow_mouse();
            }
            if self.is_over != is_inside && !is_captured {
                self.hover(is_inside);
            }
            let (at, last) = match is_captured {
                // Back to the center after each move, which is no move itself.
                true if at == CENTER || !self.is_focused => return,
                true => {
                    window.move_mouse(CENTER);
                    self.events.push(moved(CENTER, at, CENTER));
                    return;
                }
                false => (at, self.last.replace(at).unwrap_or(at)),
            };
            self.events.push(moved(at, at, last));
        }
        fn focus(&mut self, window: &Window, is_focused: bool) {
            if self.is_focused == is_focused {
                return;
            }
            self.is_focused = is_focused;
            self.write_keys();
            self.events.push(Event::Focus(is_focused));
            if !is_focused {
                // SAFETY: no pointer.
                unsafe { ReleaseCapture() };
            }
            window.hold_mouse(&self.mouse, is_focused);
        }
        fn write_keys(&mut self) {
            // SAFETY: the buffers are larger than the lengths given, and the
            // flag 4 leaves the state of the keyboard as it is.
            let writes = |scan: u32| unsafe {
                let mut written = [0u16; 16];
                let key = MapVirtualKeyW(scan, 3); // MAPVK_VSC_TO_VK_EX
                let layout = GetKeyboardLayout(0);
                let none = [0u8; 256];
                let count = ToUnicodeEx(
                    key,
                    scan,
                    none.as_ptr(),
                    written.as_mut_ptr(),
                    15,
                    4,
                    layout,
                );
                (count > 0).then_some(written[0])
            };
            let layout = Layout {
                // SAFETY: no pointer.
                key: &|scan| unsafe { MapVirtualKeyW(scan, 1) }, // MAPVK_VSC_TO_VK
                writes: &writes,
            };
            self.events
                .extend(translate(&mem::take(&mut self.keys), &layout));
        }
    }
    fn moved(shown: [i32; 2], at: [i32; 2], last: [i32; 2]) -> Event {
        Event::Motion {
            at: shown.map(|v| v as f32),
            by: [at[0] - last[0], at[1] - last[1]].map(|v| v as f32),
            mask: buttons(),
            modifiers: modifiers(),
        }
    }

    fn check(frame: &Frame) -> Result<()> {
        ensure!(
            frame.pixels.len() == (WIDTH * HEIGHT) as usize,
            "expected a 320x180 frame"
        );
        if let Some(wav) = &frame.sound {
            // SND_MEMORY | SND_NODEFAULT. Synchronous playback keeps the
            // project-owned PCM buffer alive for the entire call.
            ensure!(
                unsafe { PlaySoundW(wav.as_ptr().cast(), ptr::null_mut(), 6) } != 0,
                "audio playback failed"
            );
        }
        Ok(())
    }

    pub fn play(mut step: impl FnMut(Vec<Event>) -> Result<Option<Frame>>) -> Result<()> {
        let Some(mut frame) = step(vec![])? else {
            return Ok(());
        };
        check(&frame)?;
        let window = Window::open()?;
        let mut gathered = Gathered::default();
        window.show_mouse(&frame.mouse);
        // SAFETY: this thread owns the window until the guard drops. All input
        // and game code runs outside the Win32 callback, including on errors.
        unsafe {
            ShowWindow(window.handle, 5); // SW_SHOW
            InvalidateRect(window.handle, ptr::null(), 0);
            let mut next = Instant::now();
            loop {
                let mut msg: Message = mem::zeroed();
                let mut pairs = false;
                // A mouse that moves never lets the queue get empty. A key stays
                // with its character.
                while (pairs || Instant::now() < next)
                    && PeekMessageW(&mut msg, window.handle, 0, 0, 1) != 0
                {
                    pairs = matches!(msg.id, WM_KEYDOWN | WM_SYSKEYDOWN);
                    gathered.add(&window, &msg);
                    match msg.id {
                        WM_PAINT => window.paint(&frame.pixels)?,
                        _ => {
                            TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                    for is_active in ACTIVATED.take() {
                        gathered.focus(&window, is_active);
                    }
                }
                let now = Instant::now();
                if now < next {
                    let left = (next - now).as_millis() as u32;
                    // QS_ALLINPUT, MWMO_INPUTAVAILABLE
                    MsgWaitForMultipleObjectsEx(0, ptr::null(), left, 0x4ff, 4);
                    continue;
                }
                next = (next + FRAME).max(now);
                gathered.write_keys();
                let Some(new) = step(mem::take(&mut gathered.events))? else {
                    return Ok(());
                };
                check(&new)?;
                if new.mouse != gathered.mouse {
                    let old = mem::replace(&mut gathered.mouse, new.mouse);
                    window.show_mouse(&new.mouse);
                    if old.mode != new.mouse.mode {
                        gathered.last = None;
                        window.hold_mouse(&new.mouse, gathered.is_focused);
                    }
                }
                if let Some(at) = new.warp
                    && new.mouse.mode != CAPTURED
                {
                    window.move_mouse(at.map(|v| v as i32));
                }
                if new.pixels != frame.pixels {
                    InvalidateRect(window.handle, ptr::null(), 0);
                }
                frame = new;
            }
        }
    }

    unsafe extern "system" fn procedure(hwnd: Handle, id: u32, w: usize, l: isize) -> isize {
        // Defer destruction to the owner even when Close arrives synchronously
        // inside a system menu or the title bar's modal loop.
        unsafe {
            match id {
                WM_CLOSE => {
                    PostMessageW(hwnd, EXIT, 0, 0);
                    0
                }
                WM_ACTIVATE => {
                    ACTIVATED.with(|a| a.borrow_mut().push(w & 0xffff != 0));
                    DefWindowProcW(hwnd, id, w, l)
                }
                WM_ACTIVATEAPP if w == 0 => {
                    ACTIVATED.with(|a| a.borrow_mut().push(false));
                    0
                }
                WM_SETCURSOR if l & 0xffff == 1 => {
                    SetCursor(CURSOR.get());
                    1
                }
                // Alt and F10 would wait for a menu.
                WM_SYSCOMMAND if w & 0xfff0 == SC_KEYMENU => 0,
                _ => DefWindowProcW(hwnd, id, w, l),
            }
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
                    style: 8, // CS_DBLCLKS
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

        /// Asks to know when the mouse leaves.
        fn follow_mouse(&self) {
            let mut track = Track {
                size: mem::size_of::<Track>() as u32,
                flags: 2, // TME_LEAVE
                window: self.handle,
                time: 0,
            };
            // SAFETY: the window is open, and the structure has its size.
            unsafe { TrackMouseEvent(&mut track) };
        }
        fn move_mouse(&self, mut at: [i32; 2]) {
            // SAFETY: the window is open.
            unsafe {
                ClientToScreen(self.handle, &mut at);
                SetCursorPos(at[0], at[1]);
            }
        }
        fn show_mouse(&self, mouse: &Mouse) {
            // The cursors of Windows for the shapes of Godot.
            const SHAPES: [u16; 17] = [
                32512, 32513, 32649, 32515, 32514, 32650, 32646, 32512, 32648, 32645, 32644, 32643,
                32642, 32646, 32645, 32644, 32651,
            ];
            let shape = usize::try_from(mouse.cursor).ok();
            let shape = shape.and_then(|i| SHAPES.get(i)).unwrap_or(&SHAPES[0]);
            // SAFETY: a number stands for a name, and the cursors of the system
            // are shared. The mouse keeps its cursor until it moves, if it is
            // over another window.
            unsafe {
                CURSOR.set(match mouse.is_shown() {
                    true => LoadCursorW(ptr::null_mut(), *shape as usize as *const u16),
                    false => ptr::null_mut(),
                });
                let mut at = [0; 2];
                GetCursorPos(&mut at);
                if WindowFromPoint(Point { x: at[0], y: at[1] }) == self.handle {
                    PostMessageW(self.handle, WM_SETCURSOR, 0, 1);
                }
            }
        }
        /// Keeps the mouse inside, or lets go of it.
        fn hold_mouse(&self, mouse: &Mouse, is_focused: bool) {
            // SAFETY: the window is open, and the rectangle is made of two points.
            unsafe {
                if !mouse.is_held() || !is_focused {
                    ClipCursor(ptr::null());
                    return;
                }
                let mut corners = [[0, 0], [WIDTH * SCALE, HEIGHT * SCALE]];
                for corner in &mut corners {
                    ClientToScreen(self.handle, corner);
                }
                ClipCursor(&corners);
            }
            if mouse.mode == CAPTURED {
                self.move_mouse(CENTER);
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
                ClipCursor(ptr::null());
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
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct Track {
        size: u32,
        flags: u32,
        window: Handle,
        time: u32,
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
        fn GetKeyState(key: i32) -> i16;
        fn MapVirtualKeyW(code: u32, kind: u32) -> u32;
        fn GetKeyboardLayout(thread: u32) -> Handle;
        fn ToUnicodeEx(
            key: u32,
            scan: u32,
            state: *const u8,
            written: *mut u16,
            size: i32,
            flags: u32,
            layout: Handle,
        ) -> i32;
        fn SetCapture(hwnd: Handle) -> Handle;
        fn ReleaseCapture() -> i32;
        fn TrackMouseEvent(track: *mut Track) -> i32;
        fn ScreenToClient(hwnd: Handle, at: *mut [i32; 2]) -> i32;
        fn ClientToScreen(hwnd: Handle, at: *mut [i32; 2]) -> i32;
        fn GetCursorPos(at: *mut [i32; 2]) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn WindowFromPoint(at: Point) -> Handle;
        fn SetCursor(cursor: Handle) -> Handle;
        fn ClipCursor(corners: *const [[i32; 2]; 2]) -> i32;
        fn TranslateMessage(msg: *const Message) -> i32;
        fn MsgWaitForMultipleObjectsEx(
            count: u32,
            handles: *const Handle,
            milliseconds: u32,
            wake: u32,
            flags: u32,
        ) -> u32;
        fn ShowWindow(hwnd: Handle, command: i32) -> i32;
        fn DestroyWindow(hwnd: Handle) -> i32;
        fn DefWindowProcW(hwnd: Handle, id: u32, w: usize, l: isize) -> isize;
        fn PostMessageW(hwnd: Handle, id: u32, w: usize, l: isize) -> i32;
        fn PeekMessageW(msg: *mut Message, hwnd: Handle, min: u32, max: u32, remove: u32) -> i32;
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
        use crate::gdscript::keys::find;

        fn raw(id: u32, code: u32, scan: u32, flags: u32) -> RawKey {
            let modifiers = Modifiers::default();
            let info = scan << 16 | flags;
            RawKey {
                id,
                code,
                info,
                modifiers,
            }
        }
        /// A French keyboard, where the key of `;` is at the place of `,`.
        fn french(raw: &[RawKey]) -> Vec<Key> {
            let layout = Layout {
                key: &|scan| match scan {
                    0x03 => 0x32,
                    _ => 0,
                },
                writes: &|scan| match scan {
                    0x03 => Some(0xe9),
                    0x10 => Some(u16::from(b'a')),
                    0x33 => Some(u16::from(b';')),
                    _ => None,
                },
            };
            let events = translate(raw, &layout).into_iter();
            events
                .map(|event| match event {
                    Event::Key(key) => key,
                    other => panic!("{other:?}"),
                })
                .collect()
        }

        #[test]
        fn a_key_has_its_code_its_place_and_what_it_writes() {
            let keys = french(&[
                raw(WM_KEYDOWN, 0x41, 0x10, 0),
                raw(WM_CHAR, 0x61, 0x10, 0),
                raw(WM_KEYDOWN, 0x41, 0x10, WAS_DOWN),
                raw(WM_CHAR, 0x61, 0x10, WAS_DOWN),
                raw(WM_KEYUP, 0x41, 0x10, WAS_DOWN),
                raw(WM_KEYDOWN, 0x32, 0x03, 0),
                raw(WM_CHAR, 0xe9, 0x03, 0),
                raw(WM_KEYDOWN, 0xbe, 0x33, 0),
            ]);
            let first = Key {
                pressed: true,
                code: find("A"),
                place: find("Q"),
                label: find("A"),
                unicode: 0x61,
                ..Default::default()
            };
            let echo = Key {
                echo: true,
                ..first.clone()
            };
            let up = Key {
                pressed: false,
                unicode: 0,
                ..first.clone()
            };
            assert_eq!(keys[..3], [first, echo, up]);
            let (accent, semicolon) = (&keys[3], &keys[4]);
            assert_eq!([accent.code, accent.place], [find("2"); 2]);
            assert_eq!([accent.label, accent.unicode], [0xc9, 0xe9]);
            assert_eq!(semicolon.code, find("Semicolon"));
            assert_eq!(semicolon.place, find("Comma"));
        }

        #[test]
        fn keys_on_both_sides_have_a_location() {
            let mut keys = [
                raw(WM_KEYDOWN, 0x10, 0x2a, 0),
                raw(WM_KEYDOWN, 0x10, 0x36, 0),
                raw(WM_KEYDOWN, 0x11, 0x1d, IS_EXTENDED),
                raw(WM_KEYDOWN, 0x0d, 0x1c, IS_EXTENDED),
                raw(WM_KEYDOWN, 0x28, 0x50, IS_EXTENDED),
            ];
            for key in &mut keys {
                key.modifiers.shift = true;
            }
            let keys = french(&keys);
            let of = |f: fn(&Key) -> i64| keys.iter().map(f).collect::<Vec<_>>();
            assert_eq!(of(|key| key.location), [1, 2, 2, 0, 0]);
            assert_eq!(
                of(|key| key.code),
                ["Shift", "Shift", "Ctrl", "Kp Enter", "Down"].map(find)
            );
            assert_eq!(
                of(|key| key.modifiers.shift.into()),
                [0, 0, 1, 1, 1],
                "a modifier doesn't modify itself"
            );
        }

        #[test]
        fn characters_without_a_key_are_presses() {
            let keys = french(&[
                raw(WM_KEYDOWN, 0x32, 0x03, 0),
                raw(WM_CHAR, 0x7e, 0x03, 0),
                raw(WM_CHAR, 0xe9, 0x03, 0),
                raw(WM_CHAR, 0xd83d, 0, 0),
                raw(WM_CHAR, 0xde00, 0, 0),
            ]);
            let written: Vec<_> = keys.iter().map(|key| key.unicode).collect();
            assert_eq!(written, [0x7e, 0xe9, 0x1f600]);
            assert!(keys.iter().all(|key| key.pressed && !key.echo));
            assert_eq!(keys[1].code, find("2"));
        }

        #[test]
        fn buttons_come_from_their_messages() {
            for (id, high, expected) in [
                (0x201, 0, (LEFT, true, false)),
                (0x202, 0, (LEFT, false, false)),
                (0x203, 0, (LEFT, true, true)),
                (0x204, 0, (RIGHT, true, false)),
                (0x208, 0, (MIDDLE, false, false)),
                (0x20b, 1, (THUMB_1, true, false)),
                (0x20c, 2, (THUMB_2, false, false)),
                (0x20d, 2, (THUMB_2, true, true)),
            ] {
                assert_eq!(button(id, high), Some(expected), "{id:x}");
            }
            for id in [WM_PAINT, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOUSEHWHEEL] {
                assert_eq!(button(id, 0), None, "{id:x}");
            }
        }

        #[test]
        fn malformed_start_frame_fails_before_opening_a_window() {
            let mut calls = 0;
            let result = play(|events| {
                calls += 1;
                assert!(events.is_empty());
                Ok(Some(Frame {
                    pixels: vec![],
                    sound: None,
                    mouse: Mouse::default(),
                    warp: None,
                }))
            });
            assert!(result.is_err());
            assert_eq!(calls, 1);
        }
    }
}
