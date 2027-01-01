"""Imports a project for the independent checks of an end-to-end mode.

    check_import.py BEFORE PROJECT CACHE GODOT LOG KEPT_IMPORT

PROJECT is what the mode left, BEFORE is a copy of what it started from. Godot
imports BEFORE once, without Workbench, and CACHE keeps the result by content.
PROJECT takes it, then Godot imports what the mode changed. When the mode only
changed what an import does not read, such as the nodes of a scene, there is
nothing to import: the program KEPT_IMPORT decides, as when Workbench opens a
project, and the `reopen` mode compares its choices with imports from scratch.

The import comes from Godot alone: nothing that the editor or its preview made
gets in. `check.sh e2e --isolated` imports each project from scratch instead.
"""
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

try:
    import fcntl
except ImportError:
    fcntl = None
    import msvcrt

LIMIT = 120
# What decides of the result, besides the project, Godot and KEPT_IMPORT.
CODE = (Path(__file__),)


def run(godot, project, log):
    with log.open("ab") as output:
        done = subprocess.run([godot, "--headless", "--path", project, "--import"], stdin=subprocess.DEVNULL, stdout=output, stderr=output, timeout=LIMIT)
    if done.returncode:
        raise SystemExit(f"Godot's import ended with {done.returncode}")


def said_error(log):
    return b"ERROR" in log.read_bytes()


@contextmanager
def locked(path):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w") as lock:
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


class Kept:
    """The imports of CACHE, found by content."""

    def __init__(self, program, cache, key):
        self.program, self.cache, self.key = program, cache, key

    def ask(self, *arguments):
        env = {**os.environ, "WORKBENCH_IMPORT_BY_CONTENT": "1"}
        return subprocess.run([self.program, *arguments], env=env, check=True, stdout=subprocess.PIPE, text=True).stdout.strip()

    def copy(self, before, folder):
        """A copy of BEFORE, and whether it has its import."""
        scratch = Path(tempfile.mkdtemp(dir=folder))
        return scratch, self.ask("copy", before, scratch, self.cache, self.key) == "ready"

    def imported(self, before, folder, godot):
        """A copy of BEFORE with its import, which this makes the first time."""
        scratch, ready = self.copy(before, folder)
        if ready:
            return scratch
        # Modes that start together share most projects: the others wait for the first.
        with locked(self.cache.parent / f"{self.cache.name}-locks" / (scratch / "entry").read_text()):
            scratch, ready = self.copy(before, folder)
            if not ready:
                log = scratch / "import-output.log"
                run(godot, scratch / "project", log)
                if said_error(log):
                    # Said again at each import: never kept.
                    return None
                self.ask("save", before, scratch, self.cache, self.key)
        return scratch


def main(before, project, cache, godot, log, program):
    before, project, cache, log = map(Path, (before, project, cache, log))
    log.write_bytes(b"")
    left = "from scratch"
    # Not from scratch: the mode, or its fixtures, imported this one already.
    if not (project / ".godot").exists():
        version = subprocess.check_output([godot, "--version"], text=True).strip()
        code = hashlib.sha1(b"".join(path.read_bytes() for path in (*CODE, Path(program)))).hexdigest()
        kept = Kept(program, cache, json.dumps(["checks", version, code]))
        with tempfile.TemporaryDirectory(prefix="swb-import.", dir=before.parent) as folder:
            scratch = kept.imported(before, folder, godot)
            if scratch:
                if kept.ask("carry", before, scratch, project) == "ready":
                    print("IMPORT kept", flush=True)
                    return
                left = "of what changed"
    print("IMPORT by Godot", left, flush=True)
    run(godot, project, log)


if __name__ == "__main__":
    main(*sys.argv[1:])
