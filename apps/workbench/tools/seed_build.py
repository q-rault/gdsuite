"""Start a new worktree from the build of another one.

Usage: seed_build.py <editor directory> <target directory> <Cargo.toml…>

Compiling the editor's dependencies from nothing takes several minutes, and
every worktree has its own target directory. When this one does not exist yet,
clone the most recent one of the repository's other worktrees. On APFS a clone
is quick and takes no space until a file changes.

Cargo tells what changed by the dates of the files. A build finished after this
worktree was created would look up to date, with the code of another branch. So
the clone loses what was compiled from this repository, the packages without a
source in the Cargo.lock of each Cargo.toml: Cargo compiles these again.

A target directory from before this rule loses them too, once.

Without a usable source, Cargo compiles everything.
"""

try:
    import fcntl
except ImportError:
    fcntl = None  # Windows
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

LOCK = Path("release/.cargo-lock")
# In a target directory that holds nothing compiled from another worktree. open.sh reads it too.
OURS = "own-code"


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
    if fcntl is None:
        # Windows cannot clone files, and copying a build is slow: Cargo compiles everything.
        return []
    found = []
    for editor in editors:
        target = editor / ".build" / name
        host = target / "release/gdsuite-workbench"
        if host.is_file() and (target / LOCK).is_file():
            found.append((host.stat().st_mtime, target))
    return [target for _, target in sorted(found, reverse=True)]


def forget_ours(target, manifests):
    """Removes what was compiled from this repository."""
    # Without it, as in a folder that Cargo did not create, `cargo clean` refuses to work.
    (target / "CACHEDIR.TAG").write_text("Signature: 8a477f597d28d172789f06886806bc55\n")
    for manifest in manifests:
        packages = manifest.with_name("Cargo.lock").read_text().split("[[package]]")[1:]
        ours = [re.search(r'^name = "(.+)"$', package, re.M)[1] for package in packages if "\nsource = " not in package]
        named = [word for name in ours for word in ("-p", name)]
        subprocess.run(
            ["cargo", "clean", "--quiet", "--release", "--locked", "--target-dir", str(target), "--manifest-path", str(manifest), *named],
            check=True,
        )


def clone(source, target, manifests=()):
    """Clone `source`, unless Cargo is writing to it."""
    partial = target.with_name(f"{target.name}.partial-{os.getpid()}")
    with open(source / LOCK) as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_SH | fcntl.LOCK_NB)
        except OSError:
            return False
        try:
            # -c clones, and -p keeps the dates Cargo compares. GNU's own word for a clone falls
            # back to a copy.
            how = ["-Rcp"] if sys.platform == "darwin" else ["--reflink=auto", "-Rp"]
            subprocess.run(["cp", *how, str(source), str(partial)], check=True, capture_output=True)
            forget_ours(partial, manifests)
            partial.rename(target)
        except (OSError, subprocess.CalledProcessError):
            shutil.rmtree(partial, ignore_errors=True)
            return False
    return True


def seed(target, candidates, manifests=()):
    """Clone the first usable candidate, and return it."""
    if target.exists():
        return None
    target.parent.mkdir(parents=True, exist_ok=True)
    return next((source for source in candidates if clone(source, target, manifests)), None)


def main():
    editor, target, *manifests = map(Path, sys.argv[1:])
    if (target / OURS).exists():
        return
    if target.exists():
        # Cloned before clones lost our code: it may still hold another branch's. An error
        # stops the build: compiling on would run that code.
        forget_ours(target, manifests)
        (target / OURS).touch()
        return
    try:
        others = sources(worktrees(editor), target.name)
        # The test build shares most of its dependencies with the normal one.
        source = seed(target, others or sources([editor]), manifests)
    except (OSError, ValueError, subprocess.CalledProcessError):
        # As without Git: a downloaded copy has no other worktree.
        source = None
    target.mkdir(parents=True, exist_ok=True)
    (target / OURS).touch()
    if source:
        print(f"Build started from {source}")


if __name__ == "__main__":
    main()
