"""Run every "features" case and every runtime error of Godot's own GDScript tests through the engine.

Without --corpus, the tests are fetched from the commit of the pinned Godot.

The scripts of gdscript/ run in Godot too, and must print the same there. Those of
gdscript/errors/ make errors, which must say the same, in the same function and line.

A case passes when the engine prints exactly the .out file Godot keeps for it.
The cases listed in gdscript-passing.txt must pass. The others are reported,
with the reason the engine gives. Those whose script Godot itself disabled
(.notest.gd) count as not passing.
"""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import difflib
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import tempfile

from compare import CERTIFICATES, ENGINE, HERE, LOGS, TARGET

TAG = "4.8-stable"
COMMIT = "6b1d9928daae3867beddb1110a99468b4b09cf34"
TESTS = "modules/gdscript/tests/scripts"
SUITES = ("parser/features", "runtime/features", "runtime/errors", "analyzer/features")
PASSING = HERE / "gdscript-passing.txt"


def prepare(corpus=None):
    """A copy of the tests, without the folders Godot's own runner skips."""
    root = TARGET / "gdscript-tests"
    shutil.rmtree(root, ignore_errors=True)
    if corpus is None:
        source = TARGET / "godot-tests"
        corpus = source / TESTS
        done = source / "done"
        if not done.is_file() or done.read_text() != COMMIT:
            shutil.rmtree(source, ignore_errors=True)
            source.mkdir(parents=True)
            git = ["git", "-C", source, "-c", "core.autocrlf=false"]
            for command in (["init", "--quiet"],
                            ["remote", "add", "origin", "https://github.com/godotengine/godot"],
                            ["sparse-checkout", "set", TESTS],
                            ["fetch", "--quiet", "--depth", "1", "--filter=blob:none", "origin", COMMIT],
                            ["-c", "advice.detachedHead=false", "checkout", "--quiet", COMMIT]):
                subprocess.run([*git, *command], check=True, timeout=300)
            done.write_text(COMMIT)
    shutil.copytree(corpus, root, ignore=shutil.ignore_patterns("completion", "lsp"))
    return root


def run(root, script):
    name = script.relative_to(root).with_suffix("").as_posix()
    if not script.is_file() and script.with_suffix(".notest.gd").is_file():
        return name, "disabled", "Godot doesn't run it either"
    expected = script.with_suffix(".out").read_text(encoding="utf-8")
    try:
        result = subprocess.run([ENGINE, "--gdscript-test", root, f"res://{name}.gd"],
                                capture_output=True, timeout=20)
    except subprocess.TimeoutExpired:
        return name, "timeout", "took more than 20 seconds"
    output = result.stdout.decode("utf-8", "replace").replace("\r\n", "\n")
    errors = result.stderr.decode("utf-8", "replace").strip().splitlines()
    if result.returncode:
        return name, "error", errors[-1] if errors else f"exit code {result.returncode}"
    if output.rstrip("\n") == expected.replace("\r\n", "\n").rstrip("\n") and not errors:
        return name, "passed", ""
    for number, (ours, theirs) in enumerate(
            zip(output.splitlines() + [None], expected.splitlines() + [None]), 1):
        if ours != theirs:
            return name, "mismatch", f"line {number}: {ours!r}, Godot has {theirs!r}"
    return name, "mismatch", errors[-1] if errors else "different length"


RUNNER = """extends Node

func _ready():
	load("res://%s").new().test()
"""
SCENE = """[gd_scene load_steps=2 format=3]

[ext_resource type="Script" path="res://runner.gd" id="1"]

[node name="Runner" type="Node"]
script = ExtResource("1")
"""


def told(output, engine):
    """The lines of a run, each error with its place on one of them.

    How far Godot indents the place depends on the platform. Only Godot says where
    its own code made an error, and the calls that led to it.
    """
    lines = output.splitlines()
    found = []
    at = 0
    while at < len(lines):
        line = lines[at]
        at += 1
        if not re.match(r"(SCRIPT ERROR|ERROR|WARNING): ", line):
            found.append(line)
            continue
        if engine and not line.startswith("SCRIPT ERROR"):
            found.append(line)
            continue
        # A message can have several lines. The place comes after.
        while at < len(lines) and not re.match(r" +at: ", lines[at]):
            line += "\n" + lines[at]
            at += 1
        place = "   " + lines[at].strip() if at < len(lines) else ""
        at += 1
        while at < len(lines) and re.match(r" +(GDScript backtrace|\[\d+\] )", lines[at]):
            at += 1
        # Godot fails again on its own once the stack overflowed.
        if "Stack underflow! (Engine Bug)" in line:
            continue
        found += (line + place if line.startswith("SCRIPT ERROR") else line).splitlines()
    return found


