//! `DirAccess`: folders of the system, and those of the pack that runs.
use super::{
    disk::{self, Entry, FAILED, UNAVAILABLE},
    faults::{refused, report, warn},
    files,
    object::{Native, Obj},
    settings::simplify,
    strings, system,
    value::{Value, array, text},
};
use anyhow::{Context, Result};
use gdanalyzer::types::VariantType as T;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::PathBuf,
};

const BAD_PATH: i64 = 9;
const INVALID_PARAMETER: i64 = 31;
const ALREADY_EXISTS: i64 = 32;

thread_local! {
    static OPEN_ERROR: Cell<i64> = const { Cell::new(0) };
}

/// The folder that a DirAccess can't leave.
#[derive(Clone, PartialEq)]
enum Root {
    /// `res://`, or `user://`, and where it is.
    Within(&'static str, String),
    Pack,
    System,
}

pub struct Folder {
    root: Root,
    /// Without the scheme. In a pack, without `res://` either.
    current: RefCell<String>,
    listed: RefCell<VecDeque<Entry>>,
    /// Whether the entry it just gave is a folder, and hidden.
    is_folder: Cell<bool>,
    is_hidden: Cell<bool>,
    navigational: Cell<bool>,
    hidden: Cell<bool>,
    /// Whether to remove it after use.
    temporary: Cell<bool>,
}

impl Drop for Folder {
    fn drop(&mut self) {
        if self.temporary.get() {
            // What is in the way stays, as in Godot.
            let _ = std::fs::remove_dir_all(disk::native(&self.current.borrow()));
        }
    }
}

/// The folder of a pack at this path, without `res://`.
fn in_pack(from: &str, path: &str) -> Option<String> {
    if path == ".." {
        return Some(
            from.rsplit_once('/')
                .map_or("", |(parent, _)| parent)
                .into(),
        );
    }
    let path = path.replace('\\', "/");
    let (path, mut at) = match path.strip_prefix("res://") {
        Some(path) => (simplify(path), vec![]),
        None => {
            let path = simplify(&path);
            let parts = from.split('/').filter(|part| !part.is_empty());
            match path.strip_prefix('/') {
                Some(path) => (path.to_owned(), vec![]),
                None => (path, parts.collect()),
            }
        }
    };
    for part in path.split('/').filter(|part| !matches!(*part, "" | ".")) {
        match part {
            ".." => drop(at.pop()),
            part => at.push(part),
        }
    }
    let found = at.join("/");
    let inside = format!("res://{found}/");
    let exists = found.is_empty()
        || system::packed_paths()
            .iter()
            .any(|path| path.starts_with(&inside));
    exists.then_some(found)
}
/// Whether the running pack has this folder: `PackedData::has_directory`.
pub fn is_packed(path: &str) -> bool {
    system::is_packed() && in_pack("", path).is_some()
}

impl Folder {
    fn new(root: Root) -> Result<Self> {
        let current = match &root {
            Root::Within(_, at) => at.clone(),
            Root::Pack => String::new(),
            Root::System => system::working_folder()?,
        };
        Ok(Self {
            root,
            current: RefCell::new(current),
            listed: Default::default(),
            is_folder: Default::default(),
            is_hidden: Default::default(),
            navigational: Default::default(),
            hidden: Default::default(),
            temporary: Default::default(),
        })
    }
    /// `DirAccess::create_for_path`.
    fn for_path(path: &str) -> Result<Self> {
        Self::new(match path {
            _ if path.starts_with("res://") => match system::is_packed() {
                true => Root::Pack,
                false => {
                    let root = system::in_project("res://")?;
                    Root::Within("res://", root.trim_end_matches('/').into())
                }
            },
            _ if path.starts_with("user://") => Root::Within("user://", system::user_folder()?),
            _ => Root::System,
        })
    }
    /// A path for the system, from the current folder.
    fn full(&self, path: &str) -> String {
        let mut path = match cfg!(windows) {
            true => path.replace('\\', "/"),
            false => path.into(),
        };
        if let Root::Within(scheme, root) = &self.root
            && let Some(rest) = path.strip_prefix(scheme)
        {
            path = format!("{root}/{rest}");
        }
        if cfg!(windows) && path.ends_with(':') {
            path.push('/');
        }
        let full = disk::full(&self.current.borrow(), &path);
        match full.len() {
            0 | 1 => full,
            _ if full.ends_with(":/") => full,
            _ => full.trim_end_matches('/').into(),
        }
    }
    fn native(&self, path: &str) -> PathBuf {
        disk::native(&self.full(path))
    }

