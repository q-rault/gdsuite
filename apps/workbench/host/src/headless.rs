//! The editor without a window: GPUI's test platform with the system's fonts and
//! renderer. The end-to-end tests run this way unless they ask for windows,
//! and `session` drives such an editor from outside.

use gpui::{App, AppContext as _, Context, Entity, HeadlessAppContext, Pixels, Render, Size, Window, WindowHandle};
use crate::layout_check::Ink;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Between two looks at what Godot and the timers bring. The tests check their conditions every 50 ms.
const PAUSE: Duration = Duration::from_millis(4);
/// Between two pictures for `WORKBENCH_PICTURES`: they show at most this long before a failure.
const PICTURE: Duration = Duration::from_secs(2);

pub(crate) struct Host<V> {
    pub(crate) cx: HeadlessAppContext,
    pub(crate) window: WindowHandle<V>,
    pub(crate) root: Entity<V>,
    /// The texts that the window paints, when a session may ask for them.
    pub(crate) ink: Option<Ink>,
    last: Instant,
    /// Where to keep the last picture of the window, and when it was taken: a test that
    /// fails, or that is stopped, has no window left to show.
    picture: Option<(std::path::PathBuf, Instant)>,
}

impl<V: Render + 'static> Host<V> {
    pub(crate) fn new(room: Size<Pixels>, ink: Option<Ink>, prepare: impl FnOnce(&mut App), view: impl FnOnce(&mut Window, &mut Context<V>) -> V) -> Self {
        let platform = gpui_platform::current_platform(true);
        crate::system::stay_hidden();
        crate::verify_text_pixels(platform.as_ref());
        let fonts = platform.text_system();
        let fonts = if let Some(ink) = &ink { ink.fonts(fonts) } else { fonts };
        let paints = ink.clone();
        let mut cx = HeadlessAppContext::with_platform(fonts, Arc::new(crate::icons::Assets), move || {
            let renderer = crate::system::headless_renderer()?;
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
        Self { cx, window, root: root.expect("the window has a view"), ink, last: Instant::now(), picture: picture() }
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

    fn keep_picture(&mut self) {
        let Some((path, taken)) = &mut self.picture else { return };
        if taken.elapsed() < PICTURE {
            return;
        }
        *taken = Instant::now();
        // The other name keeps the last picture whole if the test is stopped now.
        let half = path.with_extension("half.png");
        if let Ok(Ok(image)) = self.cx.update_window(self.window.into(), |_, window, _| window.render_to_image())
            && image.save(&half).is_ok()
        {
            let _ = std::fs::rename(&half, path);
        }
    }

    /// Until the view closes its own window. This ends the process: GPUI's
    /// scheduler for tests would complain about the tasks left behind.
    pub(crate) fn run(mut self, ended: &str) -> ! {
        while self.open() {
            self.pump();
            self.keep_picture();
        }
        crate::verify::mark("ended");
        crate::demo::finish();
        println!("{ended}");
        std::process::exit(0);
    }
}

fn picture() -> Option<(std::path::PathBuf, Instant)> {
    let folder = std::env::var_os("WORKBENCH_PICTURES").filter(|folder| !folder.is_empty())?;
    Some((std::path::Path::new(&folder).join("editor.png"), Instant::now()))
}
