"""Proves the actions that tests/features/*.md describe, on a real editor without a window.

check.sh e2e runs it as the `features` mode, after the test build. For each test:

- Workbench does the steps, and the scene that Godot reads then has the change of the test;
- one undo after the other gives back the first scene to the byte, and redo the last one;
- the steps give the same scene by the shortcuts of Godot, for the commands that have one;
- the real editor of Godot does the same steps, and saves the same scene.

`--write` fills the diff blocks that are still empty with the change obtained: read it.
"""
import difflib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

EDITOR = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(EDITOR / "tools"))
import features  # noqa: E402

WINDOWS = sys.platform == "win32"
SUFFIX = ".exe" if WINDOWS else ""
CACHE = Path(os.environ.get("WORKBENCH_CACHE") or EDITOR / ".build").resolve()
PROGRAM = CACHE / f"demo/GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench{SUFFIX}"
GODOT = CACHE / f"Godot.app/Contents/MacOS/Godot{SUFFIX}"
PATIENCE = int(os.environ.get("WORKBENCH_PATIENCE") or 1)
PROJECT, SCENE = features.FOLDER / "projet", "monde.tscn"
KEYS = {command: key for command, (_, key) in features.shortcuts(sys.platform == "darwin").items()}


def check(*words):
    shell = ["bash"] if WINDOWS else []
    environment = {**os.environ, "WORKBENCH_STEP": "prebuilt", "WORKBENCH_SESSION_IDLE": str(60 * PATIENCE)}
    done = subprocess.run([*shell, EDITOR / "check.sh", "session", *words], capture_output=True, text=True, encoding="utf-8", env=environment)
    assert done.returncode == 0, done.stdout + done.stderr
    return done.stdout


class Refused(Exception):
    pass


class Workbench:
    """A session of check.sh, and what a person does in it."""

    def __init__(self):
        self.name = check("open", str(PROJECT), SCENE).split()[1]
        self.folder = Path(os.environ["WORKBENCH_TEMPORARY"], f"swb-session.{self.name}")
        self.labels = dict(line.split(" — ", 1) for line in self.do("commands")["commands"])

    def do(self, *words):
        done = subprocess.run([PROGRAM, "--do", self.folder / "socket", *words], capture_output=True, text=True, encoding="utf-8")
        answer = json.loads(done.stdout)
        if "ended" in answer:
            raise AssertionError(f"l’éditeur s’est arrêté : {answer}")
        if done.returncode:
            raise Refused(answer.get("error") or answer["errors"])
        return answer

    def text(self):
        return self.do("text")["text"]

    def run(self, command, by_key=False):
        self.do("key", KEYS[command]) if by_key and command in KEYS else self.do("run", command)

    def step(self, step, by_key=False):
        verb, *words = step
        if verb in ("select", "save_branch"):
            self.do(verb, *words)
        elif verb == "run":
            self.run(words[0], by_key)
        elif verb == "menu":
            self.do("menu", f"row:{words[0]}")
            self.do("press", f"menu:{self.labels[words[1]]}")
        elif verb == "drag":
            source = f"file:{words[0]}" if words[0].endswith(".tscn") else f"row:{words[0]}"
            self.do("drag", source, f"row:{words[1]}")
        else:
            self.run(features.DIALOGS[verb], by_key)
            self.do("type", words[0])
            self.do("key", "enter")

    def undo_all(self):
        while self.do("state")["undo"]:
            self.do("run", "Undo")


def without_ids(text):
    """Each new node has a random number."""
    return re.sub(r" unique_id=\d+", "", re.sub(r'uid="uid://\w+"', "", text))


