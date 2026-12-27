//! Runs inside stock Godot: shares finished images and reads the host's input.

#[cfg_attr(target_os = "macos", path = "background_macos.rs")]
#[cfg_attr(target_os = "linux", path = "background_linux.rs")]
#[cfg_attr(windows, path = "background_windows.rs")]
mod background;
#[cfg_attr(target_os = "macos", path = "copy_metal.rs")]
#[cfg_attr(any(target_os = "linux", windows), path = "copy_none.rs")]
mod copy;

use godot::classes::{Image, RenderingServer};
use godot::prelude::*;
use shared::SharedImage;
use shared::net::UnixStream;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

struct Extension;

#[gdextension]
unsafe impl ExtensionLibrary for Extension {}

#[derive(GodotClass)]
#[class(init, tool, base = RefCounted)]
struct Bridge {
    socket: Option<UnixStream>,
    pending: Vec<u8>,
    surfaces: Vec<SharedImage>,
    textures: Vec<copy::Texture>,
    writer: Option<Arc<Mutex<UnixStream>>>,
}

#[godot_api]
impl Bridge {
    #[func]
    fn connect_to(&mut self, path: GString) {
        // `background` has already done it, unless macOS did not load it early enough.
        if let Some(message) = background::check() {
            godot_warn!("{message}");
        }
        let socket = UnixStream::connect(path.to_string()).unwrap();
        self.writer = Some(Arc::new(Mutex::new(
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
        if shared::net::readable(socket, timeout_ms) {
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
                let texture = copy::texture(rd, &surface, width as u32, height as u32);
                out.push(texture.1);
                self.textures.push(texture);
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
        copy::announce(self.writer.as_ref().unwrap().clone(), slot);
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
