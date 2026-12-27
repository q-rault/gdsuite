//! The local socket between the editor and Godot: a path only this user can open.

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
pub use uds_windows::{UnixListener, UnixStream};

/// Sleeps until the socket has something to read, or for `timeout_ms`.
#[cfg(unix)]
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

/// Sleeps until the socket has something to read, or for `timeout_ms`.
#[cfg(windows)]
pub fn readable(socket: &UnixStream, timeout_ms: i32) -> bool {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{POLLRDNORM, WSAPOLLFD, WSAPoll};
    let mut poll = WSAPOLLFD {
        fd: socket.as_raw_socket() as _,
        events: POLLRDNORM,
        revents: 0,
    };
    // SAFETY: one socket, open for the whole call.
    unsafe { WSAPoll(&mut poll, 1, timeout_ms) > 0 }
}
