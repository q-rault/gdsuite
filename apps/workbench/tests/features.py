"""Proves the actions that the tables of tests/features/*.md describe, on a real editor without a window.

check.sh e2e runs it after the test build, as several modes that share the tests: `parts` in
tools/features.py. `check.sh e2e features` runs them all. For each test:

- Workbench does the steps, and each action changes the scene;
- one undo after the other gives back the first scene to the byte, and redo the last one;
- the steps give the same scene by the other ways that actions.toml has for them: the
  shortcuts of Godot, the menu of a node, the button of a panel;
- the actions with arguments, which a script or an agent sends, give the same scene to the byte;
- the real editor of Godot does the same steps, and saves the same scene, or the gap of the test;
- Godot saves our scene line for line when the test makes or chooses a resource.

One of the modes, features-chains, proves with tests/chains.py that several actions are done together, or not at all.

What each action changed is in <mode>-report.md, next to the log: read it for a new test.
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
import chains  # noqa: E402

WINDOWS = sys.platform == "win32"
SUFFIX = ".exe" if WINDOWS else ""
CACHE = Path(os.environ.get("WORKBENCH_CACHE") or EDITOR / ".build").resolve()
PROGRAM = CACHE / f"demo/GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench{SUFFIX}"
GODOT = CACHE / f"Godot.app/Contents/MacOS/Godot{SUFFIX}"
PATIENCE = int(os.environ.get("WORKBENCH_PATIENCE") or 1)
PROJECT, SCENE = features.FOLDER / "projet", "monde.tscn"
SYSTEM = "mac" if sys.platform == "darwin" else "keys"
# The ways to an action, beside its command.
WAYS = {"key": "au clavier", "menu": "par le clic droit", "button": "par son bouton", "action": "par l’action avec ses arguments"}
# Workbench and Godot both accept to give a node the name that it has: a test that only does
# this must fail, or a broken action would pass for the same as Godot.
WITNESS = features.Feature("Témoin : une action sans effet", "", [
    features.read_step(step, features.actions()) for step in ("select Jardin", "rename Jardin")])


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

    program = PROGRAM
    # What the last action created, for the next one.
    made = ()

    def __init__(self):
        self.name = check("open", str(PROJECT), SCENE).split()[1]
        self.folder = Path(os.environ["WORKBENCH_TEMPORARY"], f"swb-session.{self.name}")
        # High enough for the pose of a node: a click on what is out of the window is refused. Less wide,
        # since Linux draws each pixel with the processor.
        self.do("resize", "1000", "900")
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

    def close(self):
        """Ends the session. What Godot printed as an error fails the tests, even if the scene is right."""
        check("close", self.name)
        lines = (EDITOR / ".build/check" / f"session-{self.name}.log").read_text(encoding="utf-8", errors="replace").splitlines()
        errors = [index for index, line in enumerate(lines) if "ERROR:" in line]
        if errors:
            print(f"FAIL Godot printed {len(errors)} errors. The first one:\n" + "\n".join(lines[errors[0]:errors[0] + 8]), flush=True)
        return not errors

    def run(self, action, way=None):
        label = self.labels[action.command]
        if way == "key" and getattr(action, SYSTEM):
            self.do("key", getattr(action, SYSTEM))
        elif way == "menu" and way in action.by:
            self.do("menu", f"row:{self.do('state')['selection'][-1]}")
            self.do("press", f"menu:{label}")
        elif way == "button" and way in action.by:
            self.do("press", f"godot:{label}")
        else:
            self.do("run", action.command)

    def step(self, step, way=None):
        verb, action = step.words[0], step.action
        asked = step.as_action(self.do("state")["selection"] or self.made) if way == "action" and action else None
        if asked:
            done = self.do("do", json.dumps([asked]))
            # A gesture chooses the node that it makes, and an action never does.
            if done["created"]:
                self.do("select", *done["created"])
                # A 3D scene refuses to choose a 2D node. Its creation alone does.
                self.made = done["created"]
        elif verb == "set":
            numbers = step.words[2].split(",")
            slot, inside, _ = step.words[1].rpartition("›")
            if inside and not self.do("elements", f"prop:{step.words[1]}")["elements"]:
                self.do("press", f"res:{slot}")
            for axis, number in enumerate(numbers):
                self.do("press", f"prop:{step.words[1]}" + (f":{axis}" if len(numbers) > 1 else ""))
                self.do("type", number)
                self.do("key", "enter")
        elif verb == "new":
            self.do("press", f"prop:{step.words[1]}")
            self.do("press", f"new:{step.words[1]}:{step.words[2]}")
        elif verb == "choose":
            slot = f"res:{step.words[1]}"
            filled = slot in self.do("elements", slot)["elements"]
            self.do("drag", f"file:{step.words[2]}", slot if filled else f"prop:{step.words[1]}")
        elif verb == "clear":
            self.do("press", f"clear:{step.words[1]}")
        elif verb == "place":
            component, value = step.pose()
            label = {"position": "Position", "rotation": "Rotation", "scale": "Échelle"}[component]
            named = lambda text: self.do("elements", text)["elements"]
            spatial = bool(named("axis:"))
            # A 2D node has its pose among its other properties, in a section closed at first.
            if not spatial and not named(f"prop:{component}"):
                self.do("press", next(name for name in named("section:") if name.endswith("›Transform")))
            for axis, number in enumerate(value):
                self.do("press", f"axis:{label}:{axis}" if spatial else f"prop:{component}" + (f":{axis}" if len(value) > 1 else ""))
                self.do("type", f"{number:g}")
                self.do("key", "enter")
        elif verb == "select":
            self.do("select", *step.nodes)
        elif verb == "menu":
            self.do("menu", f"row:{step.nodes[0]}")
            self.do("press", f"menu:{self.labels[action.command]}")
        elif verb == "drag":
            self.do("drag", f"{'file' if action.drag == 'scene' else 'row'}:{step.nodes[0]}", f"row:{step.nodes[1]}")
        elif action.asks == "file":
            # The dialog of the system cannot be opened: the session has a word of its own.
            self.do(verb, step.answer)
        else:
            self.run(action, way)
            if step.answer:
                self.do("type", step.answer)
                self.do("key", "enter")

    def undo_all(self):
        left = self.do("state")["undo"]
        while left:
            left = self.do("run", "Undo")["undo"]


def without_ids(text):
    """Each new node has a random number."""
    return re.sub(r" unique_id=\d+", "", re.sub(r'uid="uid://\w+"', "", text))


def as_godot(text):
    """The lines of a scene, without what Godot writes otherwise when it saves one from a script: only its
    editor knows the uid of a file. It sorts the files by id, and Workbench by their first use. A node placed
    by Workbench has its position, and Godot writes the matrix."""
    text = re.sub(r" uid=\"[^\"]*\"", "", text)
    text = re.sub(r"^position = Vector3\((.*)\)$", r"transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, \1)", text, flags=re.M)
    lines = text.splitlines()
    files = sorted(line for line in lines if line.startswith("[ext_resource "))
    return files + [line for line in lines if not line.startswith("[ext_resource ")]


def ways(test):
    """The other ways that some action of the test has. A step that is itself a click has one only."""
    ours = [step.action for step in test.steps if step.action and step.words[0] not in ("menu", "drag", "set", "place", "new", "choose", "clear") and step.action.asks != "file"]
    found = [way for way in WAYS if any(getattr(action, SYSTEM) if way == "key" else way in action.by for action in ours)]
    return found + ["action"] * any(step.action.action for step in test.steps if step.action)


def prove(editor, test, start):
    """Does the test in Workbench. Gives the scene it leaves, and what went wrong."""
    problems = []
    editor.do("select", ".")
    scene = start
    try:
        for step in test.steps:
            editor.step(step)
            before, scene = scene, editor.text()
            if step.action and not step.action.quiet and scene == before and not (test.refused and step is test.steps[-1]):
                problems.append(f"« {step} » : {features.NOTHING}")
    except Refused as refusal:
        scene = editor.text()
        if not test.refused or step is not test.steps[-1]:
            problems.append(f"l’étape « {step} » est refusée : {refusal}")
    undo = editor.do("state")["undo"]
    if test.refused:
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
        for way in ways(test):
            editor.undo_all()
            editor.do("select", ".")
            try:
                for step in test.steps:
                    editor.step(step, way)
                same = (lambda text: text) if way == "action" else without_ids
                if same(editor.text()) != same(scene):
                    problems.append(f"{WAYS[way]}, la scène n’est pas la même :\n" + difference(scene.splitlines(), editor.text().splitlines()))
            except Refused as refusal:
                problems.append(f"{WAYS[way]}, l’étape « {step} » est refusée : {refusal}")
                if editor.do("state")["typing"]:
                    editor.do("key", "escape")
    if editor.do("state")["typing"]:
        editor.do("key", "escape")
    editor.undo_all()
    if editor.text() != start:
        problems = problems or ["annuler ne rend pas la scène de départ :\n" + difference(start.splitlines(), editor.text().splitlines())]
        raise AssertionError("\n".join([f"FAIL {test.name}, et les tests suivants n’ont plus leur scène de départ", *problems]))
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


def for_godot(step):
    """A step, as rejeu/plugin.gd does it."""
    if step.words[0] == "drag":
        return {"drag": step.nodes[0], "onto": step.nodes[1]}
    asked = {"select": step.nodes} if step.nodes else {}
    return asked | ({"replay": step.action.replay, "asks": step.action.asks, "answer": step.answer} if step.action else {})


def replay(work, tests):
    """The real editor of Godot does the same steps."""
    project = new_project(work / "godot")
    asked = [{"steps": [for_godot(step) for step in test.steps], "out": f"res://essai{index}.tscn"} for index, test in enumerate(tests)]
    (work / "rejeu.json").write_text(json.dumps({"scene": f"res://{SCENE}", "tests": asked}), encoding="utf-8")
    with open(project / "project.godot", "a", encoding="utf-8") as settings:
        settings.write('\n[editor_plugins]\n\nenabled=PackedStringArray("res://addons/rejeu/plugin.cfg")\n')
    return project, godot(project, work / "profil-rejeu", "--editor", REJEU=str(work / "rejeu.json"))


def read(work, name, project, scenes, more):
    """What Godot reads in these scenes. It saves again, in their place, those of `more`."""
    out = work / f"{name}.json"
    done = godot(project, work / f"profil-{name}", "--script", "res://releve.gd", "--", str(out), *(f"res://{scene}" for scene in scenes), *more)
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


def report(results, mode):
    """What each action did, for the person who reads a new test."""
    lines = ["# Ce que les actions ont changé", "", f"Page écrite par `./check.sh e2e {mode}`, à partir des scènes que Godot relit."]
    for test, change, gap in results:
        lines += ["", f"## {test.name}", "", " ".join(f"`{step}`" for step in test.steps), "", "```diff", change or "(rien)", "```"]
        if gap:
            lines += ["", f"Écart avec Godot (- Godot, + Workbench) : {test.differs or 'non déclaré'}", "", "```diff", gap, "```"]
    path = Path(os.environ.get("WORKBENCH_LOG") or CACHE / "check/features").with_name(f"{mode}-report.md")
    path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    return path


def main(mode):
    parts = features.parts()
    if mode not in parts:
        sys.exit(f"Usage: features.py {' | '.join(parts)}")
    tests = [*parts[mode], WITNESS]
    proofs = chains.PROOFS if mode == features.CHAINS else {}
    began, count, turn = time.time(), len(tests) + len(proofs), iter(range(1, 1000))

    def doing(what):
        """Written at once: a run stopped at its time limit says where it was."""
        print(f"[{time.time() - began:.0f} s] {what}", flush=True)

    def starts(name):
        doing(f"{next(turn)}/{count} {name}")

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
                starts(test.name)
                scene, found = prove(editor, test, start)
                (ours / f"essai{index}.tscn").write_text(scene, encoding="utf-8", newline="\n")
                problems.append(found)
            # The scenes that Godot must save as they are.
            exact = {f"essai{index}.tscn": (test.name, problems[index]) for index, test in enumerate(tests)
                     if {"new", "choose", "clear"} & {step.words[0] for step in test.steps}}
            together = chains.prove(editor, start, ours, exact, proofs, starts)
            exact = {scene: (*proof, (ours / scene).read_text(encoding="utf-8")) for scene, proof in exact.items()}
            written = [[step.answer for step in test.steps if step.action and step.action.asks == "file"] for test in tests]
            files = sorted({file for one in written for file in one})
            for file in files:
                shutil.copy(editor.folder / "project" / file, ours / file)
            doing("le rejeu dans Godot")
            finish(replaying, work / "profil-rejeu", "le rejeu dans Godot")
        finally:
            if replaying.poll() is None:
                replaying.kill()
            quiet = editor.close() if editor else False
        answers = json.loads((work / "rejeu.json.done").read_text(encoding="utf-8"))
        doing("la lecture des scènes par Godot")
        scenes = [SCENE, *(f"essai{index}.tscn" for index in range(len(tests))), *files]
        again = [f"again:res://{scene}" for scene in exact]
        reading = [(name, *read(work, name, project, scenes, more)) for name, project, more in (("workbench", ours, again), ("godot", godot_project, []))]
        reads = []
        for name, out, process in reading:
            finish(process, work / f"profil-{name}", "la lecture des scènes")
            reads.append(json.loads(out.read_text(encoding="utf-8")))
        for scene, (_, found, text) in exact.items():
            saved = (ours / scene).read_text(encoding="utf-8")
            if scene not in reads[0]["again"] or as_godot(saved) != as_godot(text):
                found.append("Godot n’enregistre pas notre scène à l’identique (- Workbench, + Godot) :\n" + difference(as_godot(text), as_godot(saved)))
        print(f"AGAIN {len(reads[0]['again'])} scenes that Godot opens, then saves line for line")
    failed, results = 0, []
    before = reads[0][f"res://{SCENE}"]
    for index, (test, found) in enumerate(zip(tests, problems)):
        mine, theirs = (lines_of(one, index, written[index]) for one in reads)
        answer = answers.get(f"res://essai{index}.tscn", "")
        found += features.judge(test, before, mine, theirs, answer, difference)
        if answer.startswith("rejeu : ") and test.refused:
            found.append(f"le rejeu n’a pas pu demander l’action à Godot : {answer}")
        if test is WITNESS:
            # Seen when it is done, and seen when the scenes are compared.
            seen = [problem for problem in found if features.NOTHING in problem]
            found = [] if len(seen) == len(found) == 2 else [f"le garde-fou ne voit plus une action sans effet : {found}"]
        else:
            results.append((test, difference(before, mine), difference(theirs, mine)))
        failed += bool(found)
        print(f"{'FAIL' if found else 'PASS'} {test.name}")
        for problem in found:
            print("    " + problem.replace("\n", "\n      "))
    for name, found in together:
        failed += bool(found)
        print(f"{'FAIL' if found else 'PASS'} {name}")
        for problem in found:
            print("    " + problem.replace("\n", "\n      "))
    print(f"REPORT {report(results, mode)}")
    print(f"FEATURES {len(tests) + len(together) - failed}/{len(tests) + len(together)} in {time.time() - began:.1f}s")
    if failed or not quiet:
        sys.exit(1)
    # As platformer.sh does, for check.sh.
    print("MODE PASSED")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "")
