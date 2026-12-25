//! Moves, renames and removes files of a project, and keeps the links to
//! them. Godot keeps a file's `.import` and `.uid` next to it, and writes its
//! path in the scenes, the resources and `project.godot`. Godot's own editor
//! does not follow the paths written in scripts; here they follow too.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The text files that may name another file of the project.
const TEXTS: [&str; 10] = ["tscn", "tres", "gd", "gdshader", "gdshaderinc", "godot", "cfg", "gdextension", "json", "theme"];
/// What Godot keeps next to a file.
const SIDECARS: [&str; 2] = [".import", ".uid"];

/// A file or a folder that changes place. Paths are relative to the project.
#[derive(Clone, Debug)]
pub struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
    pub folder: bool,
}

/// Where `from`, as `res://` text, is named in a text: after a quote, or after
/// the `*` of an autoload, and up to the end of the path or a part of it.
fn mentions(text: &str, from: &str, folder: bool) -> Vec<usize> {
    let path = format!("res://{from}");
    text.match_indices(&path)
        .map(|(at, _)| at)
        .filter(|&at| {
            let after = &text[at + path.len()..];
            text[..at].ends_with(['"', '\'', '*'])
                && (after.starts_with(['"', '\'']) || after.starts_with("::") || (folder && after.starts_with('/')))
        })
        .collect()
}

impl Move {
    /// Where a file of the project is after the move, if it moves.
    pub fn target(&self, file: &Path) -> Option<PathBuf> {
        if file == self.from {
            return Some(self.to.clone());
        }
        let inside = file.strip_prefix(&self.from).ok().filter(|_| self.folder)?;
        Some(self.to.join(inside))
    }

    pub fn mentioned(&self, text: &str) -> bool {
        !mentions(text, &self.from.to_string_lossy(), self.folder).is_empty()
    }

    /// The text with the new paths, or nothing when it names none.
    fn relink(&self, text: &str) -> Option<String> {
        let from = self.from.to_string_lossy();
        let found = mentions(text, &from, self.folder);
        if found.is_empty() {
            return None;
        }
        let mut linked = String::with_capacity(text.len());
        let mut last = 0;
        for at in found {
            linked.push_str(&text[last..at]);
            linked.push_str("res://");
            linked.push_str(&self.to.to_string_lossy());
            last = at + "res://".len() + from.len();
        }
        linked.push_str(&text[last..]);
        Some(linked)
    }
}

/// Where a file is after several moves of different files.
pub fn target(changes: &[Move], file: &Path) -> Option<PathBuf> {
    changes.iter().find_map(|change| change.target(file))
}

/// The text with the new paths of every move, or nothing when it names none.
fn relink(changes: &[Move], text: &str) -> Option<String> {
    let mut linked: Option<String> = None;
    for change in changes {
        linked = change.relink(linked.as_deref().unwrap_or(text)).or(linked);
    }
    linked
}

/// Every file of the project, without the hidden ones, the links and the preview's.
fn files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(root.join(&folder)) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') || name.to_string_lossy().starts_with("__workbench") {
                continue;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(folder.join(name)),
                Ok(kind) if kind.is_file() => files.push(folder.join(name)),
                _ => {}
            }
        }
    }
    files.sort();
    files
}

fn texts(root: &Path) -> impl Iterator<Item = (PathBuf, String)> {
    files(root).into_iter().filter_map(move |file| {
        let extension = file.extension()?.to_str()?;
        let text = TEXTS.contains(&extension).then(|| std::fs::read_to_string(root.join(&file)).ok()).flatten()?;
        Some((file, text))
    })
}

/// The text of every scene of the project, by its path in it.
pub fn scenes(root: &Path) -> Vec<(PathBuf, String)> {
    let scene = |file: &PathBuf| file.extension().is_some_and(|extension| extension == "tscn");
    files(root).into_iter().filter(scene).filter_map(|file| Some((file.clone(), std::fs::read_to_string(root.join(file)).ok()?))).collect()
}

fn beside(file: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(file);
    name.push(suffix);
    name.into()
}

