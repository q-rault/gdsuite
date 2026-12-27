"""The part of rsync that the scripts use: -a, --delete and --exclude=NAME."""
import os
from pathlib import Path
import shutil
import sys

options = [word for word in sys.argv[1:] if word.startswith("-")]
*sources, target = [word for word in sys.argv[1:] if not word.startswith("-")]
excluded = {word.partition("=")[2] for word in options if word.startswith("--exclude=")}


def copy(source, target):
    if source.name in excluded:
        return
    if not source.is_dir():
        target.parent.mkdir(parents=True, exist_ok=True)
        old, new = target.stat() if target.exists() else None, source.stat()
        if old is None or (old.st_size, int(old.st_mtime)) != (new.st_size, int(new.st_mtime)):
            shutil.copy2(source, target)
        return
    target.mkdir(parents=True, exist_ok=True)
    names = set(os.listdir(source)) - excluded
    if "--delete" in options:
        for name in set(os.listdir(target)) - names - excluded:
            old = target / name
            shutil.rmtree(old) if old.is_dir() else old.unlink()
    for name in names:
        copy(source / name, target / name)


for source in sources:
    whole = source.endswith("/")
    copy(Path(source), Path(target) if whole else Path(target) / Path(source).name)
