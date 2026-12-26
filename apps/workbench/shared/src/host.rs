use objc2_core_foundation::{CFBundle, CFMutableDictionary, CFString};
use objc2_foundation::{NSBundle, NSString};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub slot: usize,
    pub generation: u64,
}

pub enum Event {
    Frame(Frame, Arc<Vec<u32>>),
    Message(String),
    Closed,
}

/// Where `open.sh` puts the engine library in the copy of the project.
pub const BRIDGE: &str = "__workbench/bin/libengine.dylib";

/// Starts this Godot without a Dock icon and without taking the focus.
/// `library` is the engine library: its `background` module does the work.
pub fn in_background(command: &mut Command, godot: &Path, library: &Path) {
    command.env("DYLD_INSERT_LIBRARIES", library);
    // Only the launcher of the test build sets it, after this.
    command.env_remove(GAME_LIMIT);
    // Godot also forces itself in front when it is not started as an application.
    if let Some(bundle) = godot.ancestors().nth(3)
        && let Some(bundle) =
            NSBundle::bundleWithPath(&NSString::from_str(&bundle.to_string_lossy()))
        && let Some(identifier) = bundle.bundleIdentifier()
    {
        command.env("__CFBundleIdentifier", identifier.to_string());
    }
}

/// Declares this process as an application without a Dock icon, like `LSUIElement`
/// in an `Info.plist`. To call before anything creates its `NSApplication`.
///
/// Changing the activation policy afterwards is not enough: macOS has already begun
/// to register an ordinary application, and may finish after the change and undo it.
pub fn without_dock_icon() {
    let Some(information) = CFBundle::main_bundle().and_then(|bundle| bundle.info_dictionary())
    else {
        return;
    };
    let (key, value) = (
        CFString::from_static_str("LSUIElement"),
        CFString::from_static_str("1"),
    );
    // Safety: the dictionary of the main bundle is a mutable one, which AppKit reads
    // when it registers the application. It retains both strings.
    unsafe {
        let information = &*(&raw const *information).cast::<CFMutableDictionary>();
        CFMutableDictionary::set_value(
            Some(information),
            (&raw const *key).cast(),
            (&raw const *value).cast(),
        );
    }
}

/// Begins the message of a Godot that `in_background` did not keep out of the Dock.
pub const DOCK_ICON: &str = "Godot took a Dock icon";

/// Names a file where the engine library also writes that message. `check.sh` sets it
/// for each test, and fails the test if the file is not empty: whatever starts a Godot,
/// and whichever log it has, they inherit this variable.
pub const DOCK_REPORT: &str = "WORKBENCH_DOCK_REPORT";

/// What makes Godot play into nothing, while its mixer still runs.
pub const SILENT: [&str; 2] = ["--audio-driver", "Dummy"];

/// Asks the engine library to stop a game after this many seconds, or as soon
/// as the process that started it ends. The library ignores it in a process that
/// does not lead its group. Only the test build sets it, on the games it starts.
pub const GAME_LIMIT: &str = "WORKBENCH_GAME_LIMIT";

pub struct Engine {
    child: Child,
    socket: UnixStream,
    asked: (u32, u32),
}

impl Engine {
    pub fn start(
        godot: &Path,
        project: &Path,
        scene: &str,
        silent: bool,
        output: impl Fn(bool, String) + Send + Sync + 'static,
        mut notify: impl FnMut(Event) + Send + 'static,
    ) -> io::Result<Self> {
        let path = project.join("l1.sock");
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        let mut command = Command::new(godot);
        in_background(&mut command, godot, &project.join(BRIDGE));
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .args(silent.then_some(SILENT).into_iter().flatten())
            .args(["--path"])
            .arg(project)
            .args(["res://__workbench/engine.tscn", "--"])
            .arg(&path)
            .arg(scene)
            .spawn()?;
        let stdout = child.stdout.take().expect("piped preview stdout");
        let stderr = child.stderr.take().expect("piped preview stderr");
        let output = Arc::new(output);
        let stdout_log = Arc::clone(&output);
        std::thread::spawn(move || {
            forward_output(stdout, io::stdout(), false, &*stdout_log);
        });
        std::thread::spawn(move || {
            forward_output(stderr, io::stderr(), true, &*output);
        });
        // The first start of a new copy of Godot compiles its shaders, which can
        // take more than 35 s on a busy computer. If Godot stops, it shows at once.
        let deadline = Instant::now() + Duration::from_secs(90);
        let socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break Ok(socket),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if child.try_wait()?.is_some() || Instant::now() >= deadline {
                        break Err(io::Error::other(
                            "Godot preview did not start. Check its output.",
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(error) => break Err(error),
            }
        };
        let _ = std::fs::remove_file(path);
        let socket = match socket {
            Ok(socket) => socket,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        socket.set_nonblocking(false)?;
        socket.set_write_timeout(Some(Duration::from_secs(1)))?;
        let mut reader = BufReader::new(socket.try_clone()?);
        std::thread::spawn(move || {
            let mut generation = 0;
            let mut surfaces = Arc::new(Vec::new());
            while let Some(line) = whole_line(&mut reader) {
                if let Some(message) = line.strip_prefix("message ") {
                    notify(Event::Message(message.to_owned()));
                } else if let Some(values) = line.strip_prefix("surfaces ") {
                    surfaces = Arc::new(
                        values
                            .split_whitespace()
                            .skip(2)
                            .filter_map(|id| id.parse().ok())
                            .collect(),
                    );
                    generation += 1;
                } else if let Some(values) = line.strip_prefix("frame ")
                    && let Some(slot) = values
                        .split_whitespace()
                        .next()
                        .and_then(|slot| slot.parse().ok())
                {
                    notify(Event::Frame(Frame { slot, generation }, surfaces.clone()));
                }
            }
            notify(Event::Closed);
        });
        Ok(Self {
            child,
            socket,
            asked: (0, 0),
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) -> io::Result<()> {
        let size = (width.min(4096), height.min(4096));
        if self.asked != size && size.0 > 8 && size.1 > 8 {
            self.send(&format!("size {} {}", size.0, size.1))?;
            self.asked = size;
        }
        Ok(())
    }

    /// Ends the process at once, even if it no longer answers.
    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }

    /// The process id of Godot.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn send(&mut self, line: &str) -> io::Result<()> {
        self.socket.write_all(format!("{line}\n").as_bytes())
    }
}

/// The next line, or nothing once Godot is gone. A last line without its end is
/// what Godot was writing when it stopped: it means nothing.
fn whole_line(reader: &mut impl BufRead) -> Option<String> {
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    line.pop().filter(|last| *last == '\n')?;
    Some(line)
}

fn forward_output(
    pipe: impl io::Read,
    mut mirror: impl Write,
    stderr: bool,
    log: &impl Fn(bool, String),
) {
    let mut reader = BufReader::new(pipe);
    let mut line = Vec::new();
    while reader
        .read_until(b'\n', &mut line)
        .is_ok_and(|count| count > 0)
    {
        let _ = mirror.write_all(&line);
        let text = String::from_utf8_lossy(&line[..line.len().min(4096)]);
        log(stderr, text.trim_end().to_owned());
        line.clear();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.send("quit");
        for _ in 0..20 {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_cut_by_a_crash_is_dropped() {
        let mut text = &b"message {\"a\":1}\nmessage {\"png\":\"iVBO"[..];
        assert_eq!(whole_line(&mut text).as_deref(), Some("message {\"a\":1}"));
        assert_eq!(whole_line(&mut text), None);
        assert_eq!(whole_line(&mut text), None);
    }
}
