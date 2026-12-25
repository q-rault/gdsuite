//! Runs inside stock Godot: shares finished images and reads the host's input.

use godot::classes::rendering_device::{
    DataFormat, DriverResource, TextureSamples, TextureType, TextureUsageBits,
};
use godot::classes::{Image, RenderingServer};
use godot::prelude::*;
use objc2::{MainThreadMarker, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_io_surface::IOSurface;
use objc2_metal::{MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLTexture};
use std::io::{Read, Write};
use std::os::{fd::AsRawFd, unix::net::UnixStream};
use std::ptr::NonNull;

struct Extension;

#[gdextension]
unsafe impl ExtensionLibrary for Extension {}

#[derive(GodotClass)]
#[class(init, tool, base = RefCounted)]
struct Bridge {
    socket: Option<UnixStream>,
    pending: Vec<u8>,
    surfaces: Vec<Retained<IOSurface>>,
    textures: Vec<(Retained<ProtocolObject<dyn MTLTexture>>, Rid)>,
    writer: Option<std::sync::Arc<std::sync::Mutex<UnixStream>>>,
}

#[godot_api]
impl Bridge {
    #[func]
    fn connect_to(&mut self, path: GString) {
        // Only this preview establishes the workbench bridge. Stock Godot requests
        // foreground activation during startup, so apply our policy to its live app.
        if let Some(main_thread) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(main_thread);
            let changed = app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
            if !changed {
                godot_warn!("Could not hide the preview from the macOS Dock.");
            }
        }
        let socket = UnixStream::connect(path.to_string()).unwrap();
        self.writer = Some(std::sync::Arc::new(std::sync::Mutex::new(
            socket.try_clone().unwrap(),
        )));
        self.socket = Some(socket);
    }

    /// Sleeps until the host sends something, so waiting costs no CPU and
    /// input starts work at once. Returns whole lines.
    #[func]
    fn wait_input(&mut self, timeout_ms: i32) -> PackedStringArray {
        let Some(socket) = &mut self.socket else {
            return PackedStringArray::new();
        };
        let mut poll = libc::pollfd {
            fd: socket.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        if unsafe { libc::poll(&mut poll, 1, timeout_ms) } > 0 {
            let mut buffer = [0u8; 65536];
            let count = socket.read(&mut buffer).unwrap_or(0);
            if count == 0 {
                return ["quit"].into_iter().map(GString::from).collect();
            }
            self.pending.extend_from_slice(&buffer[..count]);
        }
        let Some(end) = self.pending.iter().rposition(|b| *b == b'\n') else {
            return PackedStringArray::new();
        };
        let lines: Vec<u8> = self.pending.drain(..=end).collect();
        String::from_utf8(lines)
            .unwrap()
            .lines()
            .map(GString::from)
            .collect()
    }

    /// Creates the ring. Only the Metal path needs RenderingDevice textures.
    #[func]
    fn make_surfaces(&mut self, width: i32, height: i32, metal: bool) -> Array<Rid> {
        self.release_surfaces();
        let mut rd = if metal {
            RenderingServer::singleton().get_rendering_device()
        } else {
            None
        };
        let mut line = format!("surfaces {width} {height}");
        let mut out = Array::new();
        for _ in 0..shared::SLOTS {
            let (surface, id) = shared::create_surface(width as u32, height as u32);
            line += &format!(" {id}");
            if let Some(rd) = &mut rd {
                let device = rd.get_driver_resource(DriverResource::LOGICAL_DEVICE, Rid::Invalid, 0)
                    as *mut ProtocolObject<dyn MTLDevice>;
                let texture = shared::surface_texture(
                    unsafe { &*device },
                    &surface,
                    width as u32,
                    height as u32,
                );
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
                out.push(rid);
                self.textures.push((texture, rid));
            } else {
                out.push(Rid::Invalid);
            }
            self.surfaces.push(surface);
        }
        self.send(&line);
        out
    }

    /// The public readback works with both OpenGL drivers and with Vulkan.
    #[func]
    fn copy_image(&self, slot: i64, mut image: Gd<Image>, at: Vector2i) -> bool {
        image.convert(godot::classes::image::Format::RGBA8);
        let size = image.get_size();
        let data = image.get_data();
        shared::write_rgba(
            &self.surfaces[slot as usize],
            (at.x as usize, at.y as usize),
            (size.x as usize, size.y as usize),
            data.as_slice(),
        )
    }

    #[func]
    fn image_ready(&mut self, slot: i64) {
        self.send(&format!("frame {slot}"));
    }

    /// Tells the host about an image once the GPU has finished it.
    #[func]
    fn announce(&mut self, slot: i64) {
        let rd = RenderingServer::singleton().get_rendering_device().unwrap();
        let queue = rd
            .clone()
            .get_driver_resource(DriverResource::COMMAND_QUEUE, Rid::Invalid, 0)
            as *mut ProtocolObject<dyn MTLCommandQueue>;
        let buffer = unsafe { &*queue }.commandBuffer().unwrap();
        let socket = self.writer.as_ref().unwrap().clone();
        let done = block2::RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
            let line = format!("frame {slot}\n");
            let _ = socket.lock().unwrap().write_all(line.as_bytes());
        });
        unsafe { buffer.addCompletedHandler(block2::RcBlock::as_ptr(&done)) };
        buffer.commit();
    }

    #[func]
    fn send_message(&mut self, payload: GString) {
        self.send(&format!("message {payload}"));
    }

    #[func]
    fn release_surfaces(&mut self) {
        if let Some(mut rd) = RenderingServer::singleton().get_rendering_device() {
            for (_, rid) in self.textures.drain(..) {
                rd.free_rid(rid);
            }
        }
        self.surfaces.clear();
    }

    fn send(&mut self, line: &str) {
        if let Some(writer) = &self.writer {
            let _ = writer
                .lock()
                .unwrap()
                .write_all(format!("{line}\n").as_bytes());
        }
    }
}
