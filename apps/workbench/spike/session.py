"""A session for the measures of the spike: opens, asks, counts and closes.

GODOT_APP and WORKBENCH_PLATFORMER are those of check.sh. SPIKE_CACHE names the build to
drive: `.build` for the prototype, `.build/base` for the editor as it was."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

EDITOR = Path(__file__).resolve().parent.parent
CACHE = EDITOR / os.environ.get("SPIKE_CACHE", ".build")
EXE = CACHE / "demo/GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench.exe"
GODOT = CACHE / "Godot.app/Contents/MacOS/Godot.exe"
ENV = {**os.environ, "WORKBENCH_CACHE": str(CACHE).replace("\\", "/"), "WORKBENCH_STEP": "prebuilt"}
QUIET = {"creationflags": getattr(subprocess, "CREATE_NO_WINDOW", 0)}


class Refused(Exception):
    pass


class Session:
    def __init__(self, project, scene="stage/stage.tscn", **environment):
        self.asked = self.read = self.spent = 0
        began = time.time()
        opened = subprocess.run(["bash", "check.sh", "session", "open", str(project).replace("\\", "/"), scene], cwd=EDITOR,
                                capture_output=True, text=True, encoding="utf8", env={**ENV, **environment}, timeout=200)
        assert opened.returncode == 0, opened.stdout + opened.stderr
        self.opening = time.time() - began
        self.name = opened.stdout.split()[1]
        self.folder = Path(tempfile.gettempdir()).resolve() / f"swb-session.{self.name}"

    def do(self, *words):
        began = time.time()
        done = subprocess.run([EXE, "--do", str(self.folder / "socket").replace("\\", "/"), *words], capture_output=True, text=True,
                              encoding="utf8", timeout=90, **QUIET)
        self.asked += 1
        self.read += len(done.stdout)
        self.spent += time.time() - began
        answer = json.loads(done.stdout)
        if done.returncode:
            raise Refused(answer)
        return answer

    def close(self):
        subprocess.run(["bash", "check.sh", "session", "close", self.name], cwd=EDITOR, capture_output=True, env=ENV, timeout=60)


def imported(source, to):
    """A copy that Godot has imported, for the checks that open scenes again."""
    if not (to / ".godot").exists():
        shutil.copytree(source, to, dirs_exist_ok=True)
        subprocess.run([GODOT, "--headless", "--path", to, "--import"], capture_output=True, timeout=180, **QUIET)
    return to


def reopen(project, script, *arguments):
    done = subprocess.run([GODOT, "--headless", "--path", project, "--script", script, *arguments], capture_output=True, text=True,
                          encoding="utf8", timeout=60, **QUIET)
    return done.returncode == 0, done.stdout + done.stderr
