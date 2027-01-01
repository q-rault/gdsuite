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

/// In the folder of the settings.
const FOLDER: &str = "agent";
/// The bytes that the path of a socket may have.
const PATH: usize = if cfg!(target_os = "macos") { 103 } else { 107 };
/// What the name of a socket adds: a `/`, and the number of a process.
const NAME: usize = 8;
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

/// Where the sockets are, for the editor and for the client.
pub(super) fn folder(settings: &Path) -> Result<PathBuf, String> {
    place(settings, crate::system::short_folder())
}

/// Beside the settings, or in the `short` folder of the system when that path is too long.
fn place(settings: &Path, short: Option<PathBuf>) -> Result<PathBuf, String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let fits = |folder: &Path| folder.as_os_str().len() + NAME <= PATH;
    let usual = settings.join(FOLDER);
    if fits(&usual) {
        return Ok(usual);
    }
    // Other settings are another person, or a test: they do not meet.
    let mut hasher = DefaultHasher::new();
    settings.as_os_str().as_encoded_bytes().hash(&mut hasher);
    let other = short.filter(|short| crate::system::mine(short)).map(|short| short.join(format!("gdsuite-workbench-{:016x}", hasher.finish())));
    match other.filter(|other| fits(other)) {
        // Someone else's folder, or a link, is not for us.
        Some(other) if other.symlink_metadata().is_ok() && !crate::system::mine(&other) => Err(format!("Le dossier {} n’est pas seulement à vous : supprimez-le, puis réessayez.", other.display())),
        Some(other) => Ok(other),
        None => Err(format!(
            "Le chemin du dossier de réglages est trop long : {} octets, et {} au plus. Lancez Workbench et l’agent avec un dossier personnel au chemin plus court. {}",
            settings.as_os_str().len(),
            PATH - NAME - FOLDER.len() - 1,
            settings.display()
        )),
    }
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
    fn a_long_or_accented_path_has_its_sockets_too_or_says_why() {
        let home = tempfile::tempdir().unwrap();
        // Few enough letters for a path, but each has two bytes.
        let accents = "é".repeat((PATH - home.path().as_os_str().len()) / 2);
        for name in ["utilisateur".repeat(8), accents] {
            let settings = home.path().join(name);
            std::fs::create_dir(&settings).unwrap();
            // The system refuses the usual place.
            assert!(Link::open(&settings.join(FOLDER)).is_err());
            match folder(&settings) {
                // Both ends of the real connection, in the real folder of the system.
                Ok(folder) => {
                    assert!(!folder.starts_with(&settings) && folder.as_os_str().len() + NAME <= PATH, "{folder:?}");
                    let (link, _requests) = Link::open(&folder).unwrap();
                    assert_eq!(sockets(&super::folder(&settings).unwrap()), std::slice::from_ref(&link.path));
                    drop(link);
                    std::fs::remove_dir(&folder).unwrap();
                }
                // A system without such a folder, as some containers.
                Err(told) => {
                    assert!(!crate::system::short_folder().is_some_and(|short| crate::system::mine(&short)), "{told}");
                    assert!(told.contains("trop long") && told.contains("plus court"), "{told}");
                }
            }
        }
    }

    #[test]
    fn a_path_is_counted_in_bytes() {
        let most = PATH - NAME - FOLDER.len() - 1;
        let settings = |letter: &str, count: usize| PathBuf::from(letter.repeat(count));
        assert_eq!(place(&settings("a", most), None).unwrap(), settings("a", most).join(FOLDER));
        assert!(place(&settings("a", most + 1), None).unwrap_err().contains(&format!("{} octets, et {most} au plus", most + 1)));
        assert!(place(&settings("é", most / 2 + 1), None).is_err(), "fewer letters, but too many bytes");
    }

    #[cfg(unix)]
    #[test]
    fn the_short_folder_is_only_used_when_it_is_ours() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let base = tempfile::tempdir_in("/tmp").unwrap();
        let settings = PathBuf::from("/").join("a".repeat(PATH));
        let chosen = place(&settings, Some(base.path().into())).unwrap();
        assert!(chosen.starts_with(base.path()));
        assert_ne!(chosen, place(&settings.join("b"), Some(base.path().into())).unwrap());
        let (link, _requests) = Link::open(&chosen).unwrap();
        assert_eq!(sockets(&place(&settings, Some(base.path().into())).unwrap()), std::slice::from_ref(&link.path));
        drop(link);
        std::fs::remove_dir(&chosen).unwrap();
        // Another account left something there.
        symlink(base.path(), &chosen).unwrap();
        assert!(place(&settings, Some(base.path().into())).unwrap_err().contains("supprimez-le"));
        std::fs::remove_file(&chosen).unwrap();
        std::fs::create_dir(&chosen).unwrap();
        std::fs::set_permissions(&chosen, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(place(&settings, Some(base.path().into())).is_err());
        // Anybody can write in the folder above.
        std::fs::set_permissions(base.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(place(&settings, Some(base.path().into())).unwrap_err().contains("trop long"));
        // That of someone else, unless these tests are theirs.
        assert!(place(&settings, Some("/".into())).is_err() || crate::system::mine(Path::new("/")));
    }

    #[test]
    fn takes_nothing_else_than_what_the_table_says() {
        for wrong in [r#"{"ask": "run", "command": "Save"}"#, r#"{"ask": "undo"}"#, r#"{"ask": "apply", "actions": [], "script": "x"}"#, r#"{"ask": "propose", "actions": []}"#, "[]"] {
            assert!(serde_json::from_str::<Ask>(wrong).is_err(), "{wrong}");
        }
    }
}