    fn change(&self, path: &str) -> bool {
        let found = match &self.root {
            Root::Pack => in_pack(&self.current.borrow(), path),
            root => {
                let full = self.full(path);
                let inside = match root {
                    Root::Within(_, root) => full.starts_with(&**root),
                    _ => true,
                };
                // Linux stays where it was, without an error.
                if !inside && cfg!(unix) && disk::is_folder(&disk::native(&full)) {
                    return true;
                }
                (inside && disk::is_folder(&disk::native(&full))).then_some(full)
            }
        };
        if let Some(found) = found {
            self.current.replace(found);
            return true;
        }
        false
    }
    fn current(&self, with_drive: bool) -> String {
        let current = self.current.borrow();
        match &self.root {
            Root::Pack => format!("res://{current}"),
            Root::Within(scheme, root) => {
                let inside = current.replacen(&**root, "", 1);
                format!("{scheme}{}", inside.strip_prefix('/').unwrap_or(&inside))
            }
            Root::System if cfg!(windows) && !with_drive => match current.split_once(':') {
                Some((_, path)) => path.into(),
                None => current.clone(),
            },
            Root::System => current.clone(),
        }
    }

    fn begin(&self) -> i64 {
        const CANT_OPEN: i64 = 19;
        if cfg!(windows) || self.root == Root::Pack {
            self.is_hidden.set(false);
        }
        if self.root != Root::Pack {
            self.is_folder.set(false);
        }
        let found = match self.root {
            Root::Pack => Some(self.packed()),
            _ => disk::list(&disk::native(&self.current.borrow())),
        };
        let error = if found.is_some() { 0 } else { CANT_OPEN };
        self.listed.replace(found.unwrap_or_default().into());
        error
    }
    /// What a folder of the pack holds: folders, then files.
    fn packed(&self) -> Vec<Entry> {
        let current = self.current.borrow();
        let prefix = match &**current {
            "" => "res://".into(),
            current => format!("res://{current}/"),
        };
        let (mut folders, mut files) = (vec![], vec![]);
        for path in system::packed_paths() {
            let Some(rest) = path.strip_prefix(&prefix) else {
                continue;
            };
            let (list, name) = match rest.split_once('/') {
                Some((name, _)) => (&mut folders, name),
                None => (&mut files, rest),
            };
            if !list.iter().any(|known: &Entry| known.name == name) {
                list.push(Entry {
                    name: name.into(),
                    is_folder: rest != name,
                    is_hidden: false,
                });
            }
        }
        folders.append(&mut files);
        folders
    }
    /// The next entry to show, or nothing.
    fn next(&self) -> String {
        loop {
            let entry = self.listed.borrow_mut().pop_front();
            let Some(entry) = entry else {
                if cfg!(unix) && self.root != Root::Pack {
                    self.is_folder.set(false);
                }
                return String::new();
            };
            self.is_folder.set(entry.is_folder);
            self.is_hidden.set(entry.is_hidden);
            let skipped = !self.navigational.get() && matches!(&*entry.name, "." | "..")
                || !self.hidden.get() && entry.is_hidden;
            if !skipped {
                return entry.name;
            }
        }
    }
    fn contents(&self, folders: bool) -> Result<Value> {
        self.begin();
        let mut found = vec![];
        loop {
            let name = self.next();
            if name.is_empty() {
                break;
            }
            if self.is_folder.get() == folders {
                found.push(name);
            }
        }
        found.sort();
        array(found.into_iter().map(text).collect()).cast(T::PackedStringArray)
    }

