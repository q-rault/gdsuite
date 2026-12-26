//! The editor without a window: GPUI's test platform with macOS's fonts and
//! renderer. The end-to-end tests run this way unless they ask for windows,
//! and `session` drives such an editor from outside.

use gpui::{App, AppContext as _, Context, Entity, HeadlessAppContext, Pixels, Render, Size, Window, WindowHandle};
use objc2::{class, msg_send, runtime::AnyObject};
use crate::layout_check::Ink;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Between two looks at what Godot and the timers bring. The tests check their conditions every 50 ms.
const PAUSE: Duration = Duration::from_millis(4);

pub(crate) struct Host<V> {
    pub(crate) cx: HeadlessAppContext,
    pub(crate) window: WindowHandle<V>,
    pub(crate) root: Entity<V>,
    /// The texts that the window paints, when a session may ask for them.
    pub(crate) ink: Option<Ink>,
    last: Instant,
}

impl<V: Render + 'static> Host<V> {
    pub(crate) fn new(room: Size<Pixels>, ink: Option<Ink>, prepare: impl FnOnce(&mut App), view: impl FnOnce(&mut Window, &mut Context<V>) -> V) -> Self {
        let platform = gpui_platform::current_platform(true);
        // The Projet panel asks AppKit for the keys held, which would give a Dock icon:
        // GPUI sets no policy without a window. SAFETY: this is the main thread; 1 is Accessory.
        unsafe {
            let application: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let _: bool = msg_send![application, setActivationPolicy: 1isize];
        }
        crate::verify_text_pixels(platform.as_ref());
        let fonts = platform.text_system();
        let fonts = if let Some(ink) = &ink { ink.fonts(fonts) } else { fonts };
        let paints = ink.clone();
        let mut cx = HeadlessAppContext::with_platform(fonts, Arc::new(crate::icons::Assets), move || {
            let renderer = gpui_platform::current_headless_renderer()?;
            Ok(renderer.map(|renderer| if let Some(ink) = &paints { ink.renderer(renderer) } else { renderer }))
        });
        // Godot, the analyzer and Git answer from their own threads.
        cx.allow_parking();
        cx.update(prepare);
        let mut root = None;
        let window = cx
            .open_window(room, |window, cx| {
                let entity = cx.new(|cx| view(window, cx));
                root = Some(entity.clone());
                entity
            })
            .expect("the test platform opens a window");
        Self { cx, window, root: root.expect("the window has a view"), ink, last: Instant::now() }
    }

    pub(crate) fn open(&mut self) -> bool {
        self.cx.update(|cx| !cx.windows().is_empty())
    }

    /// Runs what is ready, with the clock of the tests kept at the real time.
    pub(crate) fn pump(&mut self) {
        std::thread::sleep(PAUSE);
        self.catch_up();
    }

    pub(crate) fn catch_up(&mut self) {
        self.cx.run_until_parked();
        let now = Instant::now();
        self.cx.advance_clock(now - std::mem::replace(&mut self.last, now));
        self.cx.run_until_parked();
    }

    /// Until the view closes its own window. This ends the process: GPUI's
    /// scheduler for tests would complain about the tasks left behind.
    pub(crate) fn run(mut self, ended: &str) -> ! {
        while self.open() {
            self.pump();
        }
        crate::verify::mark("ended");
        crate::demo::finish();
        println!("{ended}");
        std::process::exit(0);
    }
}
