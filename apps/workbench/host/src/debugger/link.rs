//! The connection of a launched game. As in Godot, the editor listens and the
//! game connects (`--remote-debug`), then both send packets: a `u32` size and
//! an array of a message, a thread and the arguments.

use super::variant::{self, Value};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

/// Godot's own limit for a packet.
const LARGEST: usize = 8 << 20;

pub enum Event {
    Connected,
    Message { name: String, thread: i64, data: Vec<Value> },
    Closed,
}

pub struct Link {
    pub port: u16,
    pub events: Receiver<Event>,
    stream: Arc<Mutex<Option<TcpStream>>>,
    closed: Arc<AtomicBool>,
}

impl Link {
    /// Waits for one game, on a free port that only this computer reaches.
    pub fn open() -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let (sender, events) = mpsc::channel();
        let link = Self { port, events, stream: Arc::default(), closed: Arc::default() };
        let (stream, closed) = (link.stream.clone(), link.closed.clone());
        thread::spawn(move || {
            if let Some(game) = accept(&listener, &closed) {
                drop(listener);
                let _ = follow(game, &stream, &closed, &sender);
                let _ = sender.send(Event::Closed);
            }
        });
        Ok(link)
    }

    /// Sends a command to a thread of the game.
    pub fn send(&self, name: &str, thread: i64, data: Vec<Value>) -> bool {
        let mut stream = self.stream.lock().unwrap();
        let Some(game) = stream.as_mut() else { return false };
        let mut packet = vec![0; 4];
        variant::encode(&vec![name.into(), Value::Int(thread), data.into()].into(), &mut packet);
        let size = (packet.len() - 4) as u32;
        packet[..4].copy_from_slice(&size.to_le_bytes());
        game.write_all(&packet).is_ok()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        if let Some(game) = self.stream.lock().unwrap().take() {
            let _ = game.shutdown(Shutdown::Both);
        }
    }
}

fn accept(listener: &TcpListener, closed: &AtomicBool) -> Option<TcpStream> {
    while !closed.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((game, _)) => return Some(game),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(5)),
            Err(_) => return None,
        }
    }
    None
}

fn follow(mut game: TcpStream, stream: &Mutex<Option<TcpStream>>, closed: &AtomicBool, events: &Sender<Event>) -> io::Result<()> {
    game.set_nonblocking(false)?;
    game.set_nodelay(true)?;
    // A game that no longer reads must not freeze the editor.
    game.set_write_timeout(Some(Duration::from_millis(200)))?;
    *stream.lock().unwrap() = Some(game.try_clone()?);
    if closed.load(Ordering::Relaxed) || events.send(Event::Connected).is_err() {
        return Ok(());
    }
    let mut packet = Vec::new();
    loop {
        let mut size = [0; 4];
        game.read_exact(&mut size)?;
        let size = u32::from_le_bytes(size) as usize;
        if size > LARGEST {
            return Err(io::ErrorKind::InvalidData.into());
        }
        packet.resize(size, 0);
        game.read_exact(&mut packet)?;
        if let Some(event) = message(&packet)
            && events.send(event).is_err()
        {
            return Ok(());
        }
    }
}

/// A message this editor uses. The others stay out of its queue: the game also
/// sends its output, which already comes from its pipes.
fn message(packet: &[u8]) -> Option<Event> {
    let Value::Array { items, .. } = variant::decode(packet)? else { return None };
    let [Value::Text(_, name), Value::Int(thread), Value::Array { items: data, .. }] = <[Value; 3]>::try_from(items).ok()? else { return None };
    let used = matches!(
        name.as_str(),
        "debug_enter" | "debug_exit" | "stack_dump" | "stack_frame_vars" | "stack_frame_var" | "scene:inspect_objects" | "remote_selection_invalidated"
            | "scene:scene_tree" | "evaluation_return" | "servers:function_signature" | "servers:profile_frame" | "performance:profile_frame"
    );
    used.then_some(Event::Message { name, thread, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exchanges_packets_with_a_game() {
        let link = Link::open().unwrap();
        assert!(!link.send("break", 1, Vec::new()), "no game yet");
        let mut game = TcpStream::connect((Ipv4Addr::LOCALHOST, link.port)).unwrap();
        let next = || link.events.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(next(), Event::Connected));
        for name in ["output", "debug_exit"] {
            let mut packet = vec![0; 4];
            variant::encode(&vec![name.into(), Value::Int(3), Vec::new().into()].into(), &mut packet);
            let size = (packet.len() - 4) as u32;
            packet[..4].copy_from_slice(&size.to_le_bytes());
            game.write_all(&packet).unwrap();
        }
        assert!(matches!(next(), Event::Message { name, thread: 3, .. } if name == "debug_exit"), "the output is left out");
        assert!(link.send("step", 3, Vec::new()));
        let mut size = [0; 4];
        game.read_exact(&mut size).unwrap();
        let mut packet = vec![0; u32::from_le_bytes(size) as usize];
        game.read_exact(&mut packet).unwrap();
        assert_eq!(variant::decode(&packet), Some(vec!["step".into(), Value::Int(3), Vec::new().into()].into()));
        drop(game);
        assert!(matches!(next(), Event::Closed));
    }
}
