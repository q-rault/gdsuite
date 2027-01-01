"""Run every "features" case of Godot's own GDScript tests through the engine.

Without --corpus, the tests are fetched from the commit of the pinned Godot.

The scripts of gdscript/ run in Godot too, and must print the same there.

A case passes when the engine prints exactly the .out file Godot keeps for it.
The cases listed in gdscript-passing.txt must pass. The others are reported,
with the reason the engine gives.
"""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from itertools import zip_longest
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from compare import ENGINE, HERE, LOGS, TARGET

TAG = "4.8-stable"
COMMIT = "6b1d9928daae3867beddb1110a99468b4b09cf34"
TESTS = "modules/gdscript/tests/scripts"
SUITES = ("parser/features", "runtime/features", "analyzer/features")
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


RUNNER = """extends SceneTree

func _init():
	for path in OS.get_cmdline_user_args():
		print("GDTEST_OK")
		load(path).new().test()
	quit()
"""


def compare(script):
    """Run one of our own cases in Godot and in the engine."""
    with tempfile.TemporaryDirectory(dir=TARGET, ignore_cleanup_errors=True) as folder:
        project = Path(folder) / "project"
        project.mkdir()
        (project / "project.godot").write_text("config_version=5\n", encoding="utf-8")
        (project / "runner.gd").write_text(RUNNER, encoding="utf-8")
        shutil.copy(script, project)
        env = dict(os.environ, APPDATA=folder, LOCALAPPDATA=folder, XDG_DATA_HOME=folder,
                   XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=folder)
        path = f"res://{script.name}"
        outputs = []
        for command in ([env["GODOT_EXE"], "--headless", "--no-header", "--quit-after", "2", "--path", project,
                         "--script", "res://runner.gd", "--", path],
                        [ENGINE, "--gdscript-test", project, path]):
            result = subprocess.run(command, env=env, capture_output=True, timeout=30)
            errors = result.stderr.decode("utf-8", "replace")
            if result.returncode or "SCRIPT ERROR" in errors:
                raise SystemExit(f"{script.name}: {command[0]} failed\n{errors}")
            outputs.append(result.stdout.decode("utf-8", "replace").splitlines())
        for number, (theirs, ours) in enumerate(zip_longest(*outputs), 1):
            if ours != theirs:
                raise SystemExit(f"{script.name}: line {number}: {ours!r}, Godot has {theirs!r}")
    print(f"{script.name}: {len(outputs[0])} lines match")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--corpus", type=Path, help="modules/gdscript/tests/scripts of Godot " + TAG)
    parser.add_argument("--update", action="store_true", help="rewrite the list of passing cases")
    args = parser.parse_args()
    for script in sorted((HERE / "gdscript").glob("*.gd")):
        compare(script)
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
