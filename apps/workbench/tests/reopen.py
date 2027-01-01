"""Opens a project again and again, and checks what open.sh keeps of its import.

Usage: reopen.py PROJECT SCENE, on a disposable project.
After each change, the copy must hold what an import from scratch gives: the
classes, the UIDs, the imported files and the settings Godot writes for them.
"""
try:
    import fcntl
except ImportError:
    fcntl = None
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time

# Windows does not run a script by its first line.
SHELL = ["sh"] if sys.platform == "win32" else []
editor = Path(__file__).resolve().parent.parent
project, scene = Path(sys.argv[1]).resolve(), sys.argv[2]
imports = Path(os.environ.get("WORKBENCH_CACHE") or editor / ".build").resolve() / "imports"
SAID = {
    "new": "Importation de la copie de prévisualisation…",
    "update": "Importation des changements…",
    "ready": "Importation inchangée depuis la dernière ouverture.",
}


def prepare():
    """The preview copy open.sh makes, and what it did about the import."""
    env = dict(os.environ, WORKBENCH_STEP="import", WORKBENCH_KEEP_PREVIEW="1")
    began = time.monotonic()
    test_build = ["--test"] if os.environ.get("WORKBENCH_HEADLESS") else []
    run = subprocess.run([*SHELL, editor / "open.sh", *test_build, project, scene], env=env, capture_output=True, text=True)
    assert run.returncode == 0, run.stdout + run.stderr
    scratch = Path(re.search(r"^Copie temporaire : (.*)$", run.stdout, re.M)[1])
    did = [state for state, text in SAID.items() if text in run.stdout]
    assert len(did) == 1, run.stdout
    return scratch, did[0], time.monotonic() - began


def uids(path):
    """uid_cache.bin: a count, then each id, the length of its path and the path."""
    data, found, at = path.read_bytes(), {}, 4
    for _ in range(struct.unpack_from("<I", data)[0]):
        uid, length = struct.unpack_from("<qi", data, at)
        found[uid] = data[at + 12:at + 12 + length]
        at += 12 + length
    return found


def result(copy):
    godot = copy / ".godot"
    classes = (godot / "global_script_class_cache.cfg").read_text()
    files = {
        path.relative_to(copy).as_posix(): hashlib.sha1(path.read_bytes()).hexdigest()
        for path in copy.rglob("*")
        if path.is_file() and ".godot" not in path.parts and "__workbench" not in path.parts
    }
    # Only the imported files in use: Godot leaves those of a file that is gone.
    imported = {}
    for path in copy.rglob("*.import"):
        for name in re.findall(r'res://(\.godot/imported/[^"]+)', path.read_text()):
            data = copy / name
            # Two imports of a model from scratch differ: Godot draws random ids.
            imported[name] = data.is_file() and (data.suffix == ".scn" or hashlib.sha1(data.read_bytes()).hexdigest())
    return {
        "classes": sorted(re.findall(r"\{.*?\}", classes, re.S)),
        "uids": uids(godot / "uid_cache.bin"),
        "extensions": (godot / "extension_list.cfg").read_text().split(),
        "imported": imported,
        "files": files,
    }


def kept_entry():
    """Where open.sh keeps the import of this project."""
    found = []
    for state in imports.glob("*/state.json"):
        try:
            if Path(json.loads(state.read_text(encoding="utf-8"))["project"]) == project:
                found.append(state.parent)
        except (OSError, ValueError):
            # Another test replaces its own.
            continue
    [entry] = found
    return entry


def check(name, expected):
    scratch, did, seconds = prepare()
    try:
        assert did == expected, f"{name}: {did} instead of {expected}"
        kept = result(scratch / "project")
    finally:
        shutil.rmtree(scratch)
    if expected == "new":
        print(f"REOPEN {name}: new, {seconds:.1f}s", flush=True)
        return kept
    reference = Path(tempfile.mkdtemp(prefix="kept.", dir=project.parent))
    try:
        # The kept entry aside, the same project from scratch.
        shutil.move(entry, reference / "entry")
        scratch, did, slow = prepare()
        assert did == "new"
        fresh = result(scratch / "project")
        shutil.rmtree(scratch)
        # Other tests drop the entries they cannot read, such as one half removed.
        with (entry.parent / "lock").open("w") as lock:
            if fcntl:
                fcntl.flock(lock, fcntl.LOCK_EX)
            shutil.rmtree(entry)
            shutil.move(reference / "entry", entry)
    finally:
        shutil.rmtree(reference)
    for part in fresh:
        if kept[part] != fresh[part]:
            if isinstance(fresh[part], dict):
                keys = kept[part].keys() | fresh[part].keys()
                differences = {key: (kept[part].get(key), fresh[part].get(key)) for key in keys if kept[part].get(key) != fresh[part].get(key)}
            else:
                differences = (kept[part], fresh[part])
            raise SystemExit(f"REOPEN FAIL {name}: {part} (kept, fresh): {differences}")
    print(f"REOPEN {name}: {expected}, {seconds:.1f}s against {slow:.1f}s", flush=True)
    return kept


def edit(path, change):
    file = project / path
    file.write_text(change(file.read_text()))


script, picture = project / "reopen_probe.gd", project / "reopen_probe.png"
original = (project / scene).read_bytes()
script.write_text("class_name ReopenProbe\nextends Node\n")
(project / "reopen_probe.gd.uid").write_text("uid://b4reopenprobe1\n")
pictures = [path for path in project.rglob("*.png") if ".godot" not in path.parts][:2]
shutil.copy(pictures[0], picture)
# With a UID of its own, as in a project Godot has opened: a new one is random.
settings = Path(f"{pictures[0]}.import").read_text().replace(pictures[0].name, picture.name)
Path(f"{picture}.import").write_text(re.sub(r'uid="[^"]*"', 'uid="uid://b4reopenprobe2"', settings))

check("first opening", "new")
entry = kept_entry()
check("no change", "ready")
edit(scene, lambda text: text + "\n")
script.write_text("class_name ReopenProbe\nextends Node\n\nvar speed := 2\n")
kept = check("scene and script edited", "ready")
assert kept["files"]["reopen_probe.gd"] == hashlib.sha1(script.read_bytes()).hexdigest()
(project / "notes.txt").write_text("a note\n")
check("text file added", "ready")
script.write_text("class_name ReopenOther\nextends Node3D\n")
kept = check("class renamed", "update")
assert any("ReopenOther" in entry for entry in kept["classes"])
shutil.copy(pictures[1], picture)
check("picture replaced", "update")
for name in ("reopen_probe.gd", "reopen_probe.gd.uid", "reopen_probe.png", "reopen_probe.png.import", "notes.txt"):
    (project / name).unlink()
kept = check("files deleted", "update")
assert not any("Reopen" in entry for entry in kept["classes"])
(entry / "state.json").write_text("{")
check("damaged entry", "new")
(project / scene).write_bytes(original)
print("REOPEN PASS", flush=True)
