//! Ends the games that the tests start: see `GAME_LIMIT`. The host names this
//! library in `LD_PRELOAD`, so that it also runs in a game without the preview.

use std::os::unix::process::parent_id;
use std::time::{Duration, Instant};

const INSERTED: &str = "LD_PRELOAD";

/// There is no Dock to keep Godot out of.
pub fn check() -> Option<String> {
    None
}

/// Kills this process and those it started, once `parent` is gone or time is up.
/// Does nothing unless this process leads its group.
fn end_with_parent(parent: u32, limit: Duration) {
    // Safety: this call only reads.
    let group = unsafe { libc::getpgrp() };
    if group as u32 != std::process::id() {
        return;
    }
    let started = Instant::now();
    std::thread::spawn(move || {
        while parent > 1 && parent_id() == parent && started.elapsed() < limit {
            std::thread::sleep(Duration::from_millis(250));
        }
        // Safety: the group checked above, by its number, then this process.
        unsafe {
            libc::kill(-group, libc::SIGKILL);
            libc::kill(group, libc::SIGKILL);
        }
    });
}

// The loader runs this before Godot's own `main`.
#[used]
#[unsafe(link_section = ".init_array")]
static START: extern "C" fn() = {
    extern "C" fn start() {
        if std::env::var_os(INSERTED).is_none() {
            return;
        }
        let limit = std::env::var(shared::GAME_LIMIT).ok();
        // Safety: no other thread runs yet. What Godot starts must not inherit them.
        unsafe {
            std::env::remove_var(INSERTED);
            std::env::remove_var(shared::GAME_LIMIT);
        }
        if let Some(seconds) = limit.and_then(|seconds| seconds.parse().ok()) {
            end_with_parent(parent_id(), Duration::from_secs(seconds));
        }
    }
    start
};
