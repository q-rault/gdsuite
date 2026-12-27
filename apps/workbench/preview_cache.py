"""Keeps what Godot imported between two openings of a project.

    preview_cache.py copy PROJECT SCRATCH CACHE KEY
        Copies the project to SCRATCH/project with the import of the last
        opening, and prints what is left to do: "ready" for nothing, "update"
        when Godot must import the changes, "new" without a usable import.
    preview_cache.py save PROJECT SCRATCH CACHE KEY
        Keeps the import that just succeeded, before the editor changes it.
    preview_cache.py forget PROJECT CACHE [SCRATCH]
        Drops the import of this project: the next opening starts afresh. By
        content (below), the entry is the one SCRATCH was copied for.

An entry is only written here, between the import and the editor: a session
works on its own copy (an APFS clone), so it cannot damage the entry. KEY names
the Godot version and the preview's own files.

With WORKBENCH_IMPORT_BY_CONTENT set, as the end-to-end tests do, an entry is
named after KEY and the content of the files, not after where the project is:
each test opens a new copy of the same files.
"""
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile

try:
    import fcntl
except ImportError:
    fcntl = None
    import msvcrt

KEPT = 12
BY_CONTENT = bool(os.environ.get("WORKBENCH_IMPORT_BY_CONTENT"))
# About 1.5 MB each, twice what a run of every mode makes: those of an older
# KEY or project are never used again, so they are the first to go.
KEPT_BY_CONTENT = 100
SKIPPED = {".git", ".godot", ".build"}
# Godot's import reads nothing from these.
INERT = {".md", ".txt", ".html", ".css"}
# From these, it only keeps what `identity` returns, and their paths.
SOURCES = {".gd", ".tscn", ".tres", ".gdshader", ".gdshaderinc", ".json"}
# The import writes these next to the project's files.
GENERATED = {".import", ".uid"}
CLASS_LINE = re.compile(rb"class_name|extends|@tool|@icon|@abstract")
UID = re.compile(rb'\buid="[^"]*"')


def suffix(path):
    return os.path.splitext(path)[1].lower()


def signatures(root):
    """Each file Godot may import, with what changes when it is written."""
    found = {}
    for folder, folders, files in os.walk(root):
        relative = os.path.relpath(folder, root)
        if ".gdignore" in files:
            # Godot skips this folder, but not the file that says so.
            folders.clear()
            files = [".gdignore"]
        folders[:] = [name for name in folders if not name.startswith(".")]
        for name in files:
            if name == ".DS_Store":
                continue
            path = Path(relative, name).as_posix()
            try:
                info = os.lstat(os.path.join(folder, name))
            except FileNotFoundError:
                continue
            if not BY_CONTENT:
                found[path] = [info.st_size, info.st_mtime_ns, info.st_ctime_ns]
                continue
            # A copy has its own dates: only what the file holds counts.
            file = Path(folder, name)
            if stat.S_ISLNK(info.st_mode):
                data = os.fsencode(os.readlink(file))
            else:
                # Reading a pipe would never end.
                data = file.read_bytes() if stat.S_ISREG(info.st_mode) else b""
            found[path] = [info.st_size, hashlib.sha1(data).hexdigest()]
    return found


def identity(path):
    """What the lists of classes and of UIDs take from a source file."""
    kind = suffix(path)
    if kind == ".gd":
        lines = [line for line in path.read_bytes().splitlines() if CLASS_LINE.search(line)]
        return hashlib.sha1(b"\n".join(lines)).hexdigest()
    if kind in {".tscn", ".tres"}:
        with path.open("rb") as file:
            uid = UID.search(file.readline())
        return uid.group().decode(errors="replace") if uid else ""
    return ""


def needs_import(before, after, identities, project):
    for path in before.keys() | after.keys():
        if before.get(path) == after.get(path) or suffix(path) in INERT:
            continue
        if path not in before or path not in after or suffix(path) not in SOURCES:
            return True
        if identities.get(path) != identity(project / path):
            return True
    return False


def clone(*sources, target):
    if sys.platform == "win32":
        for source in map(Path, sources):
            to = target / source.name if target.is_dir() else target
            if source.is_dir():
                shutil.copytree(source, to, symlinks=True)
            else:
                shutil.copy2(source, to, follow_symlinks=False)
        return
    # -c clones on APFS: no data is copied. -p keeps the dates Godot compares.
    # GNU's own word for a clone falls back to a copy.
    how = ["-cRp"] if sys.platform == "darwin" else ["--reflink=auto", "-Rp"]
    subprocess.run(["cp", *how, *sources, target], check=True)


def copy_project(project, target):
    target.mkdir()
    try:
        clone(*(project / name for name in os.listdir(project) if name not in SKIPPED), target=target)
    except subprocess.CalledProcessError:
        # cp stops on what it cannot copy, like a socket.
        excluded = [f"--exclude={name}" for name in sorted(SKIPPED)]
        subprocess.run(["rsync", "-a", "--safe-links", *excluded, f"{project}/", f"{target}/"], check=True)
    for folder, folders, files in os.walk(target):
        for name in SKIPPED.intersection(folders):
            shutil.rmtree(os.path.join(folder, name))
            folders.remove(name)
        for name in folders + files:
            path = os.path.join(folder, name)
            info = os.lstat(path)
            if getattr(info, "st_flags", 0) & stat.UF_IMMUTABLE:
                # A file locked in the Finder: the copy must stay writable.
                os.chflags(path, info.st_flags & ~stat.UF_IMMUTABLE, follow_symlinks=False)
            if stat.S_ISLNK(info.st_mode) and leaves(target, path):
                os.unlink(path)


