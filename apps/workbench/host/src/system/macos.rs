//! What the editor asks of macOS directly.

use crate::dimmed::Cover;
use gpui::{Bounds, Context, NativeView, Pixels, Window};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{Encoding, RefEncode, class, msg_send};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_io_surface::IOSurface;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}

/// The native view over the window, where Godot's images show without a copy.
pub(crate) type View = NativeView;

pub(crate) struct Layer(Retained<AnyObject>);
// Core Animation layer contents are updated inside a transaction by the receiver thread.
unsafe impl Send for Layer {}

impl Clone for Layer {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

pub(crate) fn view<T>(window: &mut Window, cx: &mut Context<T>) -> Result<(View, Layer), String> {
    let (view, layer) = unsafe {
        let view: Retained<AnyObject> = msg_send![class!(NSView), new];
        let layer: Retained<AnyObject> = msg_send![class!(CALayer), new];
        let gravity = objc2_foundation::NSString::from_str("resize");
        let _: () = msg_send![&*layer, setContentsGravity: &*gravity];
        // Godot leaves alpha at zero behind the sky. The 3D view is always opaque.
        let _: () = msg_send![&*layer, setOpaque: true];
        let _: () = msg_send![&*view, setLayer: &*layer];
        let _: () = msg_send![&*view, setWantsLayer: true];
        (view, Layer(layer))
    };
    let native = unsafe { NativeView::new(NonNull::from(&*view).cast(), window, cx) }.map_err(|error| error.to_string())?;
    Ok((native, layer))
}

pub(crate) fn show(layer: &Layer, image: &IOSurface) {
    unsafe {
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction), setDisableActions: true];
        let _: () = msg_send![&*layer.0, setContents: image];
        let _: () = msg_send![class!(CATransaction), commit];
        let _: () = msg_send![class!(CATransaction), flush];
    }
}

/// The image that shows, for the tests.
pub(crate) fn shown(layer: &Layer) -> Option<shared::SharedImage> {
    // SAFETY: only `show` sets the contents, to such an image.
    unsafe { msg_send![&*layer.0, contents] }
}

#[repr(C)]
struct CGColor([u8; 0]);

// SAFETY: Core Graphics declares CGColorRef as a pointer to this opaque struct.
unsafe impl RefEncode for CGColor {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
}

/// The parts of a view of this size around `hole`, from its top left corner.
fn around(size: [f64; 2], hole: [f64; 4]) -> [[f64; 4]; 4] {
    let [width, height] = size;
    let clamp = |value: f64, end: f64| value.clamp(0., end);
    let (left, top) = (clamp(hole[0], width), clamp(hole[1], height));
    let (right, bottom) = (clamp(hole[0] + hole[2], width), clamp(hole[1] + hole[3], height));
    [[0., 0., width, top], [0., bottom, width, height - bottom], [0., top, left, bottom - top], [right, top, width - right, bottom - top]]
}

/// Makes a hole in the view, for what floats over it.
pub(crate) fn cut(layer: &Layer, view: Bounds<Pixels>, cover: Option<(Bounds<Pixels>, Cover)>) {
    let number = |value: Pixels| f64::from(f32::from(value));
    // SAFETY: the layers are made and kept by Core Animation on the window's thread.
    unsafe {
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction), setDisableActions: true];
        let mask: Option<Retained<AnyObject>> = cover.map(|(dialog, cover)| {
            let size = [number(view.size.width), number(view.size.height)];
            let hole = [
                number(dialog.origin.x - view.origin.x),
                number(dialog.origin.y - view.origin.y),
                number(dialog.size.width),
                number(dialog.size.height),
            ];
            let mask: Retained<AnyObject> = msg_send![class!(CALayer), layer];
            let _: () = msg_send![&*mask, setFrame: NSRect::new(NSPoint::new(0., 0.), NSSize::new(size[0], size[1]))];
            let black: Retained<AnyObject> = msg_send![class!(NSColor), blackColor];
            let flipped: bool = msg_send![&*layer.0, contentsAreFlipped];
            let half: Retained<AnyObject> = msg_send![&*black, colorWithAlphaComponent: 0.5f64];
            let inside = (cover == Cover::Drop).then_some((hole, &half));
            for ([x, y, width, height], color) in around(size, hole).map(|part| (part, &black)).into_iter().chain(inside) {
                let color: *const CGColor = msg_send![&**color, CGColor];
                let part: Retained<AnyObject> = msg_send![class!(CALayer), layer];
                // Core Animation counts from the bottom, unless a view above says otherwise.
                let y = if flipped { y } else { size[1] - y - height };
                let _: () = msg_send![&*part, setFrame: NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))];
                let _: () = msg_send![&*part, setBackgroundColor: color];
                let _: () = msg_send![&*mask, addSublayer: &*part];
            }
            mask
        });
        let _: () = msg_send![&*layer.0, setMask: mask.as_deref()];
        let _: () = msg_send![&*layer.0, setOpacity: if cover.is_some_and(|(_, cover)| cover == Cover::Dialog) { 0.5f32 } else { 1. }];
        let _: () = msg_send![class!(CATransaction), commit];
    }
}

