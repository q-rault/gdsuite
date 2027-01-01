"""One whole story of a person and an agent, in the editor that everybody uses, with its real
window on the hidden desktop: docs/agent.md. The person is made of messages of Windows, which
reach this window only. The agent runs the client. Windows only, by hand, after `check.sh build`:

    python tests/agent_window.py

The pictures of the window go to .build/check/agent-window/."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

EDITOR = Path(__file__).resolve().parent.parent
CACHE = Path(os.environ.get("WORKBENCH_CACHE") or EDITOR / ".build").resolve()
PROGRAM = CACHE / "GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench.exe"
PICTURES = CACHE / "check/agent-window"
QUIET = {"creationflags": subprocess.CREATE_NO_WINDOW} if sys.platform == "win32" else {}
# In points, for the window of 1240×760 in which Workbench opens: the row of Jardin, and the
# buttons of the card, which is in the corner of the view.
JARDIN = (70, 251)
ALLOWED = (967, 20)
BEFORE, AFTER, REFUSE, ACCEPT = (653, 676), (712, 676), (815, 676), (890, 676)
F2, F3, ENTER, Z = 0x71, 0x72, 0x0D, 0x5A
PROPOSED = [{"action": "create", "class": "OmniLight3D", "parent": "Parc", "name": "Phare", "as": "phare"},
            {"action": "set_property", "node": "@phare", "property": "light_energy", "value": 4},
            {"action": "set_property", "node": "Maison/Mur", "property": "mesh›size", "value": [4, 4, 3]}]


class Story:
    def __init__(self, folder):
        self.home, self.project = folder / "home", folder / "projet"
        self.home.mkdir()
        shutil.copytree(EDITOR / "tests/features/projet", self.project, ignore=shutil.ignore_patterns(".godot"))
        self.scene = self.project / "monde.tscn"
        self.saved = self.scene.read_bytes()
        self.environment = {**os.environ, "HOME": self.home.as_posix(), "USERPROFILE": str(self.home), "APPDATA": str(self.home / "AppData/Roaming"), "LOCALAPPDATA": str(self.home / "AppData/Local"),
                            "WORKBENCH_STEP": "prebuilt", "WORKBENCH_INTERFACE": "godot"}
        self.log = open(PICTURES / "editor.log", "w", encoding="utf-8")
        self.editor = subprocess.Popen([sys.executable, EDITOR / "tools/hidden_desktop.py", "stop", "bash", (EDITOR / "open.sh").as_posix(), self.project.as_posix(), "monde.tscn"],
                                       env=self.environment, stdout=self.log, stderr=self.log, **QUIET)
        self.pid = self.scale = None

    def agent(self, expected, *words):
        done = subprocess.run([PROGRAM, "agent", *map(str, words)], capture_output=True, text=True, encoding="utf-8", env=self.environment, timeout=100, **QUIET)
        answer = json.loads(done.stdout)
        assert done.returncode == expected, (words[0], done.returncode, answer)
        return answer

    def window(self, *words):
        done = subprocess.run([sys.executable, EDITOR / "tools/hidden_input.py", str(self.pid), *map(str, words)], capture_output=True, text=True, **QUIET)
        assert done.returncode == 0, done.stderr
        time.sleep(0.2)
        return done.stdout

    def opened(self):
        """Once the window has its scene. The process is the one of this story: its project is in its words."""
        query = "Get-CimInstance Win32_Process -Filter \"name='gdsuite-workbench.exe'\" | % { \"$($_.ProcessId) $($_.CommandLine)\" }"
        for _ in range(90):
            assert self.editor.poll() is None, "the editor stopped: see editor.log"
            found = subprocess.run(["powershell.exe", "-NoProfile", "-Command", query], capture_output=True, text=True, **QUIET).stdout.splitlines()
            mine = [line.split()[0] for line in found if self.project.as_posix() in line.replace("\\", "/")]
            if mine and "WORKBENCH FIRST FRAME" in (PICTURES / "editor.log").read_text(encoding="utf-8", errors="replace"):
                self.pid = mine[0]
                time.sleep(1)
                width = json.loads(self.window("list").replace("(", "[").replace(")", "]").replace("'", '"'))[0][2]
                self.scale = width / 1240
                return
            time.sleep(0.5)
        raise AssertionError("the window did not open")

    def click(self, place):
        self.window("click", *(round(side * self.scale) for side in place))

    def type(self, text):
        for letter in text:
            self.window("key", ord(letter.upper()))

    def picture(self, name):
        from PIL import Image
        file = PICTURES / f"{name}.bmp"
        self.window("picture", file)
        Image.open(file).save(file.with_suffix(".png"))
        file.unlink()
        print(f"PICTURE {file.with_suffix('.png')}")

    def text(self):
        assert self.scene.read_bytes() == self.saved, "the file changed"
        return self.agent(0, "text")["text"]

    def becomes(self, text, what):
        """The window answers a message a little later."""
        for _ in range(60):
            now = self.text()
            if now == text:
                return print(f"PASS {what}")
            time.sleep(0.1)
        raise AssertionError(f"{what}: {now}")


def tell(story):
    story.opened()
    story.agent(3, "state")
    print("PASS the connection is off at first")
    story.window("key", F3)
    story.type("agent local")
    story.picture("0-recherche")
    story.window("key", ENTER)
    time.sleep(1.2)
    state = story.agent(0, "state")
    print("PASS the person lets the agent in")
    first = story.text()
    assert first.encode() == story.saved

    story.click(JARDIN)
    story.window("key", F2)
    story.type("PARC")
    story.picture("1-saisie")
    story.agent(4, "apply", '[{"action": "create", "class": "Node3D", "parent": "."}]')
    print("PASS the agent waits while the person writes")
    story.window("key", ENTER)
    renamed = first.replace('name="Jardin"', 'name="parc"').replace('parent="Jardin"', 'parent="parc"')
    story.becomes(renamed, "the person renames a node")
    selection = story.agent(0, "state")["selection"]
    proposed = json.dumps(PROPOSED).replace("Parc", "parc")

    story.agent(0, "apply", proposed)
    assert story.agent(0, "state")["selection"] == selection
    applied = story.text()
    assert applied != renamed
    print("PASS the agent applies")
    story.window("key", Z, "ctrl")
    story.becomes(renamed, "the person undoes it, to the byte")

    story.picture("2-avant")
    number = story.agent(0, "propose", proposed, "--why", "Éclairer le parc et épaissir le mur")["proposal"]
    time.sleep(1)
    story.picture("3-apercu")
    story.becomes(renamed, "the preview changes nothing")
    story.click(BEFORE)
    story.picture("4-bascule-avant")
    story.click(AFTER)
    story.click(REFUSE)
    assert story.agent(1, "decision", number, "--wait", 5)["state"] == "refused"
    story.becomes(renamed, "the person refuses, and nothing is left")

    number = story.agent(0, "propose", proposed, "--why", "Éclairer le parc et épaissir le mur")["proposal"]
    time.sleep(1)
    story.click(ACCEPT)
    assert story.agent(0, "decision", number, "--wait", 10)["state"] == "accepted"
    story.becomes(applied, "the person accepts what the agent would have applied")
    state = story.agent(0, "state")
    assert state["selection"] == selection and state["history"][-1].startswith("Agent · ") and len(state["history"]) == 2, state
    time.sleep(0.5)
    story.picture("5-accepte")
    story.window("key", Z, "ctrl")
    story.becomes(renamed, "one undo takes it back, to the byte")
    story.window("key", Z, "ctrl")
    story.becomes(first, "and the one of the person after it")
    story.picture("6-fin")
    story.click(ALLOWED)
    story.agent(3, "state")
    print("PASS the person closes the connection")


def main():
    PICTURES.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="swb-agent.")).resolve()
    story = Story(folder)
    try:
        tell(story)
    finally:
        # Its job ends the editor and Godot with it.
        story.editor.kill()
        story.editor.wait()
        story.log.close()
        time.sleep(1)
        shutil.rmtree(folder, ignore_errors=True)
    print("STORY PASSED")


if __name__ == "__main__":
    main()