/// Writes a file whole or not at all, with the permissions it had.
fn replace(path: &Path, text: &str) -> io::Result<()> {
    let mut staged = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    staged.write_all(text.as_bytes())?;
    staged.as_file().set_permissions(path.metadata()?.permissions())?;
    staged.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// Whether two paths are the same file, as `Coin` and `coin` on a Mac.
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (a.symlink_metadata(), b.symlink_metadata()) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    }
}

/// Moves files and folders and links the project to their new place. Returns
/// the files that named them, where they were. When a step fails, all is put back.
pub fn relocate(root: &Path, changes: &[Move]) -> io::Result<Vec<PathBuf>> {
    let mut renames = Vec::new();
    for change in changes {
        if change.folder && change.to.starts_with(&change.from) && change.to != change.from {
            return Err(io::Error::other("Un dossier ne va pas dans lui-même."));
        }
        renames.push((root.join(&change.from), root.join(&change.to)));
        if !change.folder {
            renames.extend(
                SIDECARS.map(|suffix| (root.join(beside(&change.from, suffix)), root.join(beside(&change.to, suffix)))).into_iter().filter(|(from, _)| from.is_file()),
            );
        }
    }
    if let Some((_, to)) = renames.iter().find(|(from, to)| to.symlink_metadata().is_ok() && !same_file(from, to)) {
        return Err(io::Error::other(format!("{} existe déjà.", to.file_name().unwrap_or_default().to_string_lossy())));
    }
    let linked: Vec<(PathBuf, String, String)> =
        texts(root).filter_map(|(file, text)| relink(changes, &text).map(|linked| (file, text, linked))).collect();
    let mut written = 0;
    let mut renamed = 0;
    let result = (|| {
        for (file, _, text) in &linked {
            replace(&root.join(file), text)?;
            written += 1;
        }
        for (from, to) in &renames {
            std::fs::rename(from, to)?;
            renamed += 1;
        }
        Ok(())
    })();
    if let Err(error) = result {
        for (from, to) in renames[..renamed].iter().rev() {
            let _ = std::fs::rename(to, from);
        }
        for (file, text, _) in &linked[..written] {
            let _ = replace(&root.join(file), text);
        }
        return Err(error);
    }
    Ok(linked.into_iter().map(|(file, _, _)| file).collect())
}

/// The `uid://` of a file: in its `.uid`, its `.import` or its own first line.
pub fn uid(root: &Path, file: &Path) -> Option<String> {
    if let Ok(text) = std::fs::read_to_string(root.join(beside(file, ".uid"))) {
        return Some(text.trim().to_owned());
    }
    let import = std::fs::read_to_string(root.join(beside(file, ".import"))).ok();
    let own = || {
        let scene = file.extension().is_some_and(|extension| extension == "tscn" || extension == "tres");
        let text = scene.then(|| std::fs::read_to_string(root.join(file)).ok()).flatten()?;
        text.lines().next().map(str::to_owned)
    };
    let text = import.or_else(own)?;
    let start = text.find("uid=\"")? + 5;
    let id = &text[start..start + text[start..].find('"')?];
    id.starts_with("uid://").then(|| id.to_owned())
}

/// The ids of the files a path holds, itself or what the folder has: `(uid, file)`.
pub fn ids(root: &Path, path: &Path) -> Vec<(String, PathBuf)> {
    files(root).into_iter().filter(|file| file.starts_with(path)).filter_map(|file| Some((uid(root, &file)?, file))).collect()
}

/// The files that name one of these, or a file of one of these folders, by path
/// or by id.
pub fn users(root: &Path, paths: &[(PathBuf, bool)]) -> Vec<PathBuf> {
    let removed: Vec<Move> = paths.iter().map(|(path, folder)| Move { from: path.clone(), to: PathBuf::new(), folder: *folder }).collect();
    let ids: Vec<String> = paths.iter().flat_map(|(path, _)| ids(root, path)).map(|(id, _)| format!("\"{id}\"")).collect();
    texts(root)
        .filter(|(file, _)| !paths.iter().any(|(path, _)| file.starts_with(path)))
        .filter(|(_, text)| removed.iter().any(|removed| removed.mentioned(text)) || ids.iter().any(|id| text.contains(id) || text.contains(&id.replacen('"', "\"*", 1))))
        .map(|(file, _)| file)
        .collect()
}

