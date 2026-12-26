//! Keeps Godot out of the way of the application the user is typing in.
//!
//! At startup, Godot gives itself a Dock icon, then takes the focus, before it
//! loads any extension. The host therefore also names this library in
//! `DYLD_INSERT_LIBRARIES`, so that it is there first and refuses both. Without
//! that variable, as for the user's own Godot, nothing changes.

use objc2::runtime::{AnyObject, Bool, Imp, Sel};
use objc2::{ClassType, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use std::sync::OnceLock;

const INSERTED: &str = "DYLD_INSERT_LIBRARIES";

type SetPolicy = extern "C-unwind" fn(*mut AnyObject, Sel, NSApplicationActivationPolicy) -> Bool;
type Activate = extern "C-unwind" fn(*mut AnyObject, Sel, Bool);

static SET_POLICY: OnceLock<SetPolicy> = OnceLock::new();

extern "C-unwind" fn set_policy(
    app: *mut AnyObject,
    selector: Sel,
    _: NSApplicationActivationPolicy,
) -> Bool {
    match SET_POLICY.get() {
        Some(original) => original(app, selector, NSApplicationActivationPolicy::Accessory),
        None => Bool::NO,
    }
}

extern "C-unwind" fn activate(_: *mut AnyObject, _: Sel, _: Bool) {}

// dyld runs this before Godot's own `main`.
#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static START: extern "C" fn() = {
    extern "C" fn start() {
        if std::env::var_os(INSERTED).is_none() {
            return;
        }
        // Safety: no other thread runs yet. What Godot starts must not inherit it.
        unsafe { std::env::remove_var(INSERTED) };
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
