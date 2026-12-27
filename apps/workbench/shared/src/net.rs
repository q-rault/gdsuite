//! The local socket between the editor and Godot: a path only this user can open.

pub use std::os::unix::net::{UnixListener, UnixStream};

/// Sleeps until the socket has something to read, or for `timeout_ms`.
pub fn readable(socket: &UnixStream, timeout_ms: i32) -> bool {
    use std::os::fd::AsRawFd;
    let mut poll = libc::pollfd {
        fd: socket.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // Safety: one descriptor, open for the whole call.
    unsafe { libc::poll(&mut poll, 1, timeout_ms) > 0 }
}
