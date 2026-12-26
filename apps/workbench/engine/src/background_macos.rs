//! Keeps Godot out of the way of the application the user is typing in.
//!
//! At startup, Godot gives itself a Dock icon, then takes the focus, before it
//! loads any extension. The host therefore also names this library in
//! `DYLD_INSERT_LIBRARIES`, so that it is there first and refuses both. Without
//! that variable, as for the user's own Godot, nothing changes.
//!
//! Godot first registers with macOS, then asks for its Dock icon. Refusing the second
//! is not enough: see `shared::without_dock_icon`, which prepares the first.
//!
//! It also ends the games that the tests start: see `GAME_LIMIT`.

use objc2::runtime::{AnyObject, Bool, Imp, Sel};
use objc2::{ClassType, MainThreadMarker, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use std::io::Write;
use std::os::unix::process::parent_id;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const INSERTED: &str = "DYLD_INSERT_LIBRARIES";

type SetPolicy = extern "C-unwind" fn(*mut AnyObject, Sel, NSApplicationActivationPolicy) -> Bool;
type Activate = extern "C-unwind" fn(*mut AnyObject, Sel, Bool);

static SET_POLICY: OnceLock<SetPolicy> = OnceLock::new();

/// How macOS loaded this library.
struct Loaded {
    /// `DYLD_INSERT_LIBRARIES` was in the environment.
    named: bool,
    /// Godot had not created its application yet.
    early: bool,
}
static LOADED: OnceLock<Loaded> = OnceLock::new();
/// The policy that Godot's application had before Godot chose one.
static REGISTERED: OnceLock<NSApplicationActivationPolicy> = OnceLock::new();

unsafe extern "C" {
    /// AppKit's own variable: null until the application exists.
    static NSApp: *mut AnyObject;
}

/// What explains a Dock icon, for the log.
fn evidence() -> String {
    let (named, early) = LOADED
        .get()
        .map_or((false, false), |loaded| (loaded.named, loaded.early));
    let registered = match REGISTERED.get() {
        Some(&NSApplicationActivationPolicy::Regular) => "an ordinary application",
        Some(&NSApplicationActivationPolicy::Accessory) => "an accessory",
        Some(_) => "a background process",
        None => "unknown, Godot's request was not seen",
    };
    format!(
        "{INSERTED} present: {named}, library loaded before the application: {early}, registered as: {registered}"
    )
}

/// Keeps the message for the test that runs, if any.
fn report(message: &str) {
    if let Some(path) = std::env::var_os(shared::DOCK_REPORT)
        && let Ok(mut file) = std::fs::File::options()
            .create(true)
            .append(true)
            .open(path)
    {
        let _ = file.write_all(format!("{message}\n").as_bytes());
    }
}

/// Takes the Dock icon away if Godot has one now, and says why it had it.
pub fn check() -> Option<String> {
    let app = &NSApplication::sharedApplication(MainThreadMarker::new()?);
    if app.activationPolicy() == NSApplicationActivationPolicy::Accessory {
        return None;
    }
    let focus = if app.isActive() { " and the focus" } else { "" };
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let message = format!("{}{focus}. {}", shared::DOCK_ICON, evidence());
    report(&message);
    Some(message)
}

extern "C-unwind" fn set_policy(
    app: *mut AnyObject,
    selector: Sel,
    _: NSApplicationActivationPolicy,
) -> Bool {
    // Safety: Godot calls this method on its own application.
    let before: NSApplicationActivationPolicy = unsafe { msg_send![app, activationPolicy] };
    if REGISTERED.set(before).is_ok() && before == NSApplicationActivationPolicy::Regular {
        let message = format!("{} while it started. {}", shared::DOCK_ICON, evidence());
        report(&message);
        eprintln!("{message}");
    }
    match SET_POLICY.get() {
        Some(original) => original(app, selector, NSApplicationActivationPolicy::Accessory),
        None => Bool::NO,
    }
}

/// Kills this process and those it started, once `parent` is gone or time is up.
/// A test that is killed cannot stop its game itself. Does nothing unless this
/// process leads its group, which otherwise holds the editor or a terminal.
fn end_with_parent(parent: u32, limit: Duration) {
    // Safety: this call only reads.
    let group = unsafe { libc::getpgrp() };
    if group as u32 != std::process::id() {
        return;
    }
    let started = Instant::now();
    std::thread::spawn(move || {
        while parent > 1 && parent_id() == parent && started.elapsed() < limit {
            std::thread::sleep(Duration::from_millis(250));
        }
        // Safety: the group checked above, by its number, then this process: it
        // may have moved to another group since, which must not be touched.
        unsafe {
            libc::kill(-group, libc::SIGKILL);
            libc::kill(group, libc::SIGKILL);
        }
    });
}

extern "C-unwind" fn activate(_: *mut AnyObject, _: Sel, _: Bool) {}

// dyld runs this before Godot's own `main`.
#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static START: extern "C" fn() = {
    extern "C" fn start() {
        let named = std::env::var_os(INSERTED).is_some();
        // Safety: this only reads the pointer.
        let early = unsafe { NSApp.is_null() };
        let _ = LOADED.set(Loaded { named, early });
        if !named {
            return;
        }
        shared::without_dock_icon();
        // Safety: no other thread runs yet. What Godot starts must not inherit it.
        unsafe { std::env::remove_var(INSERTED) };
        let limit = std::env::var(shared::GAME_LIMIT).ok();
        // Safety: as above.
        unsafe { std::env::remove_var(shared::GAME_LIMIT) };
        if let Some(seconds) = limit.and_then(|seconds| seconds.parse().ok()) {
            end_with_parent(parent_id(), Duration::from_secs(seconds));
        }
        let class = NSApplication::class();
        // Safety: both functions have the signature of the method they replace.
        unsafe {
            if let Some(method) = class.instance_method(sel!(setActivationPolicy:)) {
                let original = method.implementation();
                let _ = SET_POLICY.set(std::mem::transmute::<Imp, SetPolicy>(original));
                method.set_implementation(std::mem::transmute::<SetPolicy, Imp>(set_policy));
            }
            if let Some(method) = class.instance_method(sel!(activateIgnoringOtherApps:)) {
                method.set_implementation(std::mem::transmute::<Activate, Imp>(activate));
            }
        }
    }
    start
};
