mod abi;

use abi::*;
use std::ffi::c_void;

struct State {
    free: Free,
    next: i32,
}

/// # Safety
/// The caller must implement the Godot 4.8 entry ABI and keep its procedures
/// valid until the last shutdown callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn probe_init(
    lookup: Lookup,
    library: *mut c_void,
    out: *mut Initialization,
) -> u8 {
    if library.is_null() || out.is_null() {
        return 0;
    }
    // SAFETY: the interface names specify these exact function signatures.
    let Some(alloc) = (unsafe { lookup(c"mem_alloc2".as_ptr()) }) else {
        return 0;
    };
    let Some(free) = (unsafe { lookup(c"mem_free2".as_ptr()) }) else {
        return 0;
    };
    let alloc = unsafe { std::mem::transmute::<Proc, Alloc>(alloc) };
    let free = unsafe { std::mem::transmute::<Proc, Free>(free) };
    let state = unsafe { alloc(size_of::<State>(), 0) }.cast::<State>();
    if state.is_null() {
        return 0;
    }
    // The host passes this allocation back unchanged through CORE shutdown.
    unsafe {
        state.write(State { free, next: CORE });
        out.write(Initialization {
            minimum_level: CORE,
            userdata: state.cast(),
            initialize: Some(start),
            deinitialize: Some(stop),
        });
    }
    println!("probe allocated");
    1
}

unsafe extern "C" fn start(data: *mut c_void, level: i32) {
    let state = unsafe { &mut *data.cast::<State>() };
    println!("start {level} expected {}", state.next);
    state.next += 1;
}

unsafe extern "C" fn stop(data: *mut c_void, level: i32) {
    let state = unsafe { &mut *data.cast::<State>() };
    state.next -= 1;
    println!("stop {level} expected {}", state.next);
    if level == CORE {
        unsafe { (state.free)(data, 0) };
        println!("probe freed");
    }
}

/// An entry point that asks for a function no version has, then starts.
///
/// # Safety
///
/// As [`probe_init`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn probe_asks(
    lookup: Lookup,
    library: *mut c_void,
    out: *mut Initialization,
) -> u8 {
    let found = unsafe { lookup(c"probe_nothing".as_ptr()) };
    println!("found: {}", found.is_some());
    unsafe { probe_init(lookup, library, out) }
}
/// An entry point that refuses to start.
#[unsafe(no_mangle)]
pub extern "C" fn probe_refuses() -> u8 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_char;

    #[test]
    fn missing_procedures_reject_the_host_before_registering_callbacks() {
        unsafe extern "C" fn missing(_: *const c_char) -> Option<Proc> {
            None
        }
        let mut token = 0u8;
        let mut init = Initialization::default();
        let result = unsafe { probe_init(missing, (&raw mut token).cast(), &mut init) };
        assert_eq!(result, 0);
        assert!(init.initialize.is_none() && init.deinitialize.is_none());
    }
}