/// For the tests: whether the view has its hole.
pub(crate) fn is_dimmed(layer: &Layer) -> bool {
    // SAFETY: as above.
    let mask: Option<Retained<AnyObject>> = unsafe { msg_send![&*layer.0, mask] };
    mask.is_some()
}

/// The key code of the event macOS is sending: where the key is, whatever the layout prints on it.
pub(crate) fn key_code() -> Option<u16> {
    use objc2::{class, msg_send, runtime::AnyObject};
    // On the main thread, during a key event. Other events have no key code.
    unsafe {
        let application: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let event: *mut AnyObject = msg_send![application, currentEvent];
        if event.is_null() {
            return None;
        }
        let kind: usize = msg_send![event, type];
        matches!(kind, 10 | 12).then(|| msg_send![event, keyCode])
    }
}

/// Tells macOS's input method to drop its composition, which the editor
/// already kept as text. GPUI does the same when a click ends a composition.
pub(crate) fn discard_marked_text(window: &Window) {
    use objc2::{msg_send, runtime::AnyObject};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else { return };
    unsafe {
        let view: &AnyObject = appkit.ns_view.cast().as_ref();
        let context: *mut AnyObject = msg_send![view, inputContext];
        if let Some(context) = context.as_ref() {
            let _: () = msg_send![context, discardMarkedText];
        }
    }
}

pub(crate) fn trash(file: &Path) -> io::Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let text = file.to_str().ok_or_else(|| io::Error::other("Ce nom n’est pas du texte."))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|error| io::Error::other(error.localizedDescription().to_string()))
}

/// Where the applications of this user keep their files.
pub(crate) fn support(home: &Path) -> PathBuf {
    home.join("Library/Application Support")
}

/// A folder with a short path that the system gives to this user alone: /var/folders/…/0. The
/// temporary one beside it is emptied after a few days, and an editor may stay open longer.
pub(crate) fn short_folder() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut path = vec![0u8; 1024];
    // SAFETY: the system writes at most this length, its final zero included.
    let length = unsafe { libc::confstr(libc::_CS_DARWIN_USER_DIR, path.as_mut_ptr().cast(), path.len()) };
    if length < 2 || length > path.len() {
        return None;
    }
    path.truncate(length - 1);
    Some(std::ffi::OsString::from_vec(path).into())
}

/// The projects that Godot's own list knows.
pub(crate) fn godot_projects(home: &Path) -> PathBuf {
    support(home).join("Godot/projects.cfg")
}

pub(crate) fn logs(home: &Path) -> PathBuf {
    home.join("Library/Logs/GDSuite Workbench")
}

/// No Dock icon, for a process that never has a window.
#[cfg(feature = "testing")]
pub(crate) fn stay_hidden() {
    // The Projet panel asks AppKit for the keys held, which would give a Dock icon:
    // GPUI sets no policy without a window. SAFETY: this is the main thread; 1 is Accessory.
    unsafe {
        let application: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![application, setActivationPolicy: 1isize];
    }
}

#[cfg(feature = "testing")]
pub(crate) use gpui_platform::current_headless_renderer as headless_renderer;

#[cfg(test)]
mod tests {
    use super::around;

    #[test]
    fn the_view_shows_around_the_dialog_only() {
        let area = |parts: [[f64; 4]; 4]| parts.iter().map(|part| part[2] * part[3]).sum::<f64>();
        assert_eq!(area(around([100., 50.], [20., 10., 30., 20.])), 5000. - 600.);
        assert_eq!(area(around([100., 50.], [-10., -10., 30., 20.])), 5000. - 200.);
        assert_eq!(area(around([100., 50.], [200., 0., 30., 20.])), 5000.);
    }
}