    fn exists(&self, path: &str, folder: bool) -> bool {
        match (&self.root, folder) {
            (Root::Pack, true) => in_pack(&self.current.borrow(), path).is_some(),
            (Root::Pack, false) => {
                let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
                let parent = match parent {
                    "res:/" => "res://",
                    parent => parent,
                };
                let parent = in_pack(&self.current.borrow(), parent);
                parent.is_some_and(|parent| {
                    let path = match &*parent {
                        "" => format!("res://{name}"),
                        parent => format!("res://{parent}/{name}"),
                    };
                    system::packed(&path).is_some()
                })
            }
            (_, true) => disk::is_folder(&self.native(path)),
            (_, false) => match cfg!(windows) {
                true => disk::is_file(&self.native(path)),
                false => {
                    let path = self.native(path);
                    path.exists() && !path.is_dir()
                }
            },
        }
    }
    fn make(&self, path: &str) -> i64 {
        if self.root == Root::Pack {
            return UNAVAILABLE;
        }
        if disk::is_reserved(path) {
            warn(&format!(
                "The path :{path} is a reserved Windows system pipe, so it can't be used for \
                 creating directories."
            ));
            return INVALID_PARAMETER;
        }
        disk::make_folder(&self.native(path))
    }
    fn make_all(&self, path: &str) -> Result<i64> {
        if path.is_empty() {
            return Ok(0);
        }
        let full = disk::from(&self.current(true), path).replace('\\', "/");
        let base = if let Some(rest) = full.strip_prefix("//") {
            let mut parts = rest.splitn(3, '/');
            let (Some(server), Some(share), Some(_)) = (parts.next(), parts.next(), parts.next())
            else {
                let code = "Condition \"pos < 0\" is true. Returning: ERR_INVALID_PARAMETER";
                return refused(INVALID_PARAMETER, code, "");
            };
            format!("//{server}/{share}/")
        } else if full.starts_with('/') {
            "/".into()
        } else if let Some(scheme) = ["res://", "user://"]
            .into_iter()
            .find(|scheme| full.starts_with(scheme))
        {
            scheme.into()
        } else if let Some(at) = full.find(":/") {
            full[..at + 2].to_owned()
        } else {
            let code = "Method/function failed. Returning: ERR_INVALID_PARAMETER";
            return refused(INVALID_PARAMETER, code, "");
        };
        let mut path = base.clone();
        for part in simplify(&full.replacen(&base, "", 1)).split('/') {
            path = disk::join(&path, part);
            let error = self.make(&path);
            if error != 0 && error != ALREADY_EXISTS {
                let why = format!("Could not create directory: '{path}'.");
                return refused(error, "Method/function failed. Returning: err", &why);
            }
        }
        Ok(0)
    }
    fn remove(&self, path: &str) -> i64 {
        match self.root {
            Root::Pack => UNAVAILABLE,
            _ => i64::from(!disk::remove(&self.native(path))),
        }
    }
    fn rename(&self, from: &str, to: &str) -> i64 {
        match self.root {
            Root::Pack => UNAVAILABLE,
            _ => i64::from(!disk::rename(&self.native(from), &self.native(to))),
        }
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        match name {
            "include_navigational" => Some(self.navigational.get()),
            "include_hidden" => Some(self.hidden.get()),
            _ => None,
        }
    }
    pub fn set_flag(&self, name: &str, value: bool) -> bool {
        match name {
            "include_navigational" => self.navigational.set(value),
            "include_hidden" => self.hidden.set(value),
            _ => return false,
        }
        true
    }

    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let word = |at: usize| args.get(at).map_or(Ok("".into()), Value::to_text);
        let path = match args.first() {
            Some(path @ (Value::Str(_) | Value::Name(_) | Value::Path(..))) => path.to_text()?,
            _ => "".into(),
        };
        let packed = self.root == Root::Pack;
        Ok(Some(match name {
            "list_dir_begin" => Value::Int(self.begin()),
            "get_next" => text(self.next()),
            "current_is_dir" => Value::Bool(self.is_folder.get()),
            "list_dir_end" => {
                self.listed.take();
                if cfg!(unix) && !packed {
                    self.is_folder.set(false);
                }
                Value::Nil
            }
            "get_files" | "get_directories" => self.contents(name == "get_directories")?,
            "change_dir" => Value::Int(if self.change(&path) {
                0
            } else {
                INVALID_PARAMETER
            }),
            "get_current_dir" => text(self.current(args.first().is_none_or(Value::truthy))),
            "get_current_drive" if packed => Value::Int(0),
            "get_current_drive" => {
                let current = self.current(true).to_lowercase();
                let drives = disk::drives()?;
                let mut drives = drives.iter();
                let at = drives.position(|(d, _)| current.starts_with(&d.to_lowercase()));
                Value::Int(at.unwrap_or(0) as i64)
            }
            "make_dir" => Value::Int(self.make(&path)),
            "make_dir_recursive" => Value::Int(self.make_all(&path)?),
            "file_exists" | "dir_exists" => Value::Bool(self.exists(&path, name == "dir_exists")),
            "get_space_left" if packed => Value::Int(0),
            "get_space_left" => Value::Int(disk::space_left(&self.current.borrow())?),
            "get_filesystem_type" if packed => text("PCK"),
            "get_filesystem_type" => text(disk::file_system(&self.current.borrow())?),
            "copy" => Value::Int(copy(&path, &word(1)?, args.get(2))?),
            "rename" => Value::Int(self.rename(&path, &word(1)?)),
            "remove" => Value::Int(self.remove(&path)),
            "is_link" => Value::Bool(!packed && disk::is_link(&self.native(&path))),
            "read_link" if packed => text(&*path),
            "read_link" => text(disk::read_link(&self.native(&path))),
            "create_link" if packed => Value::Int(FAILED),
            "create_link" => {
                let target = self.native(&word(1)?);
                let source = match cfg!(windows) || super::settings::is_absolute(&path) {
                    true => self.native(&path),
                    // Linux keeps the path of a link as it is given.
                    false => simplify(&path).into(),
                };
                Value::Int((!disk::link(&source, &target)).into())
            }
            "is_bundle" => Value::Bool(false),
            "is_case_sensitive" if packed => Value::Bool(true),
            "is_case_sensitive" => Value::Bool(disk::is_case_sensitive(&self.native(&path))?),
            "is_equivalent" => {
                let other = word(1)?;
                let base = system::working_folder()?;
                let identity = |path: &str| match packed {
                    true => None,
                    false if cfg!(windows) => disk::identity(&self.native(path)),
                    // Others start from the folder of the project, not from this one.
                    false => {
                        let path = match &self.root {
                            Root::Within(scheme, root) => path
                                .strip_prefix(scheme)
                                .map_or_else(|| path.into(), |rest| format!("{root}/{rest}")),
                            _ => path.into(),
                        };
                        disk::identity(&disk::native(&disk::full(&base, &path)))
                    }
                };
                Value::Bool(match (identity(&path), identity(&other)) {
                    (Some(a), Some(b)) => a == b,
                    _ => path == other,
                })
            }
            _ => return Ok(None),
        }))
    }
}

