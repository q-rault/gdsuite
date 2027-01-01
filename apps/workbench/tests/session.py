"""The commands of `check.sh session`, on a real editor without a window.

check.sh e2e runs it as the `session` mode, after the test build."""
import json
import os
import signal
from pathlib import Path
import subprocess
import sys
import time

EDITOR = Path(__file__).resolve().parent.parent
CHECK = EDITOR / "check.sh"
LIBRARY = "libengine.dylib" if sys.platform == "darwin" else "libengine.so"
WINDOWS = sys.platform == "win32"
# Windows does not run a script by its first line.
SHELL = ["bash"] if WINDOWS else []
CACHE = Path(os.environ.get("WORKBENCH_CACHE") or EDITOR / ".build").resolve()
os.environ["WORKBENCH_STEP"] = "prebuilt"
# Where no graphics card draws, all takes longer: see check.sh.
PATIENCE = int(os.environ.get("WORKBENCH_PATIENCE") or 1)
# If this test is killed, its sessions end soon after.
os.environ["WORKBENCH_SESSION_IDLE"] = str(60 * PATIENCE)


def check(*words, **environment):
    return subprocess.run([*SHELL, CHECK, "session", *words], capture_output=True, text=True, env={**os.environ, **environment})


def start(**environment):
    opened = check("open", **environment)
    assert opened.returncode == 0, opened.stdout + opened.stderr
    return Session(opened.stdout.split()[1])


class Session:
    def __init__(self, name):
        self.name = name
        self.folder = Path(os.environ["WORKBENCH_TEMPORARY"], f"swb-session.{name}")

    def answer(self, *words):
        done = check("do", self.name, *words)
        return done.returncode, json.loads(done.stdout)

    def do(self, *words):
        status, answer = self.answer(*words)
        assert status == 0, (words, answer)
        return answer

    def refused(self, *words):
        status, answer = self.answer(*words)
        assert status == 1 and "error" in answer, (words, answer)
        return answer["error"]


def edit(session):
    before = session.do("text")["text"]
    state = session.do("select", "ExtraFloor1")
    assert state["selection"] == ["ExtraFloor1"] and not state["dirty"], state
    nodes = state["nodes"]
    state = session.do("run", "Duplicate")
    assert state["nodes"] == nodes + 1 and state["dirty"] and len(state["undo"]) == 1, state
    assert state["selection"] != ["ExtraFloor1"], "the copy is selected"
    state = session.do("run", "Undo")
    assert state["nodes"] == nodes and not state["dirty"] and state["undo"] == [], state
    assert session.do("text")["text"] == before
    print("SESSION EDIT PASS selected, duplicated and undone")


def reach(session):
    state = session.do("press", "row:ExtraFloor2")
    assert state["selection"] == ["ExtraFloor2"], state
    session.do("run", "CreateNode")
    error = session.refused("press", "row:ExtraFloor1")
    assert "covered" in error, error
    session.do("key", "escape")
    assert session.do("press", "row:ExtraFloor1")["selection"] == ["ExtraFloor1"]
    assert "not drawn" in session.refused("press", "row:Nowhere")
    print("SESSION PRESS PASS reached a row, and refused it under a dialog")


def dialogs(session):
    """`state` names the dialog that waits for an answer, and `run` fails when it takes the command."""
    assert session.do("select", "ExtraFloor1")["dialog"] is None
    session.do("run", "Duplicate")
    assert session.do("run", "CreateNode")["dialog"] == "create"
    assert session.do("state")["dialog"] == "create"
    error = session.refused("run", "Undo")
    assert "dialog create" in error, error
    state = session.do("key", "escape")
    assert state["dialog"] is None and len(state["undo"]) == 1, state
    assert session.do("run", "Undo")["undo"] == []

    session.do("run", "Rename")
    error = session.refused("run", "Duplicate")
    assert "field" in error, error
    session.do("key", "escape")

    scene = session.folder / "project/stage/stage.tscn"
    text = scene.read_bytes()
    scene.write_bytes(text + b"\n")
    assert session.do("return")["dialog"] == "newer-files"
    error = session.refused("run", "Duplicate")
    assert "dialog newer-files" in error, error
    scene.write_bytes(text)
    assert session.do("key", "enter")["dialog"] is None
    print("SESSION DIALOG PASS named, and the commands that it takes fail")


