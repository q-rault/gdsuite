//! Where Godot does not draw with Metal, `engine.gd` reads each image back and
//! `Bridge::copy_image` writes it: none of this is called.

use godot::classes::RenderingDevice;
use godot::prelude::*;
use shared::net::UnixStream;
use std::sync::{Arc, Mutex};

pub type Texture = ((), Rid);

pub fn texture(_: &mut Gd<RenderingDevice>, _: &shared::Surface, _: u32, _: u32) -> Texture {
    unreachable!("only with Metal")
}

pub fn announce(_: Arc<Mutex<UnixStream>>, _: i64) {
    unreachable!("only with Metal")
}