def prove(editor, feature, start):
    """Does the test in Workbench. Gives the scene it leaves, and what went wrong."""
    problems = []
    editor.do("select", ".")
    try:
        for step in feature.steps:
            editor.step(step)
    except Refused as refusal:
        if not feature.refused:
            problems.append(f"l’étape « {' '.join(step)} » est refusée : {refusal}")
    scene, undo = editor.text(), editor.do("state")["undo"]
    if feature.refused:
        if scene != start or undo:
            problems.append(f"l’action devait être refusée, mais elle a changé la scène ({', '.join(undo) or 'sans annulation'})")
    elif not problems:
        for _ in undo:
            editor.do("run", "Undo")
        if editor.text() != start:
            problems.append("annuler ne rend pas la scène de départ :\n" + difference(start.splitlines(), editor.text().splitlines()))
        for _ in undo:
            editor.do("run", "Redo")
        if editor.text() != scene:
            problems.append("rétablir ne rend pas le résultat :\n" + difference(scene.splitlines(), editor.text().splitlines()))
        editor.undo_all()
        if any(command in KEYS for command in feature.commands()):
            try:
                for step in feature.steps:
                    editor.step(step, by_key=True)
                if without_ids(editor.text()) != without_ids(scene):
                    keys = ", ".join(f"{KEYS[command]} ({command})" for command in feature.commands() if command in KEYS)
                    problems.append(f"les raccourcis {keys} ne donnent pas la même scène :\n" + difference(scene.splitlines(), editor.text().splitlines()))
            except Refused as refusal:
                problems.append(f"au clavier, l’étape « {' '.join(step)} » est refusée : {refusal}")
    if editor.do("state")["typing"]:
        editor.do("key", "escape")
    editor.undo_all()
    if editor.text() != start:
        problems = problems or ["annuler ne rend pas la scène de départ :\n" + difference(start.splitlines(), editor.text().splitlines())]
        raise AssertionError("\n".join([f"FAIL {feature.name}, et les tests suivants n’ont plus leur scène de départ", *problems]))
    return scene, problems


def difference(before, after):
    """With the lines around, when one only moved."""
    lines = list(difflib.unified_diff(before, after, lineterm="", n=0))[2:]
    if {line[1:] for line in lines if line[0] == "+"} & {line[1:] for line in lines if line[0] == "-"}:
        lines = list(difflib.unified_diff(before, after, lineterm="", n=1))[2:]
    return "\n".join(f"{line[0]} {line[1:]}" for line in lines if not line.startswith("@@"))


def godot(project, home, *words, **environment):
    """Starts Godot without a window, in a profile of its own and in English."""
    settings = [home / "AppData/Roaming/Godot", home / "Library/Application Support/Godot", home / ".config/godot"]
    for folder in settings:
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "editor_settings-4.8.tres").write_text(
            '[gd_resource type="EditorSettings" format=3]\n\n[resource]\ninterface/editor/localization/editor_language = "en"\n')
    env = {key: value for key, value in os.environ.items() if not key.startswith("XDG_")}
    env |= {"HOME": str(home), "APPDATA": str(home / "AppData/Roaming"), "LOCALAPPDATA": str(home / "AppData/Local"), **environment}
    log = open(home / "godot.log", "w", encoding="utf-8")
    return subprocess.Popen([GODOT, "--headless", "--path", project, *words], env=env, stdout=log, stderr=log)


def new_project(folder):
    shutil.copytree(PROJECT, folder)
    shutil.copytree(features.FOLDER / "godot", folder, dirs_exist_ok=True)
    return folder


def replay(work, tests):
    """The real editor of Godot does the same steps."""
    project = new_project(work / "godot")
    asked = [{"steps": test.steps, "out": f"res://essai{index}.tscn"} for index, test in enumerate(tests)]
    (work / "rejeu.json").write_text(json.dumps({"scene": f"res://{SCENE}", "tests": asked}), encoding="utf-8")
    with open(project / "project.godot", "a", encoding="utf-8") as settings:
        settings.write('\n[editor_plugins]\n\nenabled=PackedStringArray("res://addons/rejeu/plugin.cfg")\n')
    return project, godot(project, work / "profil-rejeu", "--editor", REJEU=str(work / "rejeu.json"))


def read(work, name, project, scenes):
    """What Godot reads in these scenes."""
    out = work / f"{name}.json"
    done = godot(project, work / f"profil-{name}", "--script", "res://releve.gd", "--", str(out), *(f"res://{scene}" for scene in scenes))
    return out, done


