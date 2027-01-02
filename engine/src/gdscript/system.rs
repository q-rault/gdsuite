//! Files, arguments and the clock.
use super::{
    object::{Native, Obj},
    settings,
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
    /// Whether that folder is one that only holds saves.
    attached: Cell<bool>,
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
        s.attached.set(true);
        s.audible.set(true);
    });
}
/// Uses the folder that Godot has for `user://`: `OS::get_user_data_dir`.
pub fn use_data_folder() -> Result<()> {
    let variable = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let data = if cfg!(windows) {
        variable("APPDATA").map(PathBuf::from)
    } else {
        let default = match cfg!(target_os = "macos") {
            true => "Library/Application Support",
            false => ".local/share",
        };
        (variable("XDG_DATA_HOME").map(PathBuf::from))
            .filter(|folder| folder.is_absolute() && !cfg!(target_os = "macos"))
            .or_else(|| Some(PathBuf::from(variable("HOME")?).join(default)))
    };
    let godot = match cfg!(target_os = "linux") {
        true => "godot",
        false => "Godot",
    };
    let name = folder_name(&settings::string("application/config/name")?, false);
    let custom = match settings::flag("application/config/use_custom_user_dir")? {
        true => settings::string("application/config/custom_user_dir_name")?,
        false => "".into(),
    };
    let folder = data.map(|data| match &*name {
        "" => data.join(godot).join("app_userdata/[unnamed project]"),
        name if settings::flag("application/config/use_custom_user_dir").unwrap_or(false) => {
            match folder_name(&custom, true) {
                custom if custom.is_empty() => data.join(name),
                custom => data.join(custom),
            }
        }
        name => data.join(godot).join("app_userdata").join(name),
    });
    SYSTEM.with(|s| s.user.replace(folder));
    Ok(())
}

/// `OS::get_safe_dir_name`.
fn folder_name(project: &str, is_path: bool) -> String {
    let edges = |c: char| c <= ' ';
    let name = match is_path {
        true => project.replace('\\', "/").replace("//", "/"),
        false => project.into(),
    };
    let name = match name.trim_matches(edges) {
        "." if !is_path => "dot".into(),
        ".." if !is_path => "twodots".into(),
        name => name.replace([':', '*', '?', '"', '<', '>', '|'], "-"),
    };
    let name = match is_path {
        true => name.replace("..", "-"),
        false => name.replace(['/', '\\'], "-"),
    };
    name.trim_end_matches('.').into()
}

