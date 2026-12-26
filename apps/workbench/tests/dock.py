"""A Godot that the library of the build under test keeps out of the Dock is never,
even while it starts, an application with an icon. See shared::without_dock_icon.

Usage: dock.py GODOT LIBRARY"""
import os
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile
import time

godot, library = sys.argv[1:]


def kind(pid):
    """What macOS says of this process: Foreground has a Dock icon, UIElement has none."""
    said = subprocess.run(["lsappinfo", "info", "-only", "ApplicationType", str(pid)], capture_output=True, text=True).stdout
    return said.partition("=")[2].strip().strip('"')


def main():
    information = plistlib.loads((Path(godot).parent.parent / "Info.plist").read_bytes())
    # Both as in shared::in_background.
    environment = {**os.environ, "DYLD_INSERT_LIBRARIES": library, "__CFBundleIdentifier": information["CFBundleIdentifier"]}
    with tempfile.TemporaryDirectory() as folder:
        Path(folder, "project.godot").write_text("config_version=5\n")
        Path(folder, "wait.gd").write_text(
            "extends SceneTree\nfunc _initialize():\n\tcreate_timer(1.0).timeout.connect(quit)\n")
        command = [godot, "--audio-driver", "Dummy", "--path", folder, "--resolution", "64x64",
                   "--position", "-1000,-1000", "--script", "res://wait.gd"]
        with open(Path(folder, "output.log"), "w+") as output:
            process = subprocess.Popen(command, env=environment, stdin=subprocess.DEVNULL, stdout=output, stderr=output)
            kinds, deadline = set(), time.monotonic() + 30
            try:
                while process.poll() is None:
                    assert time.monotonic() < deadline, "Godot did not stop"
                    kinds.add(kind(process.pid))
                    time.sleep(0.005)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait()
            output.seek(0)
            said = output.read()
    assert process.returncode == 0, said
    assert "took a Dock icon" not in said, said
    # Before it registers, and once it ended.
    kinds -= {"", "[ NULL ]"}
    assert kinds == {"UIElement"}, f"macOS saw {sorted(kinds)}\n{said}"
    print("DOCK PASS macOS never saw Godot as an application with an icon")


main()
