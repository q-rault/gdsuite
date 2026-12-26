"""Gives each end-to-end mode the shaders that Godot compiled for the others.

    kept_shaders.py give KEPT HOME     before the mode
    kept_shaders.py take KEPT HOME     after a mode that passed

Each mode has a HOME of its own, where Godot would compile its shaders again: half
of the start of a preview. Someone who uses Workbench only waits for that once.
Godot names each file after the shader and its own version, so a file never gets old.
The modes work on copies: one cannot change what another one reads.
"""
import os
from pathlib import Path
import shutil
import sys

# Where Godot keeps the data of each project, in a home folder.
DATA = {
    "darwin": "Library/Application Support/Godot/app_userdata",
    "win32": "AppData/Roaming/Godot/app_userdata",
}.get(sys.platform, ".local/share/godot/app_userdata")
FOLDER = "shader_cache"


def files(root):
    """The compiled shaders of every project under ROOT, by their paths."""
    return {path.relative_to(root) for path in root.glob(f"*/{FOLDER}/**/*.cache") if path.is_file()}


def copy(source, target, atomic=False):
    for name in files(source) - files(target):
        to = target / name
        to.parent.mkdir(parents=True, exist_ok=True)
        # Several modes may keep the same file: none may read half of it.
        draft = to.with_name(f"{to.name}.{os.getpid()}") if atomic else to
        shutil.copyfile(source / name, draft)
        if atomic:
            os.replace(draft, to)


def main(action, kept, home):
    kept, data = Path(kept), Path(home) / DATA
    if action == "give":
        copy(kept, data)
    elif action == "take":
        copy(data, kept, atomic=True)
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(*sys.argv[1:])
