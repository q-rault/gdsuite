//! Subset of Godot 4.8's generated gdextension_interface.h.
use std::ffi::{c_char, c_void};

pub type Proc = unsafe extern "C" fn();
pub type Lookup = unsafe extern "C" fn(*const c_char) -> Option<Proc>;
pub type Alloc = unsafe extern "C" fn(usize, u8) -> *mut c_void;
pub type Free = unsafe extern "C" fn(*mut c_void, u8);
type Callback = unsafe extern "C" fn(*mut c_void, i32);

pub const CORE: i32 = 0;

#[repr(C)]
#[derive(Default)]
pub struct Initialization {
    pub minimum_level: i32,
    pub userdata: *mut c_void,
    pub initialize: Option<Callback>,
    pub deinitialize: Option<Callback>,
}
