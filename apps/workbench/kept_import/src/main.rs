//! Keeps what Godot imported between two openings of a project.
//!
//!     kept-import copy PROJECT SCRATCH CACHE KEY
//!         Copies the project to SCRATCH/project with the import of the last
//!         opening, and prints what is left to do: "ready" for nothing, "update"
//!         when Godot must import the changes, "new" without a usable import.
//!     kept-import save PROJECT SCRATCH CACHE KEY
//!         Keeps the import that just succeeded, before the editor changes it.
//!     kept-import forget PROJECT CACHE [SCRATCH]
//!         Drops the import of this project: the next opening starts afresh. By
//!         content (below), the entry is the one SCRATCH was copied for.
//!     kept-import extensions PROJECT
//!         Names every extension of the project in Godot's own list of them.
//!     kept-import carry BEFORE SCRATCH PROJECT
//!         For tools/check_import.py: PROJECT, which began as BEFORE, takes the
//!         import of BEFORE in SCRATCH. Prints "ready" or "update", as `copy`.
//!
//! An entry is only written here, between the import and the editor: a session
//! works on its own copy (an APFS clone), so it cannot damage the entry. KEY names
//! the Godot version, the preview's own files and this program.
//!
//! With WORKBENCH_IMPORT_BY_CONTENT set, as the end-to-end tests do, an entry is
//! named after KEY and the content of the files, not after where the project is:
//! each test opens a new copy of the same files.

mod files;
#[cfg(test)]
mod tests;

use files::{clone, copy_file, copy_project, hash, list, same, signatures};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const KEPT: usize = 12;
/// About 1.5 MB each, twice what a run of every mode makes: those of an older
/// KEY or project are never used again, so they are the first to go.
const KEPT_BY_CONTENT: usize = 100;
/// Godot's import reads nothing from these.
const INERT: [&str; 4] = ["md", "txt", "html", "css"];
/// From these, it only keeps what `identity` returns, and their paths.
const SOURCES: [&str; 6] = ["gd", "tscn", "tres", "gdshader", "gdshaderinc", "json"];
/// The import writes these next to the project's files.
const GENERATED: [&str; 2] = ["import", "uid"];

/// Each file by its path, with what changes when it is written.
type Files = BTreeMap<String, String>;

