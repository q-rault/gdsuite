"""Imports a project for the independent checks of an end-to-end mode.

    check_import.py BEFORE PROJECT CACHE GODOT LOG

PROJECT is what the mode left, BEFORE is a copy of what it started from. Godot
imports BEFORE once, without Workbench, and CACHE keeps the result by content.
PROJECT takes it, then Godot imports what the mode changed. When the mode only
changed what an import does not read, such as the nodes of a scene, there is
nothing to import: `preview_cache.needs_import` decides, as when Workbench opens
a project, and the `reopen` mode compares its choices with imports from scratch.

The import comes from Godot alone: nothing that the editor or its preview made
gets in. `check.sh e2e --isolated` imports each project from scratch instead.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

# Before the module, which reads it once: the kept imports are found by content.
os.environ["WORKBENCH_IMPORT_BY_CONTENT"] = "1"
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import preview_cache

LIMIT = 120
# What decides of the result, besides the project and Godot.
CODE = (Path(__file__), Path(preview_cache.__file__))


def run(godot, project, log):
    with log.open("ab") as output:
        done = subprocess.run([godot, "--headless", "--path", project, "--import"], stdin=subprocess.DEVNULL, stdout=output, stderr=output, timeout=LIMIT)
    if done.returncode:
        raise SystemExit(f"Godot's import ended with {done.returncode}")


def said_error(log):
    return b"ERROR" in log.read_bytes()


def content(entry):
    """Changes when a file of an entry does, or is lost. About 1.5 MB to read."""
    found = hashlib.sha1()
    for path in sorted(path for path in entry.rglob("*") if path.is_file() and path != entry / "content"):
        found.update(json.dumps([str(path.relative_to(entry)), path.stat().st_size]).encode())
        found.update(path.read_bytes())
    return found.hexdigest()


def whole(entry, key):
    """Whether an entry is as it was kept."""
    try:
        return preview_cache.read_entry(entry, key) is not None and (entry / "content").read_text() == content(entry)
    except OSError:
        return False


def kept(before, cache, godot, key):
    """The entry of BEFORE in the cache, which this makes the first time."""
    entry = preview_cache.entry_of(cache, before, key, preview_cache.signatures(before))
    # Modes that start together share most projects: the others wait for the first.
    with preview_cache.locked(cache.parent / f"{cache.name}-locks" / entry.name):
        if not whole(entry, key):
            # Or Godot would start from the damaged one.
            shutil.rmtree(entry, ignore_errors=True)
            with tempfile.TemporaryDirectory(prefix="swb-import.", dir=before.parent) as folder:
                scratch = Path(folder)
                preview_cache.copy(before, scratch, cache, key)
                log = scratch / "import-output.log"
                run(godot, scratch / "project", log)
                if said_error(log):
                    # Said again at each import: never kept.
                    return None
                preview_cache.save(before, scratch, cache, key)
                (entry / "content").write_text(content(entry))
        os.utime(entry)
        return entry


def take(entry, key, project):
    """Gives PROJECT the import of what it was. Whether Godot must import more."""
    state = preview_cache.read_entry(entry, key)
    files, now = state["files"], preview_cache.signatures(project)
    preview_cache.clone(entry / "godot", target=project / ".godot")
    for path in state["generated"]:
        # What Godot wrote next to a file: again for the files still there.
        if files.get(path) == now.get(path) and os.path.splitext(path)[0] in now:
            shutil.copy2(entry / "generated" / path, project / path)
    return preview_cache.needs_import(files, now, state["identities"], project)


def main(before, project, cache, godot, log):
    before, project, cache, log = map(Path, (before, project, cache, log))
    log.write_bytes(b"")
    # Not from scratch: the mode, or its fixtures, imported this one already.
    entry = key = None
    if not (project / ".godot").exists():
        version = subprocess.check_output([godot, "--version"], text=True).strip()
        code = hashlib.sha1(b"".join(path.read_bytes() for path in CODE)).hexdigest()
        key = json.dumps(["checks", version, code])
        entry = kept(before, cache, godot, key)
    if entry and not take(entry, key, project):
        print("IMPORT kept", flush=True)
        return
    print("IMPORT by Godot", "of what changed" if entry else "from scratch", flush=True)
    run(godot, project, log)


if __name__ == "__main__":
    main(*sys.argv[1:])
