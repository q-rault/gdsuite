//! Keeps the Godot that the editor starts, and the tests, out of the Dock.

use crate::GAME_LIMIT;
use objc2_core_foundation::{CFBundle, CFMutableDictionary, CFString};
use objc2_foundation::{NSBundle, NSString};
use std::path::Path;
use std::process::Command;

/// Starts this Godot without a Dock icon and without taking the focus.
/// `library` is the engine library: its `background` module does the work.
pub fn in_background(command: &mut Command, godot: &Path, library: &Path) {
    command.env("DYLD_INSERT_LIBRARIES", library);
    // Only the launcher of the test build sets it, after this.
    command.env_remove(GAME_LIMIT);
    // Godot also forces itself in front when it is not started as an application.
    if let Some(bundle) = godot.ancestors().nth(3)
        && let Some(bundle) =
            NSBundle::bundleWithPath(&NSString::from_str(&bundle.to_string_lossy()))
        && let Some(identifier) = bundle.bundleIdentifier()
    {
        command.env("__CFBundleIdentifier", identifier.to_string());
    }
}

/// Declares this process as an application without a Dock icon, like `LSUIElement`
/// in an `Info.plist`. To call before anything creates its `NSApplication`.
///
/// Changing the activation policy afterwards is not enough: macOS has already begun
/// to register an ordinary application, and may finish after the change and undo it.
pub fn without_dock_icon() {
    let Some(information) = CFBundle::main_bundle().and_then(|bundle| bundle.info_dictionary())
    else {
        return;
    };
    let (key, value) = (
        CFString::from_static_str("LSUIElement"),
        CFString::from_static_str("1"),
    );
    // Safety: the dictionary of the main bundle is a mutable one, which AppKit reads
    // when it registers the application. It retains both strings.
    unsafe {
        let information = &*(&raw const *information).cast::<CFMutableDictionary>();
        CFMutableDictionary::set_value(
            Some(information),
            (&raw const *key).cast(),
            (&raw const *value).cast(),
        );
    }
}

/// The preview stops by itself when its socket closes.
pub fn end_with_this(_: &std::process::Child) {}