def refusals(session):
    """What is refused is an error, not only a status. What is done without a change of the scene is not."""
    before = session.do("text")["text"]
    session.do("select", ".")
    assert "racine" in session.refused("run", "Duplicate")
    assert "Undo changed nothing" in session.refused("run", "Undo")
    session.do("select", "ExtraFloor1")
    for quiet in ("CopyNodes", "CopyNodePath", "ShowGrid", "ShowGrid", "BottomPanel", "BottomPanel"):
        session.do("run", quiet)
    # Godot refuses this scene, which has the open one.
    assert "boucle" in session.refused("drag", "file:game.tscn", "row:GridMap")
    # Then a file of the wrong kind: the editor stopped there.
    status, answer = session.answer("drag", "file:icon.webp", "prop:mesh")
    assert status == 1 and "ne va pas dans mesh" in answer["error"] and "ended" not in answer, answer
    state = session.do("state")
    assert state["undo"] == [] and session.do("text")["text"] == before, state
    print("SESSION REFUSED PASS reported, and the session goes on")


def godot_error(session):
    """A scene that Godot refuses: the answer says so, and the session goes on."""
    scene = session.folder / "project/stage/stage.tscn"
    text = scene.read_text()
    broken = text.replace('name="Stage" type="Node3D"', 'name="Stage" type="Node"', 1)
    assert broken != text
    scene.write_text(broken)
    session.do("return")
    # The editor asks whether to read the open scene again.
    status, answer = session.answer("key", "enter")
    assert status == 1 and any("Godot ne peut pas ouvrir" in error for error in answer["errors"]), answer
    scene.write_text(text)
    session.do("return")
    state = session.do("key", "enter")
    assert "errors" not in state, state
    assert session.do("select", "ExtraFloor2")["selection"] == ["ExtraFloor2"]
    print("SESSION ERROR PASS reported, and the session goes on")


def listed():
    """What Windows has in place of `ps`: the id, the parent and the command of each process,
    on one line, with `/` in the paths."""
    script = r"""[Console]::OutputEncoding = [Text.Encoding]::UTF8
        Get-CimInstance Win32_Process | ForEach-Object { "$($_.ProcessId) $($_.ParentProcessId) $($_.CommandLine)".Replace("\", "/") -replace "\s+", " " }"""
    lines = subprocess.run(["powershell.exe", "-NoProfile", "-Command", script], capture_output=True, text=True, check=True).stdout.splitlines()
    return [(int(pid), int(parent), command) for pid, parent, command in (line.split(" ", 2) for line in lines if line.count(" ") > 1)]


def processes(text):
    """The processes that name this text in their command, by id."""
    if WINDOWS:
        return {pid: command for pid, _, command in listed() if text in command}
    listing = subprocess.run(["ps", "-axo", "pid=,command="], capture_output=True, text=True, check=True).stdout
    lines = [line.strip().split(" ", 1) for line in listing.splitlines()]
    return {int(pid): command for pid, command in lines if text in command}


def parent(pid):
    if WINDOWS:
        return next((parent for other, parent, _ in listed() if other == pid), 0)
    return int(subprocess.run(["ps", "-o", "ppid=", "-p", str(pid)], capture_output=True, text=True).stdout or 0)


def left_by(*sessions):
    """What still runs for these sessions, and what stays of their folders."""
    names = [session.folder.name for session in sessions]
    return [command for name in names for command in processes(name).values()] + [name for session, name in zip(sessions, names) if session.folder.exists()]


