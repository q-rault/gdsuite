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
import sys
import zlib

# Where Godot keeps the data of each project, in a home folder.
DATA = {
    "darwin": "Library/Application Support/Godot/app_userdata",
    "win32": "AppData/Roaming/Godot/app_userdata",
}.get(sys.platform, ".local/share/godot/app_userdata")
FOLDER = "shader_cache"


def files(root):
    """The compiled shaders of every project under ROOT, by their paths."""
    return {path.relative_to(root) for path in root.glob(f"*/{FOLDER}/**/*.cache") if path.is_file()}


def read(path):
    """A kept shader, or None when its last four bytes, its sum, say that it is damaged."""
    data = path.read_bytes()
    return data[:-4] if zlib.crc32(data[:-4]).to_bytes(4, "big") == data[-4:] else None


def give(kept, data):
    for name in files(kept) - files(data):
        shader = read(kept / name)
        if shader is not None:
            (data / name).parent.mkdir(parents=True, exist_ok=True)
            (data / name).write_bytes(shader)


def take(data, kept):
    for name in files(data):
        to, shader = kept / name, (data / name).read_bytes()
        # Not the same: damaged, or Godot refused the one it was given and compiled it again.
        if to.exists() and read(to) == shader:
            continue
        to.parent.mkdir(parents=True, exist_ok=True)
        # Several modes may keep the same file: none may read half of it.
        draft = to.with_name(f"{to.name}.{os.getpid()}")
        draft.write_bytes(shader + zlib.crc32(shader).to_bytes(4, "big"))
        os.replace(draft, to)


def main(action, kept, home):
    kept, data = Path(kept), Path(home) / DATA
    if action == "give":
        give(kept, data)
    elif action == "take":
        take(data, kept)
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(*sys.argv[1:])