/// `DirAccess::copy`.
fn copy(from: &str, to: &str, mode: Option<&Value>) -> Result<i64> {
    if from == to {
        let code = "Condition \"p_from == p_to\" is true. Returning: ERR_INVALID_PARAMETER";
        return refused(
            INVALID_PARAMETER,
            code,
            "Source and destination path are equal.",
        );
    }
    let code = "Condition \"err != OK\" is true. Returning: err";
    let bytes = match files::whole(from)? {
        Ok(bytes) => bytes,
        Err(error) => return refused(error, code, &format!("Failed to open '{from}'.")),
    };
    if let Err(error) = files::write_whole(to, &bytes)? {
        return refused(error, code, &format!("Failed to open '{to}'."));
    }
    match mode.map_or(Ok(-1), Value::to_int)? {
        -1 => Ok(0),
        mode => Ok(
            match disk::set_permissions(&files::place(to)?.native, mode) {
                UNAVAILABLE => 0,
                error => error,
            },
        ),
    }
}

// ---- The static methods ----

fn object(folder: Folder) -> Value {
    Value::Object(Obj::with("DirAccess", None, Native::Folder(folder)))
}
/// `DirAccess::open`.
fn open(path: &str) -> Result<Option<Folder>> {
    let folder = Folder::for_path(path)?;
    Ok(folder.change(path).then_some(folder))
}

