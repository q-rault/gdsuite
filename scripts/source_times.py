"""Lets Cargo reuse a target folder that another checkout built.

    source_times.py save FILE     writes which files the folder was built from
    source_times.py restore FILE  dates in the past each file that is still the same

Cargo builds again what is older than its sources, and a checkout dates every file now.
Files are compared through Git's hashes: one that differs in any way from what the folder
was built from keeps its new date, and is built again.
"""
import os
from pathlib import Path
import re
import subprocess
import sys

PAST = 946684800  # 2000-01-01
# What Cargo reads, from the workspace's crates: not worth a new cache otherwise.
BUILT = re.compile(r"(src|tests|crates|editor)/|Cargo\.(toml|lock)$|\.gdsuite-release\.toml$|docs/content/")


def tracked():
    """Each tracked file, with its mode and the hash of its contents."""
    lines = subprocess.check_output(["git", "ls-tree", "-r", "-z", "HEAD"]).decode().split("\0")
    return {path: entry for entry, path in (line.split("\t", 1) for line in lines if line)}


def save(file):
    text = "\0".join(f"{entry}\t{path}" for path, entry in tracked().items())
    Path(file).write_text(text, "utf-8", newline="")


def restore(file):
    """The files that differ, or None without a folder to reuse."""
    if not Path(file).exists():
        return None
    lines = Path(file).read_text("utf-8").split("\0")
    before = {path: entry for entry, path in (line.split("\t", 1) for line in lines)}
    now = tracked()
    changed = {path for path in now.keys() | before.keys() if now.get(path) != before.get(path)}
    # A build script can watch a folder: one where something changed stays new too.
    new = {Path(path) for path in changed}
    new |= {parent for path in new for parent in path.parents}
    paths = {Path(path) for path in now}
    for path in paths | {parent for path in paths for parent in path.parents}:
        if path not in new and not path.is_symlink():
            os.utime(path, (PAST, PAST))
    return changed


def main(command, file):
    if command == "save":
        return save(file)
    changed = restore(file)
    if changed is None:
        print("No folder to reuse: Cargo builds everything")
    else:
        print(f"{len(changed)} files differ from what the folder was built from")
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        print(f"changed={'true' if changed is None or any(map(BUILT.match, changed)) else 'false'}", file=out)


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] not in ("save", "restore"):
        raise SystemExit("usage: source_times.py save|restore FILE")
    main(*sys.argv[1:])
