#[path = "../extension/src/abi.rs"]
mod abi;

use abi::*;
use libloading::Library;
use std::ffi::{CStr, c_char, c_void};

type Entry = unsafe extern "C" fn(Lookup, *mut c_void, *mut Initialization) -> u8;
// The pinned tools build reaches EDITOR even for a headless game.
const EDITOR: i32 = 3;

unsafe extern "C" fn allocate(bytes: usize, pad: u8) -> *mut c_void {
    if pad != 0 {
        return std::ptr::null_mut();
    }
    unsafe { libc::malloc(bytes) }
}

unsafe extern "C" fn release(data: *mut c_void, pad: u8) {
    if pad == 0 {
        unsafe { libc::free(data) };
    }
}

unsafe extern "C" fn lookup(name: *const c_char) -> Option<Proc> {
    // Each caller restores the named signature before calling the procedure.
    match unsafe { CStr::from_ptr(name) }.to_bytes() {
        b"mem_alloc2" => Some(unsafe { std::mem::transmute::<Alloc, Proc>(allocate) }),
        b"mem_free2" => Some(unsafe { std::mem::transmute::<Free, Proc>(release) }),
        _ => None,
    }
}

/// Load an explicitly selected, trusted extension with a CORE entry point.
pub fn run(path: &std::path::Path, symbol: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    // SAFETY: only run with the trusted trial DLL. Keep the module and its
    // opaque library token alive through the final callback.
    let library = unsafe { Library::new(std::fs::canonicalize(path)?)? };
    let entry = unsafe { library.get::<Entry>(symbol)? };
    let mut token = 0u8;
    let mut init = Initialization::default();
    if unsafe { entry(lookup, (&raw mut token).cast(), &mut init) } == 0 {
        return Err("extension rejected host".into());
    }
    if init.minimum_level != CORE || init.userdata.is_null() {
        return Err("expected CORE probe with userdata".into());
    }
    let start = init.initialize.ok_or("missing initialize")?;
    let stop = init.deinitialize.ok_or("missing deinitialize")?;
    for level in CORE..=EDITOR {
        unsafe { start(init.userdata, level) };
    }
    for level in (CORE..=EDITOR).rev() {
        unsafe { stop(init.userdata, level) };
    }
    library.close()?;
    Ok(())
}
