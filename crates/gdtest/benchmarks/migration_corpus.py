#!/usr/bin/env python3
"""benchmarks/migration_corpus.py — do game tests written for GUT or gdUnit4 still
behave after `gdtest migrate`?

migration_e2e.py uses GUT's and gdUnit4's own suites, which test the frameworks
themselves. This uses benchmarks/migration_corpus/: a small game (a player scene,
health with signals, an inventory, a timer-driven spawner, a service to mock,
static damage rules) with the tests a game would write for it, once in GUT style
(gut/) and once in gdUnit4 style (gdunit4/): hooks, assertions, signals, scenes,
awaits, doubles and mocks, parameterised tests, inner classes.

Every test must pass, except tests whose name contains `must_fail`: they must
fail. They catch a migration that turns an assertion into a no-op, which would
make every other test pass for the wrong reason.

The check copies the corpus to a work directory, runs `gdtest migrate`, runs the
migrated tests with gdtest and compares each outcome with the expectation. A test
the migrator flags or blocks counts as a mismatch too: the corpus only uses
everyday idioms, so each one is a gap. Known gaps are listed, with the reason, in
migration_corpus/known_gaps.json; a listed test that now behaves as expected also
fails the check, so the list does not go stale.

--original runs the same tests with the real framework instead, to check that
the corpus itself is right (every test passes there, every must_fail test fails).
--installed keeps the real framework in addons/ while the migrated tests run, as
in a project that migrates step by step: gdtest's classes must not clash with
the framework's global class names.


    python3 benchmarks/migration_corpus.py                       # both frameworks
    python3 benchmarks/migration_corpus.py --framework gut
    python3 benchmarks/migration_corpus.py --original gut=/up/gut-v9.7.1/addons/gut \\
        --original gdunit4=/up/gdunit4-v6.2.3/addons/gdUnit4
    python3 benchmarks/migration_corpus.py --installed gdunit4=/up/gdunit4-v6.2.3/addons/gdUnit4

Exit codes: 0 every test as expected, 1 setup error, 2 mismatches.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
from migration_e2e import (  # noqa: E402  (same readers as the upstream check)
    check_parse_errors, issues_by_test, read_gdtest_junit, read_gdunit4_junit, read_gut_junit, scopes,
    test_issues,
)

CORPUS = SCRIPT_DIR / "migration_corpus"
REPO = SCRIPT_DIR.parent
FRAMEWORKS = {"gut": "GUT", "gdunit4": "gdUnit4"}
ADDON_DIR = {"gut": "gut", "gdunit4": "gdUnit4"}
MIGRATED = "migrated"


def expected_tests(framework: str) -> dict[str, str]:
    """`<framework>/<file>::[Inner.]test` -> "pass" or "fail", from the sources."""
    out = {}
    for path in sorted((CORPUS / framework).glob("*.gd")):
        for _start, _end, kind, name in scopes(path.read_text(encoding="utf-8")):
            if kind == "test":
                out[f"{framework}/{path.name}::{name}"] = "fail" if "must_fail" in name else "pass"
    return out


def run(cmd: list[str], log: Path, cwd: Path | None = None, timeout: int = 600) -> int:
    with log.open("w", encoding="utf-8") as out:
        try:
            return subprocess.run([str(c) for c in cmd], stdout=out, stderr=subprocess.STDOUT,
                                  cwd=cwd, timeout=timeout).returncode
        except subprocess.TimeoutExpired:
            out.write(f"\ntimed out after {timeout}s\n")
            return 124


def copy_corpus(work: Path) -> None:
    if work.exists():
        shutil.rmtree(work)
    shutil.copytree(CORPUS, work, ignore=shutil.ignore_patterns(".godot", MIGRATED, "known_gaps.json"))


def copy_addon(framework: str, addon: Path, work: Path) -> None:
    # gdUnit4 ships its own test suite inside the addon: not needed to run ours.
    skip_own_tests = lambda d, names: ["test"] if Path(d) == addon else []  # noqa: E731
    shutil.copytree(addon, work / "addons" / ADDON_DIR[framework], ignore=skip_own_tests)


def migrated_outcomes(framework: str, work: Path, args, installed: Path | None = None) -> tuple[dict, dict, Path]:
    """Migrate the corpus, run it with gdtest; outcomes and migrator issues per test.

    With `installed`, the original framework stays in addons/ during the run."""
    shutil.copytree(REPO / "addons" / "gdtest", work / "addons" / "gdtest")
    if installed:
        copy_addon(framework, installed, work)
    out = work / MIGRATED
    logs = work / "logs"
    logs.mkdir(exist_ok=True)
    code = run([args.gdtest_bin, "migrate", framework, work / framework, "--project-path", work, "--out", out],
               logs / f"{framework}-migrate.txt")
    report_path = out / f"{framework}_migration_report.json"
    if not report_path.is_file():
        sys.exit(f"migration_corpus: `gdtest migrate {framework}` wrote no report (exit {code}); "
                 f"see {logs / f'{framework}-migrate.txt'}")
    report = json.loads(report_path.read_text(encoding="utf-8"))
    files = sorted(str(p) for p in out.rglob("*.gd"))
    junit = logs / f"{framework}-gdtest.xml"
    run([args.godot_exe, "--headless", "--path", work, "--import"], logs / "import.txt")
    with junit.open("w", encoding="utf-8") as stdout, (logs / f"{framework}-gdtest-stderr.txt").open("w") as err:
        subprocess.run([str(args.gdtest_bin), *files, "--godot-exe", str(args.godot_exe), "--project-path", str(work),
                        "--reporter", "junit", "-j", str(args.jobs)], stdout=stdout, stderr=err, timeout=900)
    outcomes = read_gdtest_junit(junit, MIGRATED)
    # A file that does not load fails each of its tests the same way: say why.
    unloadable = sorted({k.partition("::")[0] for k, (_, msg) in outcomes.items() if "cannot be instantiated" in msg})
    errors = check_parse_errors(str(args.godot_exe), work, unloadable, MIGRATED)
    outcomes = {k: (got, f"does not load: {errors[k.partition('::')[0]]}" if k.partition("::")[0] in errors else msg)
                for k, (got, msg) in outcomes.items()}
    per_file, _statuses = issues_by_test(work, report)
    issues = {}
    for key in expected_tests(framework):
        file, _, test = key.partition("::")
        found = test_issues(per_file.get(file, {}), test)
        if found:
            issues[key] = sorted({f"{kind}: {pattern}" for kind, pattern in found})
    return outcomes, issues, logs


def original_outcomes(framework: str, addon: Path, work: Path, args) -> tuple[dict, dict, Path]:
    """Run the corpus with the real framework."""
    (work / framework / ".gdignore").unlink()
    copy_addon(framework, addon, work)
    logs = work / "logs"
    logs.mkdir(exist_ok=True)
    run([args.godot_exe, "--headless", "--path", work, "--import"], logs / "import.txt")
    if framework == "gut":
        junit = logs / "gut-junit.xml"
        run([args.godot_exe, "--headless", "--path", work, "-s", "res://addons/gut/gut_cmdln.gd",
             "-gdir=res://gut", "-gexit", f"-gjunit_xml_file={junit.resolve().as_posix()}"], logs / "gut-run.txt")
        outcomes = read_gut_junit(junit) if junit.is_file() else {}
    else:
        run([args.godot_exe, "--headless", "--path", work, "-s", "res://addons/gdUnit4/bin/GdUnitCmdTool.gd",
             "-a", "res://gdunit4", "-rd", "reports", "--ignoreHeadlessMode", "-c"], logs / "gdunit4-run.txt")
        reports = sorted((work / "reports").rglob("*.xml"), key=lambda p: p.stat().st_mtime)
        outcomes = read_gdunit4_junit(reports[-1], work) if reports else {}
    # GUT names files `res://gut/x.gd` or `gut/x.gd` depending on the version.
    return {k.removeprefix("res://"): v for k, v in outcomes.items()}, {}, logs


def check(framework: str, outcomes: dict, issues: dict, known: dict) -> list[dict]:
    rows = []
    for key, want in expected_tests(framework).items():
        got = outcomes.get(key, ("not_run", ""))[0]
        flagged = issues.get(key, [])
        ok = got == want and not flagged
        row = {"test": key, "expected": want, "got": got, "issues": flagged,
               "message": outcomes.get(key, ("", ""))[1]}
        if key in known:
            row["known_gap"] = known[key]
            row["status"] = "known gap fixed" if ok else "known gap"
        else:
            row["status"] = "ok" if ok else "unexpected"
        rows.append(row)
    return rows


def reason(row: dict) -> str:
    """Why a test does not behave as expected, for known_gaps.json."""
    if row["issues"]:
        return "migrator: " + "; ".join(row["issues"])
    return row["message"].split(" (stderr:")[0][:200] or row["got"]


def render(framework: str, mode: str, rows: list[dict]) -> str:
    name = FRAMEWORKS[framework]
    counts = {s: sum(1 for r in rows if r["status"] == s) for s in ("ok", "known gap", "unexpected", "known gap fixed")}
    what = {"original": f"run by {name} itself",
            "migrated": f"after `gdtest migrate {framework}`, run by gdtest",
            "installed": f"after `gdtest migrate {framework}`, run by gdtest with {name} still installed"}[mode]
    out = [f"### Migration corpus, {name} tests {what}", "",
           f"{len(rows)} tests: {counts['ok']} as expected, {counts['known gap']} known gaps, "
           f"**{counts['unexpected']} unexpected**, {counts['known gap fixed']} known gaps now fixed.", ""]
    bad = [r for r in rows if r["status"] != "ok"]
    if bad:
        out += ["| Test | Expected | Got | Status | Why |", "| --- | --- | --- | --- | --- |"]
        for r in bad:
            why = r.get("known_gap") or reason(r)
            if r["status"] == "known gap fixed":
                why = "behaves as expected now: remove it from known_gaps.json"
            why = why.replace("|", "\\|").replace("\n", " ")[:200]
            out.append(f"| `{r['test']}` | {r['expected']} | {r['got']} | {r['status']} | {why} |")
        out.append("")
    return "\n".join(out) + "\n"


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--framework", choices=list(FRAMEWORKS), action="append",
                    help="framework to check (repeatable; default: all)")
    ap.add_argument("--gdtest-bin", type=Path, default=REPO.parents[1] / "target" / "release" / "gdtest")
    ap.add_argument("--godot-exe", default=os.environ.get("GODOT_EXE", "godot4"))
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--original", action="append", default=[], metavar="FRAMEWORK=ADDON_DIR",
                    help="run the corpus with the real framework, from its addon folder, instead of migrating it")
    ap.add_argument("--installed", action="append", default=[], metavar="FRAMEWORK=ADDON_DIR",
                    help="migrate and run with gdtest, keeping the real framework installed in addons/")
    ap.add_argument("--work", type=Path, help="work directory (default: a temporary one, removed afterwards)")
    ap.add_argument("--markdown", type=Path, help="also write the report here")
    ap.add_argument("--write-known-gaps", action="store_true",
                    help="record every test that does not behave as expected in known_gaps.json")
    args = ap.parse_args()

    def addons(items: list[str], flag: str) -> dict[str, Path]:
        out = {}
        for item in items:
            fw, _, path = item.partition("=")
            if fw not in FRAMEWORKS or not Path(path, "plugin.cfg").is_file():
                sys.exit(f"migration_corpus: {flag} wants gut=<addons/gut> or gdunit4=<addons/gdUnit4>, got {item}")
            out[fw] = Path(path).resolve()
        return out

    originals = addons(args.original, "--original")
    installed = addons(args.installed, "--installed")
    if originals and installed:
        sys.exit("migration_corpus: pass --original or --installed, not both")
    frameworks = list(originals) or list(installed) or args.framework or list(FRAMEWORKS)
    known = json.loads((CORPUS / "known_gaps.json").read_text(encoding="utf-8"))
    if not originals and shutil.which(str(args.gdtest_bin)) is None and not args.gdtest_bin.is_file():
        sys.exit(f"migration_corpus: missing {args.gdtest_bin}: run cargo build -p gdtest --release or pass --gdtest-bin")

    root = args.work or Path(tempfile.mkdtemp(prefix="gdtest-corpus-"))
    report, status = [], 0
    gaps = {fw: dict(known.get(fw, {})) for fw in FRAMEWORKS}

    def outcomes_of(fw: str) -> tuple[dict, dict, Path]:
        work = root / fw
        copy_corpus(work)
        if fw in originals:
            return original_outcomes(fw, originals[fw], work, args)
        return migrated_outcomes(fw, work, args, installed.get(fw))

    try:
        # Together: each framework has its own folder, and mostly waits for Godot to start.
        with ThreadPoolExecutor() as pool:
            results = list(pool.map(outcomes_of, frameworks))
        for fw, (outcomes, issues, logs) in zip(frameworks, results):
            rows = check(fw, outcomes, issues, {} if fw in originals else known.get(fw, {}))
            if not outcomes:
                sys.exit(f"migration_corpus: no test results for {fw}; logs in {logs}")
            if args.write_known_gaps and fw not in originals:
                gaps[fw] = {r["test"]: reason(r) for r in rows if r["status"] in ("unexpected", "known gap")}
                rows = check(fw, outcomes, issues, gaps[fw])
            mode = "original" if fw in originals else "installed" if fw in installed else "migrated"
            report.append(render(fw, mode, rows))
            if any(r["status"] in ("unexpected", "known gap fixed") for r in rows):
                status = 2
                if not args.work:
                    print(f"migration_corpus: {fw} mismatches; logs kept in {logs}", file=sys.stderr)
    finally:
        if not args.work and status == 0:
            shutil.rmtree(root, ignore_errors=True)
    if args.write_known_gaps:
        (CORPUS / "known_gaps.json").write_text(json.dumps(gaps, indent=1, sort_keys=True) + "\n",
                                                encoding="utf-8", newline="\n")
    md = "\n".join(report)
    sys.stdout.write(md)
    if args.markdown:
        args.markdown.write_text(md, encoding="utf-8", newline="\n")
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
            summary.write(md)
    sys.exit(status)


if __name__ == "__main__":
    main()
