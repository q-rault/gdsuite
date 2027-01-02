//! Files, arguments and the clock.
use super::{
    object::{Native, Obj},
    value::Value,
};
use crate::project::{Source, Uids, read_bytes as read_source};
use anyhow::{Context, Result, bail, ensure};
use std::{
    cell::{Cell, RefCell},
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Default)]
struct System {
    source: RefCell<Option<Source>>,
    uids: RefCell<Uids>,
    args: RefCell<Vec<String>>,
    /// Where `user://` is. Without a folder, it is unsupported.
    user: RefCell<Option<PathBuf>>,
    started: Cell<Option<Instant>>,
    /// Whether sounds can play, and the WAV file to play after this frame.
    audible: Cell<bool>,
    sound: RefCell<Option<Vec<u8>>>,
}

thread_local! {
    static SYSTEM: System = System::default();
}

pub fn open(path: &Path, args: Vec<String>) -> Result<()> {
    let source = Source::open(path)?;
    let uids = Uids::read(&source)?;
    SYSTEM.with(|s| {
        s.uids.replace(uids);
        s.started.set(Some(Instant::now()));
        s.source.replace(Some(source));
        s.args.replace(args);
    });
    Ok(())
}
/// Gives the project a folder for `user://`, and sounds.
pub fn attach(user: &Path) {
    SYSTEM.with(|s| {
        s.user.replace(Some(user.to_owned()));
        s.audible.set(true);
    });
}

pub fn user_args() -> Vec<String> {
    SYSTEM.with(|s| s.args.borrow().clone())
}
pub fn ticks_usec() -> i64 {
    SYSTEM.with(|s| {
        s.started
            .get()
            .map_or(0, |start| start.elapsed().as_micros() as i64)
    })
}

pub fn with_source<R>(f: impl FnOnce(&Source) -> Result<R>) -> Result<R> {
    SYSTEM.with(|s| f(s.source.borrow().as_ref().context("no project")?))
}
pub fn read_bytes(path: &str) -> Result<Vec<u8>> {
    with_source(|source| read_source(source, path))
}
pub fn read_text(path: &str) -> Result<String> {
    String::from_utf8(read_bytes(path)?).with_context(|| format!("{path} is not text"))
}

pub fn file_exists(path: &str) -> Result<bool> {
    if let Some(name) = path.strip_prefix("user://") {
        return Ok(user_path(name)?.is_file());
    }
    if path.starts_with("res://") {
        return with_source(|source| Ok(source.has(path)));
    }
    ensure!(!path.contains("://"), "{path} is unsupported");
    Ok(Path::new(path).is_file())
}

/// The path a `uid://` stands for, or the path itself. Nothing for a UID the
/// project doesn't know.
pub fn locate(path: &str) -> Result<Option<String>> {
    SYSTEM.with(|s| s.uids.borrow().locate(path))
}
pub fn knows_uids() -> bool {
    SYSTEM.with(|s| s.uids.borrow().are_known())
}
/// The path of the file with this UID.
pub fn with_uid(id: u64) -> Option<String> {
    SYSTEM.with(|s| s.uids.borrow().path(id).map(str::to_owned))
}

/// The file to read for a resource: an export and an import write another one
/// in its place, and leave its path in a `.remap` or an `.import`.
pub fn remapped(path: &str) -> Result<String> {
    for suffix in [".remap", ".import"] {
        let told = format!("{path}{suffix}");
        // A WAV file is read itself.
        let read_itself = suffix == ".import" && path.ends_with(".wav") && file_exists(path)?;
        if !path.starts_with("res://") || read_itself || !file_exists(&told)? {
            continue;
        }
        let config = gdsyntax::resource::parse_config(read_text(&told)?);
        ensure!(!config.has_errors(), "invalid {told}");
        let found = config.file().section("remap");
        let found = found
            .and_then(|s| s.property("path"))
            .and_then(|v| v.as_str());
        return found.with_context(|| format!("{told} gives no path: unsupported"));
    }
    Ok(path.to_owned())
}

fn user_path(name: &str) -> Result<PathBuf> {
    let folder = SYSTEM
        .with(|s| s.user.borrow().clone())
        .context("user:// needs the folder --play and --replay take")?;
    ensure!(
        !name.starts_with('.')
            && !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')),
        "user://{name} is unsupported: expected a plain file name"
    );
    fs::create_dir_all(&folder)?;
    let path = folder.join(name);
    ensure!(!path.is_symlink(), "refusing save symlink");
    Ok(path)
}

pub struct OpenFile(RefCell<Option<fs::File>>);

/// `FileAccess.open`, to write a save.
pub fn open_file(path: &str, mode: i64) -> Result<Value> {
    ensure!(mode == 2, "FileAccess can only open a file to write it");
    let name = path
        .strip_prefix("user://")
        .context("only user:// files can be written")?;
    let file = OpenFile(RefCell::new(Some(fs::File::create(user_path(name)?)?)));
    Ok(Value::Object(Obj::with(
        "FileAccess",
        None,
        Native::File(file),
    )))
}

impl OpenFile {
    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let mut file = self.0.borrow_mut();
        Ok(Some(match (name, args) {
            ("is_open", []) => Value::Bool(file.is_some()),
            ("close", []) => {
                *file = None;
                Value::Nil
            }
            ("store_string" | "store_line", [line]) => {
                let file = file.as_mut().context("the file is closed")?;
                file.write_all(line.to_text()?.as_bytes())?;
                if name == "store_line" {
                    file.write_all(b"\n")?;
                }
                Value::Bool(true)
            }
            _ => return Ok(None),
        }))
    }
}

/// `AudioStreamPlayer2D.play`. The sound is heard once the frame is over.
pub fn play_sound(player: &Obj) -> Result<()> {
    ensure!(
        SYSTEM.with(|s| s.audible.get()),
        "sounds only play with --play and --replay"
    );
    let Some(Value::Object(stream)) = player.native_property("stream")? else {
        bail!("the player has no stream")
    };
    let Native::Sound(wav) = &stream.native_data else {
        bail!("the stream {} is unsupported", stream.native)
    };
    SYSTEM.with(|s| s.sound.replace(Some(wav.clone())));
    Ok(())
}
pub fn take_sound() -> Option<Vec<u8>> {
    SYSTEM.with(|s| s.sound.take())
}