/// What an import that is kept says of itself.
#[derive(Serialize, Deserialize)]
struct Kept {
    key: String,
    project: String,
    files: Files,
    identities: Files,
    generated: Vec<String>,
    dates: Files,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Left {
    Ready,
    Update,
    New,
}

fn suffix(path: &str) -> String {
    Path::new(path).extension().map(|end| end.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn is(kinds: &[&str], path: &str) -> bool {
    kinds.contains(&suffix(path).as_str())
}

/// The files that Godot wrote next to those of the project.
fn generated(copy: &Path) -> impl Iterator<Item = String> {
    list(copy, true).into_iter().filter(|path| is(&GENERATED, path) && !path.starts_with("__workbench/"))
}

/// The file that Godot wrote this one for: `a.png` for `a.png.import`.
fn owner(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(owner, _)| owner)
}

/// What the lists of classes and of UIDs take from a source file.
fn identity(path: &Path) -> io::Result<String> {
    Ok(match suffix(&path.to_string_lossy()).as_str() {
        "gd" => {
            let names = |line: &[u8]| {
                ["class_name", "extends", "@tool", "@icon", "@abstract"]
                    .iter()
                    .any(|word| line.windows(word.len()).any(|part| part == word.as_bytes()))
            };
            let text = fs::read(path)?;
            let lines: Vec<_> = text.split(|byte| b"\r\n".contains(byte)).filter(|line| names(line)).collect();
            hash(&lines.join(&b'\n'))
        }
        "tscn" | "tres" => {
            let mut line = Vec::new();
            BufReader::new(File::open(path)?).read_until(b'\n', &mut line)?;
            let line = String::from_utf8_lossy(&line);
            // Not the end of another word, such as `script_uid="…"`.
            let value = line.match_indices("uid=\"").find(|&(at, _)| !line[..at].ends_with(|last: char| last.is_alphanumeric() || last == '_'));
            value.and_then(|(at, name)| line[at + name.len()..].split_once('"')).map(|(uid, _)| uid.to_owned()).unwrap_or_default()
        }
        _ => String::new(),
    })
}

fn identities(files: &Files, copy: &Path) -> io::Result<Files> {
    let sources = files.keys().filter(|path| is(&SOURCES, path) && copy.join(path).is_file());
    sources.map(|path| Ok((path.clone(), identity(&copy.join(path))?))).collect()
}

fn needs_import(before: &Files, after: &Files, identities: &Files, project: &Path) -> io::Result<bool> {
    for path in before.keys().chain(after.keys().filter(|path| !before.contains_key(*path))) {
        let (was, now) = (before.get(path), after.get(path));
        if was == now || is(&INERT, path) {
            continue;
        }
        if was.is_none() || now.is_none() || !is(&SOURCES, path) || identities.get(path) != Some(&identity(&project.join(path))?) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The size and the date of each file of an entry: nothing writes them once it is kept.
fn dates(entry: &Path) -> io::Result<Files> {
    let mut found = Files::new();
    for path in list(entry, false).into_iter().filter(|path| path != "state.json") {
        let info = entry.join(&path).symlink_metadata()?;
        found.insert(path, format!("{} {}", info.len(), files::nanoseconds(info.modified()?)));
    }
    Ok(found)
}

struct Imports {
    root: PathBuf,
    key: String,
    by_content: bool,
    most: usize,
}

impl Imports {
    fn new(root: &str, key: &str, by_content: bool) -> Self {
        Self { root: root.into(), key: key.into(), by_content, most: if by_content { KEPT_BY_CONTENT } else { KEPT } }
    }

    /// Nobody else reads or writes the entries until the file is dropped.
    fn lock(&self) -> io::Result<File> {
        fs::create_dir_all(&self.root)?;
        let lock = File::options().write(true).create(true).truncate(false).open(self.root.join("lock"))?;
        lock.lock()?;
        Ok(lock)
    }

    fn name(&self, project: &Path, files: &Files) -> io::Result<String> {
        let mut name = if self.by_content {
            // With the KEY: the demo build must not replace the normal one's entry.
            hash(&serde_json::to_vec(&(&self.key, files))?)
        } else {
            hash(project.as_os_str().as_encoded_bytes())
        };
        name.truncate(20);
        Ok(name)
    }

    /// What an entry holds, or nothing when it has another KEY or a damaged file.
    fn read(&self, entry: &Path) -> Option<Kept> {
        let kept: Kept = serde_json::from_slice(&fs::read(entry.join("state.json")).ok()?).ok()?;
        (kept.key == self.key && kept.dates == dates(entry).ok()?).then_some(kept)
    }

    fn copy(&self, project: &Path, scratch: &Path) -> io::Result<Left> {
        // Before the copy: a file written meanwhile differs again at the next opening.
        let now = signatures(project, self.by_content)?;
        fs::write(scratch.join("signatures.json"), serde_json::to_vec(&now)?)?;
        let target = scratch.join("project");
        copy_project(project, &target)?;
        let name = self.name(project, &now)?;
        // For `save` and `forget`: the project may have changed by then.
        fs::write(scratch.join("entry"), &name)?;
        let entry = self.root.join(name);
        let _lock = self.lock()?;
        let Some(kept) = self.read(&entry) else { return Ok(Left::New) };
        give(&kept, &entry, &now, scratch).or_else(|error| {
            eprintln!("Import gardé illisible : {error}");
            _ = fs::remove_dir_all(target.join(".godot"));
            _ = fs::remove_dir_all(&entry);
            Ok(Left::New)
        })
    }

    fn save(&self, project: &Path, scratch: &Path) -> io::Result<()> {
        let target = scratch.join("project");
        let files: Files = serde_json::from_slice(&fs::read(scratch.join("signatures.json"))?)?;
        let entry = self.root.join(fs::read_to_string(scratch.join("entry"))?);
        let _lock = self.lock()?;
        // Removed if anything fails below.
        let draft = tempfile::Builder::new().prefix("draft.").tempdir_in(&self.root)?;
        clone(&[target.join(".godot")], &draft.path().join("godot"))?;
        copy_file(&target.join("project.godot"), &draft.path().join("project.godot"))?;
        copy_file(&scratch.join("import-output.log"), &draft.path().join("import-output.log"))?;
        let mut written = Vec::new();
        for path in generated(&target) {
            let made = target.join(&path);
            if !same(&project.join(&path), &made)? {
                let to = draft.path().join("generated").join(&path);
                fs::create_dir_all(to.parent().expect("inside the draft"))?;
                copy_file(&made, &to)?;
                written.push(path);
            }
        }
        let kept = Kept {
            key: self.key.clone(),
            project: project.to_string_lossy().into_owned(),
            identities: identities(&files, &target)?,
            files,
            generated: written,
            dates: dates(draft.path())?,
        };
        fs::write(draft.path().join("state.json"), serde_json::to_vec(&kept)?)?;
        _ = fs::remove_dir_all(&entry);
        fs::rename(draft.path(), &entry)?;
        self.prune()
    }

    fn forget(&self, project: &Path, scratch: Option<&Path>) -> io::Result<()> {
        let name = match scratch {
            // Only the copy knows the name: the project may have changed since.
            Some(scratch) if self.by_content => fs::read_to_string(scratch.join("entry"))?,
            // Not from SCRATCH: macOS deletes the old files of /private/tmp.
            _ => self.name(project, &Files::new())?,
        };
        let _lock = self.lock()?;
        _ = fs::remove_dir_all(self.root.join(name));
        Ok(())
    }

    /// Drops the imports of the projects that are gone, then the oldest ones.
    fn prune(&self) -> io::Result<()> {
        let mut entries = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?.path();
            if !entry.is_dir() {
                continue;
            }
            let state = entry.join("state.json");
            let kept = fs::read(&state).ok().and_then(|text| serde_json::from_slice::<Kept>(&text).ok());
            // A test's copy is gone when the test ends, not what it holds.
            match kept.filter(|kept| self.by_content || Path::new(&kept.project).join("project.godot").is_file()) {
                Some(_) => entries.push((state.metadata()?.modified()?, entry)),
                None => _ = fs::remove_dir_all(entry),
            }
        }
        entries.sort();
        for (_, entry) in entries.iter().rev().skip(self.most) {
            _ = fs::remove_dir_all(entry);
        }
        Ok(())
    }
}

/// Puts a kept import into the copy of its project, and says what it lacks.
fn give(kept: &Kept, entry: &Path, now: &Files, scratch: &Path) -> io::Result<Left> {
    let target = scratch.join("project");
    clone(&[entry.join("godot")], &target.join(".godot"))?;
    for path in &kept.generated {
        // Godot's version of a file the project has not changed since.
        if kept.files.get(path) == now.get(path) && now.contains_key(owner(path)) {
            copy_file(&entry.join("generated").join(path), &target.join(path))?;
        }
    }
    // `prune` drops the entries unused for longest.
    File::options().append(true).open(entry.join("state.json"))?.set_modified(SystemTime::now())?;
    if needs_import(&kept.files, now, &kept.identities, &target)? {
        return Ok(Left::Update);
    }
    copy_file(&entry.join("project.godot"), &target.join("project.godot"))?;
    copy_file(&entry.join("import-output.log"), &scratch.join("import-output.log"))?;
    Ok(Left::Ready)
}

fn carry(before: &Path, scratch: &Path, project: &Path) -> io::Result<Left> {
    let (was, now) = (signatures(before, true)?, signatures(project, true)?);
    let copy = scratch.join("project");
    fs::rename(copy.join(".godot"), project.join(".godot"))?;
    for path in generated(&copy) {
        // What Godot wrote next to a file: again for the files still there.
        let (made, to) = (copy.join(&path), project.join(&path));
        if was.get(&path) == now.get(&path) && now.contains_key(owner(&path)) && !same(&to, &made)? {
            copy_file(&made, &to)?;
        }
    }
    Ok(if needs_import(&was, &now, &identities(&was, &copy)?, project)? { Left::Update } else { Left::Ready })
}

/// Godot 4.8 can crash when its first import finds an extension it has not
/// loaded: this names them all first, as its own list would.
fn extensions(project: &Path) -> io::Result<()> {
    let mut found = list(project, true);
    found.retain(|path| path.ends_with(".gdextension"));
    found.sort();
    fs::create_dir_all(project.join(".godot"))?;
    fs::write(project.join(".godot/extension_list.cfg"), found.iter().map(|path| format!("res://{path}\n")).collect::<String>())
}

fn run(arguments: &[&str]) -> io::Result<()> {
    let by_content = std::env::var_os("WORKBENCH_IMPORT_BY_CONTENT").is_some_and(|value| !value.is_empty());
    let say = |left| {
        println!("{}", match left { Left::Ready => "ready", Left::Update => "update", Left::New => "new" });
    };
    match *arguments {
        ["copy", project, scratch, cache, key] => say(Imports::new(cache, key, by_content).copy(project.as_ref(), scratch.as_ref())?),
        ["save", project, scratch, cache, key] => Imports::new(cache, key, by_content).save(project.as_ref(), scratch.as_ref())?,
        ["forget", project, cache] if !by_content => Imports::new(cache, "", false).forget(project.as_ref(), None)?,
        ["forget", project, cache, scratch] => Imports::new(cache, "", by_content).forget(project.as_ref(), Some(scratch.as_ref()))?,
        ["extensions", project] => extensions(project.as_ref())?,
        ["carry", before, scratch, project] => say(carry(before.as_ref(), scratch.as_ref(), project.as_ref())?),
        _ => return Err(io::Error::other("launch with open.sh")),
    }
    Ok(())
}

fn main() {
    let arguments: Vec<String> = std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned()).collect();
    if let Err(error) = run(&arguments.iter().map(String::as_str).collect::<Vec<_>>()) {
        eprintln!("kept-import: {error}");
        std::process::exit(1);
    }
}