/// An empty folder with a name of its own.
fn create_temp(prefix: &str, keep: bool) -> Result<Value> {
    if !prefix.is_empty() && !strings::is_file_name(prefix) {
        OPEN_ERROR.set(BAD_PATH);
        let code = "Method/function failed. Returning: Ref<DirAccess>()";
        let why = format!(
            "Error while creating temporary directory: \"{prefix}\" is not a valid prefix."
        );
        return refused(Value::Empty(T::Object), code, &why);
    }
    let name = match prefix {
        "" => system::temporary_name(),
        prefix => format!("{prefix}-{}", system::temporary_name()),
    };
    let folder = open(&system::temporary_folder())?.context("there is no temporary folder")?;
    let error = folder.make(&name);
    anyhow::ensure!(
        error == 0 && folder.change(&name),
        "the temporary folder can't be written: unsupported"
    );
    folder.temporary.set(!keep);
    OPEN_ERROR.set(0);
    Ok(object(folder))
}

pub fn call(name: &str, args: &[Value]) -> Result<Option<Value>> {
    let word = |at: usize| args.get(at).map_or(Ok("".into()), Value::to_text);
    let drive = || -> Result<Option<(String, String)>> {
        let at = args[0].to_int()? as i32;
        Ok(usize::try_from(at)
            .ok()
            .and_then(|at| disk::drives().ok()?.into_iter().nth(at)))
    };
    Ok(Some(match name {
        "open" => {
            let found = open(&word(0)?)?;
            OPEN_ERROR.set(if found.is_some() {
                0
            } else {
                INVALID_PARAMETER
            });
            found.map_or(Value::Empty(T::Object), object)
        }
        "get_open_error" => Value::Int(OPEN_ERROR.get()),
        "create_temp" => create_temp(&word(0)?, args.get(1).is_some_and(Value::truthy))?,
        "get_files_at" | "get_directories_at" => {
            let path = word(0)?;
            match open(&path)? {
                Some(folder) => folder.contents(name == "get_directories_at")?,
                None => {
                    let code = "Condition \"da.is_null()\" is true. Returning: PackedStringArray()";
                    report(
                        code,
                        &format!("Couldn't open directory at path \"{path}\"."),
                    );
                    array(vec![]).cast(T::PackedStringArray)?
                }
            }
        }
        "get_drive_count" => Value::Int(disk::drives()?.len() as i64),
        "get_drive_name" | "get_drive_label" => {
            disk::drives()?;
            let found = drive()?.unwrap_or_default();
            text(if name == "get_drive_name" {
                found.0
            } else {
                found.1
            })
        }
        "make_dir_absolute" => Value::Int(Folder::for_path(&word(0)?)?.make(&word(0)?)),
        "make_dir_recursive_absolute" => {
            Value::Int(Folder::for_path(&word(0)?)?.make_all(&word(0)?)?)
        }
        "dir_exists_absolute" => Value::Bool(Folder::for_path(&word(0)?)?.exists(&word(0)?, true)),
        "copy_absolute" | "rename_absolute" => {
            let (from, to) = (system::globalize(&word(0)?)?, system::globalize(&word(1)?)?);
            Value::Int(match name {
                "copy_absolute" => copy(&from, &to, args.get(2))?,
                _ => Folder::new(Root::System)?.rename(&from, &to),
            })
        }
        "remove_absolute" => Value::Int(Folder::for_path(&word(0)?)?.remove(&word(0)?)),
        _ => return Ok(None),
    }))
}
