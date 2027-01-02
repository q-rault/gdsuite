"""Run the verification suite and preserve the status of each required check."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

import gdscript
from compare import BUILD, CASES, CONTRACT, ENGINE, HERE, LOGS, TARGET

ROOT = HERE.parents[1]
CARGO = ["cargo", "test", "--locked", "--manifest-path", "engine/Cargo.toml"]


def run(label, command, env=None, timeout=120, expected_error=None):
    path = LOGS / f"{label}.log"
    with path.open("wb") as stream:
        result = subprocess.run(command, cwd=ROOT, env=env, stdout=stream, stderr=subprocess.STDOUT,
                                timeout=timeout)
    log = path.read_text(encoding="utf-8", errors="replace")
    if result.returncode or (expected_error and expected_error not in log):
        raise SystemExit(f"{label} failed, see {path}")
    return log


def starter():
    # Keep upstream's intentional compile failure visible as an unmatched case.
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        project = shutil.copytree(ROOT / "examples/starter", Path(tmp) / "starter",
                                  ignore=shutil.ignore_patterns(".godot", "addons"))
        env = dict(os.environ, APPDATA=tmp, LOCALAPPDATA=tmp, XDG_DATA_HOME=tmp,
                   XDG_CONFIG_HOME=tmp, XDG_CACHE_HOME=tmp)
        run("starter-import", [env["GODOT_EXE"], "--headless", "--import", "--path", project],
            env, 30, 'Static function "add_coin()" not found')
        with (LOGS / "starter-engine.log").open("wb") as stream:
            result = subprocess.run([ENGINE, "--path", project, "--", "0"], env=env,
                                    stdout=stream, stderr=subprocess.STDOUT, timeout=15)
        if result.returncode != 1 or "the resource class SpriteFrames is unsupported" not in (
                LOGS / "starter-engine.log").read_text(encoding="utf-8"):
            raise SystemExit("Starter project behavior changed. Review the retained discrepancy.")
    return "known gap"


def projects():
    run("projects", [sys.executable, HERE / "compare.py"], timeout=480)
    result = json.loads((LOGS / "results.json").read_text(encoding="utf-8"))
    if (result["oracle"] != BUILD or result["contract"] != CONTRACT or result["status"] != "passed"
            or result["passed"] != result["total"] or result["total"] != len(CASES)
            or {case["id"] for case in result["cases"] if case["matched_lines"]} != CASES.keys()):
        raise SystemExit("incomplete project evidence")


def upstream():
    scripts = sorted((HERE / "upstream").glob("*.gd"))
    results = [gdscript.run(HERE / "upstream", script) for script in scripts]
    failed = [result for result in results if result[1] != "passed"]
    if not results or failed:
        raise SystemExit(f"upstream cases failed: {failed}")
    (LOGS / "upstream.json").write_text(json.dumps([name for name, *_ in results], indent=2) + "\n",
                                        encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--require-corpus", action="store_true",
                        help="also block on unresolved corpus differences")
    args = parser.parse_args()
    LOGS.mkdir(parents=True, exist_ok=True)
    checks = {
        "rust": lambda: run("rust", CARGO),
        "upstream": upstream,
        "gdscript": lambda: run("gdscript", [sys.executable, HERE / "gdscript.py"], timeout=600),
        "projects": projects,
        "extension": lambda: run("extension", [sys.executable, HERE.parent / "extension/compare.py"]),
        "pack": lambda: run("pack", [sys.executable, HERE.parent / "pack/compare.py"], timeout=300),
        "starter": starter,
    }
    status = {name: "pending" for name in checks}
    summary = LOGS / "gate.json"

    def save():
        summary.write_text(json.dumps(status, indent=2) + "\n", encoding="utf-8")

    save()
    for name, check in checks.items():
        print(f"Checking {name}", flush=True)
        status[name] = "failed"
        save()
        result = check()
        status[name] = "known gap" if result == "known gap" else "passed"
        save()
    if args.require_corpus and "known gap" in status.values():
        raise SystemExit("Unresolved corpus difference. See gate.json and starter logs.")
    print(json.dumps(status))


if __name__ == "__main__":
    main()
