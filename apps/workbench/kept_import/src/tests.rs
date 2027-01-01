//! The rules of the kept imports, without Godot.

use super::*;
use std::collections::BTreeSet;
use std::time::Duration;
use tempfile::TempDir;

struct Folder {
    _folder: TempDir,
    root: PathBuf,
    project: PathBuf,
    imports: Imports,
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

impl Folder {
    fn new(by_content: bool) -> Self {
        // A short path: a socket's cannot be long.
        let temporary = if cfg!(unix) { "/tmp".into() } else { std::env::temp_dir() };
        let folder = tempfile::tempdir_in(temporary.canonicalize().unwrap()).unwrap();
        let root = folder.path().to_owned();
        let imports = Imports::new(root.join("imports").to_str().unwrap(), "k", by_content);
        let new = Self { _folder: folder, project: root.join("project"), root, imports };
        new.write("project.godot", "");
        new.write("a.tscn", "[gd_scene format=3 uid=\"uid://a\"]\n");
        new.write("a.gd", "extends Node\n");
        new
    }

    fn write(&self, path: &str, text: &str) {
        write(&self.project.join(path), text);
    }

    fn scratch(&self) -> PathBuf {
        tempfile::tempdir_in(&self.root).unwrap().keep()
    }

    fn open(&self) -> (PathBuf, Left) {
        let scratch = self.scratch();
        let left = self.imports.copy(&self.project, &scratch).unwrap();
        (scratch, left)
    }

    fn left(&self) -> Left {
        self.open().1
    }

    fn open_with(&mut self, key: &str) -> (PathBuf, Left) {
        let usual = std::mem::replace(&mut self.imports.key, key.into());
        let opened = self.open();
        self.imports.key = usual;
        opened
    }

    /// Opens the project, imports it as Godot would, and keeps the result.
    fn keep(&self, import: impl Fn(&Path)) -> PathBuf {
        let (scratch, _) = self.open();
        fs::create_dir_all(scratch.join("project/.godot")).unwrap();
        import(&scratch.join("project"));
        write(&scratch.join("import-output.log"), "WARNING: x\n");
        self.imports.save(&self.project, &scratch).unwrap();
        scratch
    }

    fn entries(&self) -> BTreeSet<PathBuf> {
        fs::read_dir(&self.imports.root).unwrap().map(|entry| entry.unwrap().path()).filter(|path| path.is_dir()).collect()
    }

