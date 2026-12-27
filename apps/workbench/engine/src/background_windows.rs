//! Keeps the preview's own window out of the taskbar. The host ends the games
//! that the tests start, with a job object.

use godot::classes::DisplayServer;
use godot::classes::display_server::HandleType;
use godot::obj::Singleton;
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};

/// Hides the window, which `prepare.gd` already made minimized and without focus.
pub fn check() -> Option<String> {
    let window = DisplayServer::singleton().window_get_native_handle(HandleType::WINDOW_HANDLE);
    if window != 0 {
        // SAFETY: a window of this process, on its own thread.
        unsafe { ShowWindow(window as _, SW_HIDE) };
    }
    None
}
