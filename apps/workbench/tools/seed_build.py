"""Start a new worktree from the build of another one.

Usage: seed_build.py <editor directory> <target directory>

Compiling the editor's dependencies from nothing takes several minutes, and
every worktree has its own target directory. When this one does not exist yet,
clone the most recent one of the repository's other worktrees. On APFS a clone
is quick and takes no space until a file changes. Cargo then compiles again
only what differs.

Never fails the build: without a usable source, Cargo compiles everything.
"""

try:
    import fcntl
except ImportError:
    fcntl = None
import os
from pathlib import Path
import shutil
import subprocess
import sys

LOCK = Path("release/.cargo-lock")


def worktrees(editor):
    """The other worktrees of the repository that contains `editor`."""
    git = ["git", "-C", str(editor)]
    root = subprocess.run(
        [*git, "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True
    ).stdout.strip()
    listed = subprocess.run(
        [*git, "worktree", "list", "--porcelain"], capture_output=True, text=True, check=True
    ).stdout
    paths = [Path(line[len("worktree "):]) for line in listed.splitlines() if line.startswith("worktree ")]
    inside = editor.resolve().relative_to(Path(root).resolve())
    return [path / inside for path in paths if path.resolve() != Path(root).resolve()]


def sources(editors, name="target"):
    """The target directories that finished a build, the most recent first."""
    found = []
    for editor in editors:
        target = editor / ".build" / name
        host = target / "release/gdsuite-workbench"
        if host.is_file() and (target / LOCK).is_file():
            found.append((host.stat().st_mtime, target))
    return [target for _, target in sorted(found, reverse=True)]


def clone(source, target):
    """Clone `source`, unless Cargo is writing to it."""
    partial = target.with_name(f"{target.name}.partial-{os.getpid()}")
    with open(source / LOCK) as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_SH | fcntl.LOCK_NB)
        except OSError:
            return False
        try:
            # -c clones, and -p keeps the dates Cargo compares.
            subprocess.run(["cp", *(["-Rcp"] if sys.platform == "darwin" else ["--reflink=auto", "-Rp"]), str(source), str(partial)], check=True, capture_output=True)
            partial.rename(target)
        except (OSError, subprocess.CalledProcessError):
            shutil.rmtree(partial, ignore_errors=True)
            return False
    return True


def seed(target, candidates):
    """Clone the first usable candidate, and return it."""
    if target.exists():
        return None
    target.parent.mkdir(parents=True, exist_ok=True)
    return next((source for source in candidates if clone(source, target)), None)


def main():
    editor, target = map(Path, sys.argv[1:])
    if target.exists() or fcntl is None:
        return
    try:
        others = sources(worktrees(editor), target.name)
        # The test build shares most of its dependencies with the normal one.
        source = seed(target, others or sources([editor]))
    except (OSError, ValueError, subprocess.CalledProcessError):
        return
    if source:
        print(f"Build started from {source}")


if __name__ == "__main__":
    main()