    /// The same content in another folder, with other dates.
    fn move_away(&mut self) {
        let moved = self.scratch().join("project");
        for path in list(&self.project, false) {
            write(&moved.join(&path), &read(&self.project.join(&path)));
        }
        fs::remove_dir_all(&self.project).unwrap();
        self.project = moved;
    }
}

#[test]
fn what_needs_an_import() {
    let mut folder = Folder::new(false);
    folder.write("ignored/.gdignore", "");
    folder.write("ignored/big.png", "1");
    folder.keep(|_| {});
    assert_eq!(folder.left(), Left::Ready);
    assert_eq!(folder.open_with("other Godot").1, Left::New);
    for (path, text, left) in [
        ("a.gd", "extends Node\nvar x = 1\n", Left::Ready),
        ("a.gd", "extends Node2D\n", Left::Update),
        ("a.gd", "extends Node\n", Left::Ready),
        ("a.gd", "extends Node\r\nvar x = 1\r\n", Left::Ready),
        ("a.tscn", "[gd_scene format=3 uid=\"uid://a\"]\n[node]\n", Left::Ready),
        ("a.tscn", "[gd_scene format=3 uid=\"uid://b\"]\n", Left::Update),
        ("a.tscn", "[gd_scene other_uid=\"uid://b\" uid=\"uid://a\"]\n", Left::Ready),
        ("notes.md", "x", Left::Ready),
        ("ignored/big.png", "2", Left::Ready),
        ("project.godot", "[x]\n", Left::Update),
    ] {
        folder.write(path, text);
        assert_eq!(folder.left(), left, "{path}: {text}");
    }
}

#[test]
fn by_content_any_change_needs_an_import() {
    let folder = Folder::new(true);
    folder.keep(|_| {});
    // The same size: only the content tells.
    folder.write("a.gd", "extends Nodf\n");
    assert_eq!(folder.left(), Left::New);
    folder.write("a.gd", "extends Node\n");
    assert_eq!(folder.left(), Left::Ready);
}

#[test]
fn by_content_another_folder_finds_the_import() {
    let mut folder = Folder::new(true);
    folder.keep(|_| {});
    folder.move_away();
    assert_eq!(folder.left(), Left::Ready);
    assert_eq!(folder.open_with("other Godot").1, Left::New);
}

#[test]
fn new_files_need_an_import() {
    for (by_content, left) in [(false, Left::Update), (true, Left::New)] {
        let folder = Folder::new(by_content);
        folder.keep(|_| {});
        folder.write("b.gd", "");
        assert_eq!(folder.left(), left);
    }
}

#[test]
fn a_damaged_import_is_made_again() {
    for by_content in [false, true] {
        let folder = Folder::new(by_content);
        let damages: [fn(&Path); 4] = [
            |file| write(file, ""),
            |file| write(file, "other"),
            |file| fs::remove_file(file).unwrap(),
            |file| write(&file.with_file_name("b.ctex"), ""),
        ];
        for damage in damages {
            folder.keep(|copy| write(&copy.join(".godot/imported/a.ctex"), "image"));
            assert_eq!(folder.left(), Left::Ready);
            let entry = folder.entries().pop_first().unwrap();
            damage(&entry.join("godot/imported/a.ctex"));
            let (scratch, left) = folder.open();
            assert_eq!(left, Left::New);
            assert!(!scratch.join("project/.godot").exists());
        }
        // What it says of itself, too.
        folder.keep(|_| {});
        write(&folder.entries().pop_first().unwrap().join("state.json"), "{");
        assert_eq!(folder.left(), Left::New);
    }
}

#[test]
fn a_session_cannot_change_the_kept_import() {
    for by_content in [false, true] {
        let folder = Folder::new(by_content);
        folder.keep(|_| {});
        let (scratch, _) = folder.open();
        write(&scratch.join("project/.godot/x"), "x");
        write(&scratch.join("project/a.gd"), "x");
        let (scratch, left) = folder.open();
        assert_eq!(left, Left::Ready);
        assert!(!scratch.join("project/.godot/x").exists());
        assert_eq!(read(&folder.project.join("a.gd")), "extends Node\n");
        assert_eq!(read(&scratch.join("import-output.log")), "WARNING: x\n");
    }
}

#[test]
fn settings_godot_wrote_come_back_until_the_project_changes_them() {
    for by_content in [false, true] {
        let mut folder = Folder::new(by_content);
        folder.write("i.png", "");
        folder.write("i.png.import", "old");
        folder.keep(|copy| write(&copy.join("i.png.import"), "by Godot"));
        if by_content {
            folder.move_away();
        }
        let (scratch, left) = folder.open();
        assert_eq!((read(&scratch.join("project/i.png.import")).as_str(), left), ("by Godot", Left::Ready));
        folder.write("i.png.import", "mine");
        let (scratch, left) = folder.open();
        assert_eq!(read(&scratch.join("project/i.png.import")), "mine");
        assert_eq!(left, if by_content { Left::New } else { Left::Update });
    }
}

#[test]
fn a_copy_keeps_the_dates_that_godot_compares() {
    let folder = Folder::new(false);
    let old = SystemTime::now() - Duration::from_secs(5000);
    File::options().append(true).open(folder.project.join("a.gd")).unwrap().set_modified(old).unwrap();
    let copy = folder.open().0.join("project/a.gd");
    let original = folder.project.join("a.gd");
    assert_eq!(copy.metadata().unwrap().modified().unwrap(), original.metadata().unwrap().modified().unwrap());
    copy_file(&original, &folder.root.join("b.gd")).unwrap();
    assert_eq!(folder.root.join("b.gd").metadata().unwrap().modified().unwrap(), original.metadata().unwrap().modified().unwrap());
}

/// Windows lets only an administrator make links.
#[cfg(unix)]
#[test]
fn the_copy_leaves_out_links_outside_and_godot_folders() {
    use std::os::unix::fs::symlink;
    let folder = Folder::new(false);
    folder.write("sub/.godot/x", "");
    folder.write(".git/x", "");
    symlink("a.gd", folder.project.join("inside.gd")).unwrap();
    symlink("../outside", folder.project.join("outside")).unwrap();
    symlink("/private/tmp", folder.project.join("absolute")).unwrap();
    // Locked, as in the Finder: only macOS has it.
    let lock = |flag| {
        if cfg!(target_os = "macos") {
            assert!(std::process::Command::new("chflags").arg(flag).arg(folder.project.join("a.gd")).status().unwrap().success());
        }
    };
    lock("uchg");
    let copied = folder.imports.copy(&folder.project, &folder.scratch());
    let (scratch, _) = folder.open();
    lock("nouchg");
    copied.unwrap();
    let copy = scratch.join("project");
    let names: BTreeSet<_> = fs::read_dir(&copy).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(names, ["project.godot", "a.tscn", "a.gd", "inside.gd", "sub"].map(String::from).into());
    assert_eq!(fs::read_dir(copy.join("sub")).unwrap().count(), 0);
    fs::write(copy.join("a.gd"), "writable").unwrap();
}

#[test]
fn a_link_leaves_the_copy_or_not() {
    let root = Path::new("/copy");
    for (link, to, out) in [
        ("/copy/a", "b", false),
        ("/copy/sub/a", "../b", false),
        ("/copy/sub/a", "..", false),
        ("/copy/sub/a", "./../../copy/b", false),
        ("/copy/a", "../b", true),
        ("/copy/sub/a", "../../copy-2/b", true),
        ("/copy/a", "/copy/b", true),
    ] {
        assert_eq!(files::leaves(root, link.as_ref(), to.as_ref()), out, "{link} -> {to}");
    }
}

#[cfg(unix)]
#[test]
fn a_socket_does_not_prevent_the_copy() {
    for by_content in [false, true] {
        let folder = Folder::new(by_content);
        let _server = std::os::unix::net::UnixListener::bind(folder.project.join("s")).unwrap();
        assert!(folder.open().0.join("project/a.gd").is_file());
    }
}

#[test]
fn projects_that_are_gone_are_dropped() {
    // By content, a test's copy goes away and the next one holds the same.
    for (by_content, left) in [(false, 0), (true, 1)] {
        let folder = Folder::new(by_content);
        folder.keep(|_| {});
        assert_eq!(folder.entries().len(), 1);
        fs::rename(&folder.project, folder.root.join("moved")).unwrap();
        folder.imports.prune().unwrap();
        assert_eq!(folder.entries().len(), left);
    }
}

#[test]
fn the_entries_unused_for_longest_are_dropped() {
    let mut folder = Folder::new(true);
    folder.imports.most = 2;
    let keep = |folder: &mut Folder, key: &str| {
        folder.imports.key = key.into();
        let before = folder.entries();
        folder.keep(|_| {});
        folder.entries().difference(&before).next().unwrap().clone()
    };
    fs::create_dir(&folder.imports.root).unwrap();
    let (old, used) = (keep(&mut folder, "old"), keep(&mut folder, "used"));
    for (entry, at) in [(&old, 1), (&used, 0)] {
        File::options().append(true).open(entry.join("state.json")).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(at)).unwrap();
    }
    // A hit counts as a use.
    assert_eq!(folder.left(), Left::Ready);
    let new = keep(&mut folder, "new");
    assert_eq!(folder.entries(), [used, new].into());
}

#[test]
fn forget() {
    let folder = Folder::new(false);
    let scratch = folder.keep(|_| {});
    // macOS may delete it under a session left open for days.
    fs::remove_file(scratch.join("entry")).unwrap();
    folder.imports.forget(&folder.project, Some(&scratch)).unwrap();
    assert_eq!(folder.left(), Left::New);

    let folder = Folder::new(true);
    folder.keep(|_| {});
    let (scratch, left) = folder.open();
    assert_eq!(left, Left::Ready);
    // The editor saved before it failed: the entry it opened on still goes.
    folder.write("a.gd", "extends Node2D\n");
    folder.imports.forget(&folder.project, Some(&scratch)).unwrap();
    assert!(folder.entries().is_empty());
}

#[test]
fn every_extension_that_godot_sees_is_named() {
    let folder = Folder::new(false);
    for path in ["b.gdextension", "addons/a/a.gdextension", "ignored/.gdignore", "ignored/c.gdextension", ".hidden/d.gdextension"] {
        folder.write(path, "");
    }
    extensions(&folder.project).unwrap();
    assert_eq!(read(&folder.project.join(".godot/extension_list.cfg")), "res://addons/a/a.gdextension\nres://b.gdextension\n");
}