/// A path as Godot writes it.
fn shown(path: &Path) -> String {
    plain(path).to_string_lossy().replace('\\', "/")
}
/// The folder of the project, or nothing when it runs from a pack.
fn root() -> Result<String> {
    with_source(|source| {
        Ok(match source {
            Source::Directory(root) => shown(root),
            Source::Pack(..) => String::new(),
        })
    })
}
/// `ProjectSettings::globalize_path`.
pub fn globalize(path: &str) -> Result<String> {
    if let Some(name) = path.strip_prefix("user://") {
        let folder = SYSTEM.with(|s| s.user.borrow().as_deref().map(shown));
        let folder = folder.context("no folder is known for user://")?;
        return Ok(format!("{folder}/{name}"));
    }
    let found = match path.starts_with("uid://") {
        true => locate(path)?.with_context(|| format!("no file has the UID {path}"))?,
        false => path.to_owned(),
    };
    Ok(match (found.strip_prefix("res://"), root()?) {
        (None, _) => found,
        (Some(name), root) if root.is_empty() => name.into(),
        (Some(name), root) => format!("{root}/{name}"),
    })
}
/// `ProjectSettings::localize_path`.
pub fn localize(path: &str) -> Result<String> {
    let path = settings::simplify(path);
    let root = root()?;
    if root.is_empty() || (settings::is_absolute(&path) && !path.starts_with(&root)) {
        return Ok(path);
    }
    let scheme = path.split_once("://").map(|(scheme, _)| scheme);
    if scheme.is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Ok(path);
    }
    // A project runs in its folder.
    let full = match settings::is_absolute(&path) {
        true => path.clone(),
        false => settings::simplify(&format!("{root}/{path}")),
    };
    if Path::new(&full).is_dir() {
        let full = format!("{}/", full.trim_end_matches('/'));
        return Ok(match full.strip_prefix(&format!("{root}/")) {
            Some(name) => format!("res://{name}"),
            None => path,
        });
    }
    let Some((parent, name)) = path.rsplit_once('/') else {
        return Ok(format!("res://{path}"));
    };
    let parent = localize(parent)?;
    Ok(match parent.ends_with('/') {
        true => format!("{parent}{name}"),
        false => format!("{parent}/{name}"),
    })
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
/// Where a file is for the system. A library next to a PCK is out of it, as an export leaves it.
pub fn global_path(path: &str) -> Result<PathBuf> {
    let Some(relative) = path.strip_prefix("res://") else {
        ensure!(!path.contains("://"), "a library in {path} is unsupported");
        return Ok(path.into());
    };
    with_source(|source| {
        Ok(match source {
            Source::Directory(root) => plain(root).join(relative),
            Source::Pack(_, folder) => plain(folder).join(path.rsplit('/').next().unwrap_or("")),
        })
    })
}
/// A path without the prefix of Windows, which libraries don't expect.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(short) if !short.starts_with("UNC") => short.into(),
        _ => path.into(),
    }
}
pub fn read_bytes(path: &str) -> Result<Vec<u8>> {
    if let Some(name) = path.strip_prefix("user://") {
        return fs::read(user_path(name)?).with_context(|| format!("read {path}"));
    }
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

/// Refuses a path that could leave its folder, or that systems read differently.
fn check(path: &str, name: &str) -> Result<()> {
    let plain = |part: &str| {
        let odd = |c: char| c < ' ' || r#"\:*?"<>|"#.contains(c);
        !matches!(part, "" | "." | "..") && !part.contains(odd) && !part.ends_with(['.', ' '])
    };
    ensure!(name.split('/').all(plain), "the path {path} is unsupported");
    Ok(())
}

/// The path of a file that a script names, as resources have it:
/// `ProjectSettings.localize_path`.
pub fn localized(path: &str) -> Result<String> {
    let (scheme, name) = match path.split_once("://") {
        Some((scheme @ ("res" | "user"), name)) => (scheme, name),
        None if !path.starts_with('/') => ("res", path),
        _ => bail!("the path {path} is unsupported to write a file"),
    };
    check(path, name)?;
    Ok(format!("{scheme}://{name}"))
}

/// The file to write for this path, or Godot's error if it can't be opened.
/// This changes nothing.
pub fn to_write(path: &str) -> Result<Result<PathBuf, i64>> {
    const NOT_FOUND: i64 = 7;
    const CANT_OPEN: i64 = 12;
    let local = localized(path)?;
    let file = match local.strip_prefix("user://") {
        Some(name) => user_path(name)?,
        None => with_source(|source| match source {
            Source::Directory(root) => Ok(root.join(&local["res://".len()..])),
            Source::Pack(..) => bail!("writing {local} in an exported project is unsupported"),
        })?,
    };
    Ok(match file.parent() {
        Some(folder) if !folder.is_dir() => Err(NOT_FOUND),
        _ if !file.exists() => Ok(file),
        _ => match fs::OpenOptions::new().write(true).open(&file) {
            Ok(_) => Ok(file),
            Err(_) => Err(CANT_OPEN),
        },
    })
}

fn user_path(name: &str) -> Result<PathBuf> {
    let folder = SYSTEM
        .with(|s| s.user.borrow().clone())
        .context("no folder is known for user://")?;
    check(&format!("user://{name}"), name)?;
    ensure!(
        !SYSTEM.with(|s| s.attached.get())
            || !name.starts_with('.')
                && (name.chars())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_a_project_has_a_safe_name() {
        for (project, expected) in [
            ("My game", "My game"),
            ("a:b 1", "a-b 1"),
            (" a/b\\c? ", "a-b-c-"),
            ("", ""),
            (".", "dot"),
            ("..", "twodots"),
            ("end..", "end"),
        ] {
            assert_eq!(folder_name(project, false), expected, "{project}");
        }
        for (path, expected) in [("a\\b//c", "a/b/c"), ("../a", "-/a"), ("a.", "a")] {
            assert_eq!(folder_name(path, true), expected, "{path}");
        }
    }

    #[test]
    fn only_paths_of_the_project_are_written() {
        assert_eq!(localized("a/b.tres").unwrap(), "res://a/b.tres");
        assert_eq!(localized("user://a.tres").unwrap(), "user://a.tres");
        for path in [
            "user://../a.tres",
            "res://a/../../b.tres",
            "/a.tres",
            "C:/a.tres",
            "C:a.tres",
            "uid://abc",
            "user://a\\b.tres",
            "user://",
        ] {
            assert!(localized(path).is_err(), "{path}");
        }
    }
}