def leaves(root, link):
    """Whether a link leads out of the copy, where a write would reach the user's files."""
    to = os.readlink(link)
    inside = os.path.normpath(os.path.join(os.path.dirname(link), to))
    return os.path.isabs(to) or os.path.commonpath([root, inside]) != str(root)


@contextmanager
def locked(root):
    root.mkdir(parents=True, exist_ok=True)
    with (root / "lock").open("w") as lock:
        if fcntl:
            fcntl.flock(lock, fcntl.LOCK_EX)
        else:
            # Ends with the file, as the other one.
            while True:
                try:
                    msvcrt.locking(lock.fileno(), msvcrt.LK_LOCK, 1)
                    break
                except OSError:
                    continue
        yield


def entry_of(root, project, key=None, files=None):
    if BY_CONTENT:
        # With the KEY: the demo build must not replace the normal one's entry.
        name = json.dumps([key, sorted(files.items())]).encode()
    else:
        name = os.fsencode(project)
    return root / hashlib.sha1(name).hexdigest()[:20]


def dates(entry):
    """The size and the date of each file of an entry: nothing writes them once it is kept."""
    found = {}
    for folder, _, files in os.walk(entry):
        for name in files:
            path = os.path.join(folder, name)
            info = os.lstat(path)
            found[os.path.relpath(path, entry)] = [info.st_size, info.st_mtime_ns]
    found.pop("state.json", None)
    return found


def read_entry(entry, key):
    """What an entry holds, or None when it has another KEY or a damaged file."""
    try:
        state = json.loads((entry / "state.json").read_text())
        return state if state["key"] == key and state["dates"] == dates(entry) else None
    except (OSError, ValueError, KeyError):
        return None


def copy(project, scratch, root, key):
    # Before the copy: a file written meanwhile differs again at the next opening.
    now = signatures(project)
    (scratch / "signatures.json").write_text(json.dumps(now))
    target = scratch / "project"
    copy_project(project, target)
    entry = entry_of(root, project, key, now)
    # For `save` and `forget`: the project may have changed by then.
    (scratch / "entry").write_text(entry.name)
    with locked(root):
        state = read_entry(entry, key)
        if state is None:
            return "new"
        try:
            before = state["files"]
            clone(entry / "godot", target=target / ".godot")
            for path in state["generated"]:
                # Godot's version of a file the project has not changed since.
                if before.get(path) == now.get(path) and os.path.splitext(path)[0] in now:
                    shutil.copy2(entry / "generated" / path, target / path)
            os.utime(entry)
            if needs_import(before, now, state["identities"], target):
                return "update"
            shutil.copy2(entry / "project.godot", target / "project.godot")
            shutil.copy2(entry / "import-output.log", scratch / "import-output.log")
            return "ready"
        except (OSError, KeyError, subprocess.CalledProcessError) as error:
            print(f"Import gardé illisible : {error}", file=sys.stderr)
            shutil.rmtree(target / ".godot", ignore_errors=True)
            shutil.rmtree(entry, ignore_errors=True)
            return "new"


def save(project, scratch, root, key):
    target = scratch / "project"
    files = json.loads((scratch / "signatures.json").read_text())
    with locked(root):
        draft = Path(tempfile.mkdtemp(prefix="draft.", dir=root))
        try:
            clone(target / ".godot", target=draft / "godot")
            shutil.copy2(target / "project.godot", draft / "project.godot")
            shutil.copy2(scratch / "import-output.log", draft / "import-output.log")
            generated = []
            for path in signatures(target):
                if suffix(path) not in GENERATED or path.startswith("__workbench/"):
                    continue
                source, made = project / path, target / path
                if not source.is_file() or source.read_bytes() != made.read_bytes():
                    kept = draft / "generated" / path
                    kept.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy2(made, kept)
                    generated.append(path)
            identities = {
                path: identity(target / path)
                for path in files
                if suffix(path) in SOURCES and (target / path).is_file()
            }
            state = {"key": key, "project": str(project), "files": files, "identities": identities, "generated": generated, "dates": dates(draft)}
            (draft / "state.json").write_text(json.dumps(state))
            entry = root / (scratch / "entry").read_text()
            shutil.rmtree(entry, ignore_errors=True)
            draft.rename(entry)
        except BaseException:
            shutil.rmtree(draft, ignore_errors=True)
            raise
        prune(root)


def prune(root):
    """Drops the imports of the projects that are gone, then the oldest ones."""
    entries = []
    for entry in root.iterdir():
        if not entry.is_dir():
            continue
        try:
            project = Path(json.loads((entry / "state.json").read_text())["project"])
            # A test's copy is gone when the test ends, not what it holds.
            gone = not BY_CONTENT and not (project / "project.godot").is_file()
        except (OSError, ValueError, KeyError):
            gone = True
        if gone:
            shutil.rmtree(entry, ignore_errors=True)
        else:
            entries.append(entry)
    entries.sort(key=lambda entry: entry.stat().st_mtime, reverse=True)
    for entry in entries[KEPT_BY_CONTENT if BY_CONTENT else KEPT:]:
        shutil.rmtree(entry, ignore_errors=True)


def main(command, project, *rest):
    project = Path(project)
    if command == "copy":
        scratch, root, key = rest
        print(copy(project, Path(scratch), Path(root), key))
    elif command == "save":
        scratch, root, key = rest
        save(project, Path(scratch), Path(root), key)
    elif command == "forget":
        root, *scratch = map(Path, rest)
        with locked(root):
            if BY_CONTENT:
                # Only the copy knows the name: the project may have changed since.
                entry = root / (scratch[0] / "entry").read_text()
            else:
                # Not from SCRATCH: macOS deletes the old files of /private/tmp.
                entry = entry_of(root, project)
            shutil.rmtree(entry, ignore_errors=True)
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(*sys.argv[1:])