def compare(script):
    """Run one of our own cases in Godot and in the engine, as a project."""
    makes_errors = script.parent.name == "errors"
    with tempfile.TemporaryDirectory(dir=TARGET, ignore_cleanup_errors=True) as folder:
        project = Path(folder) / "project"
        project.mkdir()
        (project / "project.godot").write_text(
            'config_version=5\n\n[application]\n\nrun/main_scene="res://main.tscn"\n', encoding="utf-8")
        (project / "main.tscn").write_text(SCENE, encoding="utf-8")
        (project / "runner.gd").write_text(RUNNER % script.name, encoding="utf-8")
        shutil.copy(script, project)
        env = dict(os.environ, APPDATA=folder, LOCALAPPDATA=folder, XDG_DATA_HOME=folder,
                   XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=folder)
        outputs = []
        for command in ([env["GODOT_EXE"], "--headless", "--no-header"], [ENGINE]):
            result = subprocess.run([*command, "--path", project, "--quit-after", "2"], env=env,
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30)
            output = result.stdout.decode("utf-8", "replace")
            if result.returncode or ("SCRIPT ERROR" in output and not makes_errors):
                raise SystemExit(f"{script.name}: {command[0]} failed\n{output}")
            outputs.append([line for line in told(output, command[0] == ENGINE) if line != CERTIFICATES])
        if not outputs[0]:
            raise SystemExit(f"{script.name}: Godot printed nothing")
        name = script.relative_to(HERE).as_posix()
        differences = list(difflib.unified_diff(*outputs, "Godot", "GDSuite Engine", lineterm="", n=0))
    if differences:
        return False, f"{name}: outputs differ\n" + "\n".join(differences)
    return True, f"{name}: {len(outputs[0])} lines match"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--corpus", type=Path, help="modules/gdscript/tests/scripts of Godot " + TAG)
    parser.add_argument("--update", action="store_true", help="rewrite the list of passing cases")
    args = parser.parse_args()
    TARGET.mkdir(parents=True, exist_ok=True)
    # Each one opens a Godot: only a few at a time.
    with ThreadPoolExecutor(4) as pool:
        compared = list(pool.map(compare, sorted((HERE / "gdscript").rglob("*.gd"))))
    for _, line in compared:
        print(line.encode("ascii", "backslashreplace").decode())
    if not all(matches for matches, _ in compared):
        raise SystemExit("our own cases don't print the same in both engines")
    root = prepare(args.corpus)
    scripts = [out.with_suffix(".gd") for suite in SUITES
               for out in sorted((root / suite).glob("*.out"))]
    if not scripts:
        raise SystemExit(f"no cases in {root}")
    with ThreadPoolExecutor(os.cpu_count() or 1) as pool:
        results = list(pool.map(lambda script: run(root, script), scripts))
    passed = [name for name, status, _ in results if status == "passed"]
    suites = {suite: {"passed": sum(name.startswith(suite) for name in passed),
                      "total": sum(name.startswith(suite) for name, *_ in results)}
              for suite in SUITES}
    LOGS.mkdir(parents=True, exist_ok=True)
    (LOGS / "gdscript.json").write_text(json.dumps({
        "godot": TAG, "passed": len(passed), "total": len(results), "suites": suites,
        "cases": [{"id": name, "status": status, "detail": detail}
                  for name, status, detail in results],
    }, indent=2) + "\n", encoding="utf-8")
    for name, status, detail in results:
        if status != "passed":
            print(f"{status}: {name}: {detail}".encode("ascii", "backslashreplace").decode())
    print(json.dumps(suites))
    print(f"{len(passed)} of {len(results)} cases pass", Counter(s for _, s, _ in results))
    if args.update:
        PASSING.write_text("\n".join(passed) + "\n", encoding="utf-8", newline="\n")
        return
    lost = set(PASSING.read_text(encoding="utf-8").split()) - set(passed)
    if lost:
        raise SystemExit(f"cases that passed before: {sorted(lost)}")


if __name__ == "__main__":
    main()
