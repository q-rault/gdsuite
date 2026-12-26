//! The path without a copy on macOS: Godot's Metal renderer writes into the shared images.

use godot::classes::rendering_device::{
    DataFormat, DriverResource, TextureSamples, TextureType, TextureUsageBits,
};
use godot::classes::{RenderingDevice, RenderingServer};
use godot::prelude::*;
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_metal::{MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLTexture};
use shared::net::UnixStream;
use std::io::Write;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};

/// The Metal texture of a shared image, kept as long as Godot's.
pub type Texture = (Retained<ProtocolObject<dyn MTLTexture>>, Rid);

pub fn texture(rd: &mut Gd<RenderingDevice>, surface: &shared::Surface, width: u32, height: u32) -> Texture {
    let device = rd.get_driver_resource(DriverResource::LOGICAL_DEVICE, Rid::Invalid, 0)
        as *mut ProtocolObject<dyn MTLDevice>;
    let texture = shared::surface_texture(unsafe { &*device }, surface, width, height);
    let rid = rd.texture_create_from_extension(
        TextureType::TYPE_2D,
        DataFormat::R8G8B8A8_UNORM,
        TextureSamples::SAMPLES_1,
        TextureUsageBits::CAN_COPY_TO_BIT | TextureUsageBits::SAMPLING_BIT,
        Retained::as_ptr(&texture) as u64,
        width as u64,
        height as u64,
        1,
        1,
    );
    (texture, rid)
}

/// Tells the host about an image once the GPU has finished it.
pub fn announce(socket: Arc<Mutex<UnixStream>>, slot: i64) {
    let rd = RenderingServer::singleton().get_rendering_device().unwrap();
    let queue = rd
        .clone()
        .get_driver_resource(DriverResource::COMMAND_QUEUE, Rid::Invalid, 0)
        as *mut ProtocolObject<dyn MTLCommandQueue>;
    let buffer = unsafe { &*queue }.commandBuffer().unwrap();
    let done = block2::RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
        let line = format!("frame {slot}\n");
        let _ = socket.lock().unwrap().write_all(line.as_bytes());
    });
    unsafe { buffer.addCompletedHandler(block2::RcBlock::as_ptr(&done)) };
    buffer.commit();
}