def finish(process, home, what):
    try:
        process.wait(60 * PATIENCE)
    except subprocess.TimeoutExpired:
        process.kill()
        raise AssertionError(f"{what} ne finit pas : {(home / 'godot.log').read_text(encoding='utf-8')[-2000:]}") from None
    broken = re.search(r"^SCRIPT ERROR.*(?:\n.*){3}", (home / "godot.log").read_text(encoding="utf-8", errors="replace"), re.M)
    assert not broken, f"{what} a une erreur : {broken[0]}"


def lines_of(read, index, extra):
    """The scene of a test, then the scenes that it wrote."""
    found = read[f"res://essai{index}.tscn"]
    if found is None:
        return ["Godot ne peut pas ouvrir cette scène"]
    return found + [f"[{file}] {line}" for file in extra for line in read[f"res://{file}"] or ["illisible"]]


def write(test, change):
    for path in features.FOLDER.glob("*.md"):
        text = path.read_text(encoding="utf-8")
        start = text.find(f"\n## {test.name}\n")
        if start >= 0:
            place = text.index("```diff\n", start) + len("```diff\n")
            path.write_text(text[:place] + change + "\n" + text[place:], encoding="utf-8", newline="\n")


def main():
    tests = features.all_features()
    began = time.time()
    with tempfile.TemporaryDirectory(prefix="features-", ignore_cleanup_errors=True) as folder:
        work = Path(folder).resolve()
        godot_project, replaying = replay(work, tests)
        ours = new_project(work / "workbench")
        editor = None
        try:
            editor = Workbench()
            start = editor.text()
            problems = []
            for index, test in enumerate(tests):
                scene, found = prove(editor, test, start)
                (ours / f"essai{index}.tscn").write_text(scene, encoding="utf-8", newline="\n")
                problems.append(found)
            written = [[step[1] for step in test.steps if step[0] == "save_branch"] for test in tests]
            files = sorted({file for one in written for file in one})
            for file in files:
                shutil.copy(editor.folder / "project" / file, ours / file)
            finish(replaying, work / "profil-rejeu", "le rejeu dans Godot")
        finally:
            if replaying.poll() is None:
                replaying.kill()
            if editor:
                check("close", editor.name)
        answers = json.loads((work / "rejeu.json.done").read_text(encoding="utf-8"))
        scenes = [SCENE, *(f"essai{index}.tscn" for index in range(len(tests))), *files]
        reading = [(name, *read(work, name, project, scenes)) for name, project in (("workbench", ours), ("godot", godot_project))]
        reads = []
        for name, out, process in reading:
            finish(process, work / f"profil-{name}", "la lecture des scènes")
            reads.append(json.loads(out.read_text(encoding="utf-8")))
    failed = 0
    before = reads[0][f"res://{SCENE}"]
    for index, (test, found) in enumerate(zip(tests, problems)):
        mine, theirs = (lines_of(one, index, written[index]) for one in reads)
        change = difference(before, mine)
        if "--write" in sys.argv and not test.refused and not test.change:
            write(test, change)
        elif not test.refused and change != "\n".join(test.change):
            found.append(f"la scène n’a pas le changement attendu. Changement obtenu :\n{change or '(aucun)'}")
        answer = answers.get(f"res://essai{index}.tscn", "")
        if answer and not test.refused:
            found.append(f"Godot n’a pas pu faire la même chose : {answer}")
        elif not test.differs and mine != theirs:
            found.append(f"Godot ne donne pas la même scène (- Godot, + Workbench) :\n{difference(theirs, mine)}")
        elif test.differs and mine == theirs:
            found.append("l’écart avec Godot a disparu : retirez sa ligne")
        failed += bool(found)
        print(f"{'FAIL' if found else 'PASS'} {test.name}")
        for problem in found:
            print("    " + problem.replace("\n", "\n      "))
    print(f"FEATURES {len(tests) - failed}/{len(tests)} in {time.time() - began:.1f}s")
    if failed:
        sys.exit(1)
    # As platformer.sh does, for check.sh.
    print("MODE PASSED")


main()
