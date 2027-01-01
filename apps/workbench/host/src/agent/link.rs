//! The local connection: a socket file that only this user can open, one for each editor.
//! A line of JSON asks, a line of JSON answers.

use super::{Ask, code, refused};
use futures::channel::mpsc;
use serde_json::Value;
use shared::net::{UnixListener, UnixStream};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// In the folder of the settings. The path of a socket has about a hundred characters at most.
pub(super) const FOLDER: &str = "agent";
const LONGEST: u64 = 1 << 20;
/// A client that connects and says nothing.
const SILENCE: Duration = Duration::from_secs(5);

pub(super) struct Request {
    pub(super) ask: Ask,
    pub(super) reply: std::sync::mpsc::Sender<Value>,
}

pub(super) struct Link {
    path: PathBuf,
    closed: Arc<AtomicBool>,
}

/// The sockets of the editors, without those that an editor left when it was killed.
pub(super) fn sockets(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut found: Vec<_> = entries.flatten().map(|entry| entry.path()).filter(|path| UnixStream::connect(path).is_ok()).collect();
    found.sort();
    found
}

impl Link {
    pub(super) fn open(folder: &Path) -> std::io::Result<(Self, mpsc::UnboundedReceiver<Request>)> {
        std::fs::create_dir_all(folder)?;
        crate::system::only_me(folder)?;
        let alive = sockets(folder);
        for entry in std::fs::read_dir(folder)?.flatten() {
            if !alive.contains(&entry.path()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let path = folder.join(std::process::id().to_string());
        let listener = UnixListener::bind(&path)?;
        let (sender, requests) = mpsc::unbounded();
        let closed = Arc::new(AtomicBool::new(false));
        let over = closed.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if over.load(Ordering::SeqCst) {
                    break;
                }
                let sender = sender.clone();
                std::thread::spawn(move || serve(stream, &sender));
            }
        });
        Ok((Self { path, closed }, requests))
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        // It wakes the thread that accepts.
        let _ = UnixStream::connect(&self.path);
        let _ = std::fs::remove_file(&self.path);
    }
}

fn serve(mut stream: UnixStream, sender: &mpsc::UnboundedSender<Request>) {
    let _ = stream.set_read_timeout(Some(SILENCE));
    let mut line = String::new();
    if BufReader::new((&stream).take(LONGEST)).read_line(&mut line).is_err() || line.is_empty() {
        return;
    }
    let answer = match serde_json::from_str(&line) {
        Ok(ask) => {
            let (reply, told) = std::sync::mpsc::channel();
            match sender.unbounded_send(Request { ask, reply }) {
                Ok(()) => told.recv().ok(),
                Err(_) => None,
            }
        }
        Err(error) => Some(refused(code::USAGE, format!("Demande illisible. {error}"))),
    };
    if let Some(answer) = answer {
        let _ = writeln!(stream, "{answer}");
    }
}

/// Asks an editor, from the process of the client.
pub(super) fn ask(socket: &Path, ask: &Ask) -> std::io::Result<Value> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(90)))?;
    writeln!(stream, "{}", serde_json::to_string(ask)?)?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    Ok(serde_json::from_str(&answer)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use serde_json::json;

    #[test]
    fn answers_while_it_is_open_then_leaves_nothing() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("a");
        std::fs::create_dir_all(&folder).unwrap();
        // What a killed editor leaves.
        std::fs::write(folder.join("1"), "").unwrap();
        let (link, mut requests) = Link::open(&folder).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
        }
        #[cfg(windows)]
        for place in [&folder, &link.path] {
            // One line for this account, one for the system. Neither the group of the administrators, nor what the folder above gives.
            let told = std::process::Command::new("icacls").arg(place).output().unwrap();
            let told = String::from_utf8_lossy(&told.stdout).into_owned();
            assert_eq!(told.matches("(F)").count(), 2, "{told}");
            assert_eq!(told.matches(":(").count(), 2, "{told}");
        }
        assert_eq!(sockets(&folder), [folder.join(std::process::id().to_string())]);
        assert!(!folder.join("1").exists());
        let socket = link.path.clone();
        let client = std::thread::spawn(move || ask(&socket, &Ask::State).unwrap());
        let request = futures::executor::block_on(requests.next()).unwrap();
        assert!(matches!(request.ask, Ask::State));
        request.reply.send(json!({ "scene": "a.tscn" })).unwrap();
        assert_eq!(client.join().unwrap(), json!({ "scene": "a.tscn" }));
        drop(link);
        assert!(sockets(&folder).is_empty() && std::fs::read_dir(&folder).unwrap().next().is_none());
    }

    #[test]
    fn takes_nothing_else_than_what_the_table_says() {
        for wrong in [r#"{"ask": "run", "command": "Save"}"#, r#"{"ask": "undo"}"#, r#"{"ask": "apply", "actions": [], "script": "x"}"#, r#"{"ask": "propose", "actions": []}"#, "[]"] {
            assert!(serde_json::from_str::<Ask>(wrong).is_err(), "{wrong}");
        }
    }
}
