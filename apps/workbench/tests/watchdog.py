"""The time limit of the games that tests start, with the engine library of the
build under test in a real Godot. See engine/src/background_macos.rs.

Usage: watchdog.py GODOT LIBRARY"""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

godot, library = sys.argv[1:]
INSERTED = "DYLD_INSERT_LIBRARIES" if sys.platform == "darwin" else "LD_PRELOAD"


def start(folder, limit, leader):
    """A Godot that only waits. macOS keeps DYLD_* from its own programs, so it starts from here."""
    environment = {**os.environ, INSERTED: library, "WORKBENCH_GAME_LIMIT": str(limit)}
    command = [godot, "--headless", "--path", folder, "--script", "res://wait.gd"]
    return subprocess.Popen(command, env=environment, process_group=0 if leader else None,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


# Leads a group when the library arms the limit, then joins the group of this test.
MOVER = """
import ctypes, os, sys, time
library, group, inserted = sys.argv[1:]
os.environ.update({inserted: library, "WORKBENCH_GAME_LIMIT": "1"})
ctypes.CDLL(library)
os.setpgid(0, int(group))
time.sleep(20)
"""


def main():
    # This test leads a group of its own: a Godot that kills its group shows here, and nowhere else.
    if os.getpgrp() != os.getpid():
        os.setpgid(0, 0)
    with tempfile.TemporaryDirectory() as folder:
        Path(folder, "project.godot").write_text("config_version=5\n")
        Path(folder, "wait.gd").write_text("extends SceneTree\n")
        game = guest = mover = None
        try:
            began = time.monotonic()
            game, guest = start(folder, 2, True), start(folder, 1, False)
            assert game.wait(timeout=10) == -9, "the limit kills the game"
            lasted = time.monotonic() - began
            assert lasted >= 1.9, f"the game lasted {lasted:.1f}s"
            time.sleep(1.5)
            assert guest.poll() is None, "a Godot in the group of another process never arms the limit"
            command = [sys.executable, "-c", MOVER, library, str(os.getpgrp()), INSERTED]
            mover = subprocess.Popen(command, process_group=0)
            assert mover.wait(timeout=10) == -9, "the limit kills a process that changed group"
            assert guest.poll() is None, "but not the group that it joined"
        finally:
            for process in (game, guest, mover):
                if process and process.poll() is None:
                    process.kill()
                    process.wait()
    print(f"WATCHDOG PASS a game ended after {lasted:.1f}s, a Godot that leads no group went on")


main()