/// Puts a file with what Godot keeps next to it, or a folder, in the trash.
/// Tests name a folder of theirs instead.
pub fn trash(root: &Path, path: &Path) -> io::Result<()> {
    let own = std::env::var_os("WORKBENCH_TRASH").map(PathBuf::from);
    let beside = SIDECARS.map(|suffix| root.join(beside(path, suffix))).into_iter().filter(|file| file.is_file());
    for file in std::iter::once(root.join(path)).chain(beside) {
        match &own {
            Some(trash) => std::fs::rename(&file, trash.join(file.file_name().unwrap_or_default()))?,
            None => system_trash(&file)?,
        }
    }
    Ok(())
}

fn system_trash(file: &Path) -> io::Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let text = file.to_str().ok_or_else(|| io::Error::other("Ce nom n’est pas du texte."))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|error| io::Error::other(error.localizedDescription().to_string()))
}

/// The preview's copy loses the same files, for good.
pub fn remove(root: &Path, path: &Path) -> io::Result<()> {
    let file = root.join(path);
    if file.is_dir() {
        return std::fs::remove_dir_all(file);
    }
    for suffix in SIDECARS {
        let _ = std::fs::remove_file(root.join(beside(path, suffix)));
    }
    std::fs::remove_file(file)
}

/// A name Godot accepts for a file, without the spaces around it.
pub fn valid_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name.starts_with('.') || name.starts_with("__workbench") || name.contains(['/', '\\', ':', '*', '?', '"', '\'', '<', '>', '|', '%']) {
        return Err("Entrez un nom sans point au début ni / \\ : * ? \" ' < > | %.".into());
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        for (name, text) in files {
            std::fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            std::fs::write(root.join(name), text).unwrap();
        }
        (temporary, root)
    }

    fn read(root: &Path, name: &str) -> String {
        std::fs::read_to_string(root.join(name)).unwrap()
    }

    fn change(from: &str, to: &str, folder: bool) -> Move {
        Move { from: from.into(), to: to.into(), folder }
    }

    #[test]
    fn a_file_moves_with_its_sidecars_and_its_links_only() {
        let (_keep, root) = project(&[
            ("a.gd", "extends Node\n"),
            ("a.gd.uid", "uid://abc\n"),
            ("project.godot", "[autoload]\n\nA=\"*res://a.gd\"\n"),
            ("s.tscn", "[ext_resource path=\"res://a.gd\" id=\"1\"]\nx = \"res://a.gd2\"\ny = \"see res://a.gd\"\nz = \"res://a.gd::3\"\n"),
            ("b.gd", "const A = preload('res://a.gd')\n"),
            ("notes.txt", "\"res://a.gd\""),
            ("deep/.keep", ""),
        ]);
        assert_eq!(users(&root, &[("a.gd".into(), false)]), ["b.gd", "project.godot", "s.tscn"].map(PathBuf::from));
        let linked = relocate(&root, &[change("a.gd", "deep/new.gd", false)]).unwrap();
        assert_eq!(linked, ["b.gd", "project.godot", "s.tscn"].map(PathBuf::from));
        assert_eq!(read(&root, "project.godot"), "[autoload]\n\nA=\"*res://deep/new.gd\"\n");
        assert_eq!(read(&root, "s.tscn"), "[ext_resource path=\"res://deep/new.gd\" id=\"1\"]\nx = \"res://a.gd2\"\ny = \"see res://a.gd\"\nz = \"res://deep/new.gd::3\"\n");
        assert_eq!(read(&root, "b.gd"), "const A = preload('res://deep/new.gd')\n");
        assert_eq!(read(&root, "deep/new.gd.uid"), "uid://abc\n");
        assert!(!root.join("a.gd").exists() && !root.join("a.gd.uid").exists());
        assert_eq!(ids(&root, Path::new("deep")), [("uid://abc".to_owned(), PathBuf::from("deep/new.gd"))]);
    }

    #[test]
    fn a_folder_moves_with_the_links_between_its_files() {
        let (_keep, root) = project(&[
            ("coin/coin.tscn", "[gd_scene format=3 uid=\"uid://c\"]\npath=\"res://coin/coin.gd\"\n"),
            ("coin/coin.gd", ""),
            ("coins/x.gd", ""),
            ("game.tscn", "\"res://coin/coin.tscn\" \"res://coins/x.gd\" \"res://coin\"\n"),
            ("by_id.gd", "load(\"uid://c\")\n"),
        ]);
        assert_eq!(users(&root, &[("coin".into(), true)]), ["by_id.gd", "game.tscn"].map(PathBuf::from));
        relocate(&root, &[change("coin", "items/coin", true)]).unwrap_err();
        assert_eq!(read(&root, "game.tscn"), "\"res://coin/coin.tscn\" \"res://coins/x.gd\" \"res://coin\"\n", "a failed move changes nothing");
        std::fs::create_dir(root.join("items")).unwrap();
        relocate(&root, &[change("coin", "items/coin", true)]).unwrap();
        assert_eq!(read(&root, "items/coin/coin.tscn"), "[gd_scene format=3 uid=\"uid://c\"]\npath=\"res://items/coin/coin.gd\"\n");
        assert_eq!(read(&root, "game.tscn"), "\"res://items/coin/coin.tscn\" \"res://coins/x.gd\" \"res://items/coin\"\n");
        assert!(relocate(&root, &[change("items", "items/coin/items", true)]).is_err());
    }

    #[test]
    fn never_moves_over_a_file_but_changes_the_case_of_a_name() {
        let (_keep, root) = project(&[("a.gd", "a"), ("b.gd", "b"), ("c.gd", ""), ("d.gd.uid", "")]);
        assert!(relocate(&root, &[change("a.gd", "b.gd", false)]).unwrap_err().to_string().contains("existe déjà"));
        assert_eq!((read(&root, "a.gd"), read(&root, "b.gd")), ("a".into(), "b".into()));
        relocate(&root, &[change("a.gd", "A.gd", false)]).unwrap();
        assert!(files(&root).contains(&PathBuf::from("A.gd")));
    }

    #[test]
    fn several_files_move_together_and_come_back() {
        let texts = [
            ("a.tscn", "path=\"res://b.gd\" path=\"res://c/d.png\"\n"),
            ("b.gd", "load(\"res://a.tscn\")\n"),
            ("c/d.png", ""),
            ("game.tscn", "\"res://a.tscn\" \"res://b.gd\" \"res://c/d.png\"\n"),
            ("to/x.gd", ""),
        ];
        let (_keep, root) = project(&texts);
        assert_eq!(users(&root, &[("a.tscn".into(), false), ("b.gd".into(), false)]), [PathBuf::from("game.tscn")]);
        let moves = [change("a.tscn", "to/a.tscn", false), change("b.gd", "to/b.gd", false), change("c", "to/c", true)];
        relocate(&root, &moves).unwrap();
        assert_eq!(read(&root, "to/a.tscn"), "path=\"res://to/b.gd\" path=\"res://to/c/d.png\"\n");
        assert_eq!(read(&root, "game.tscn"), "\"res://to/a.tscn\" \"res://to/b.gd\" \"res://to/c/d.png\"\n");
        assert_eq!(target(&moves, Path::new("c/d.png")), Some("to/c/d.png".into()));
        let back: Vec<Move> = moves.iter().map(|change| Move { from: change.to.clone(), to: change.from.clone(), folder: change.folder }).collect();
        relocate(&root, &back).unwrap();
        for (name, text) in texts {
            assert_eq!(read(&root, name), text);
        }
        // One name already taken, and none of them moves.
        std::fs::write(root.join("to/b.gd"), "").unwrap();
        relocate(&root, &moves).unwrap_err();
        assert!(root.join("a.tscn").exists() && read(&root, "game.tscn") == texts[3].1);
    }

    #[test]
    fn refuses_names_godot_refuses() {
        assert_eq!(valid_name(" été 1.gd "), Ok("été 1.gd"));
        for name in ["", " ", ".a", "a/b", "a:b", "a\"", "a%", "__workbench"] {
            assert!(valid_name(name).is_err(), "{name}");
        }
    }
}