def wait(done, seconds, what):
    deadline = time.time() + seconds * PATIENCE
    while not done():
        assert time.time() < deadline, what
        time.sleep(0.1)


def game(session):
    """The game that `run RunProject` starts, once its import is over."""
    def running():
        found = processes(f"--path {session.folder.as_posix()}/project")
        return {pid: command for pid, command in found.items() if "--import" not in command}

    session.answer("run", "RunProject")
    try:
        wait(running, 30, "the game did not start")
    except AssertionError as error:
        raise AssertionError(f"{error}: {session.answer('state')[1].get('status')}") from None
    [(pid, command)] = running().items()
    assert "--audio-driver Dummy" in command, command
    # Windows has no groups: the test of a killed session shows that its games end too.
    if not WINDOWS:
        assert os.getpgid(pid) == pid, "the game leads its own group"
    return running


def main():
    library = CACHE / "target-demo/release" / LIBRARY
    godot = CACHE / "Godot.app/Contents/MacOS/Godot"
    executable = CACHE / "demo/GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench"
    if WINDOWS:
        executable = executable.with_suffix(".exe")
    # On Windows, a job of the editor ends the games, not the engine library.
    if not WINDOWS:
        subprocess.run([sys.executable, "-B", EDITOR / "tests/watchdog.py", godot, library], check=True, timeout=40 * PATIENCE)
    if sys.platform == "darwin":
        subprocess.run([sys.executable, "-B", EDITOR / "tests/dock.py", godot, library], check=True, timeout=40 * PATIENCE)
    began = time.time()
    # Only a game has a time limit: this one must not reach the preview, nor the editor.
    session = start(WORKBENCH_GAME_LIMIT="2")
    other = None
    try:
        print(f"SESSION OPEN in {time.time() - began:.1f}s")
        edit(session)
        reach(session)
        dialogs(session)
        refusals(session)
        godot_error(session)
        shot = session.folder / "shot.png"
        session.do("shot", str(shot))
        assert shot.stat().st_size > 10_000
        other = start(WORKBENCH_SESSION_IDLE="3")
        assert {session.name, other.name} <= set(check("list").stdout.split())
        assert session.do("state")["selection"] == ["ExtraFloor2"]
        wait(lambda: not other.folder.exists(), 15, "an unused session ends by itself")
        print("SESSION IDLE PASS two at once, and the unused one ended")

        # A game never outlives its session, even when that one is killed.
        idle, killed = other, start()
        other = killed
        left = game(killed)
        preview = processes("res://__workbench/engine.tscn")
        # The checkout path can contain the repository name, including in the
        # commands of the shell processes that launched the editor.
        commands = processes(f"session:{killed.folder.as_posix()}/socket")
        binary = executable.as_posix()
        editors = [pid for pid, command in commands.items() if command.startswith((f"{binary} ", f'"{binary}" '))]
        assert len(editors) == 1, commands
        [editor] = editors
        preview = {pid for pid in preview if parent(pid) == editor}
        assert len(preview) == 1
        # Python ends a process of Windows at once with any of these.
        os.kill(editor, signal.SIGTERM if WINDOWS else signal.SIGKILL)
        wait(lambda: not left() and not preview & processes("engine.tscn").keys(), 5, "Godot outlived the killed session")
        wait(lambda: not killed.folder.exists(), 5, "the killed session left its folder")
        left = game(session)
    finally:
        closed = check("close", session.name)
        if other and other.folder.exists():
            check("close", other.name)
    assert closed.stdout.strip() == f"session {session.name} closed", closed.stdout + closed.stderr
    assert not session.folder.exists() and not left(), "the game outlived its session"
    if WINDOWS:
        wait(lambda: not left_by(session, idle, killed), 5, "a session left something behind")
    print("SESSION GAME PASS silent, and stopped with its session")
    print("SESSION PASS")
    # As platformer.sh does, for check.sh.
    print("MODE PASSED")


main()
