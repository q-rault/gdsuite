#!/usr/bin/env python3
"""benchmarks/migration_e2e.py — does a migrated suite behave like the original?

api_coverage.py checks migration by function name. This script checks behaviour:
it compares, test by test, the outcome of an upstream suite run by its own
framework (GUT or gdUnit4) with the outcome of the same suite after
`gdtest migrate` run by gdtest.

The runs themselves are done by eval_gut_game.sh / eval_gdunit4_game.sh with
MIGRATE=1 (see .github/workflows/upstream-migration-e2e.yml). This script reads
their results directory:

    baseline_gut_junit.xml | baseline_gdunit4_junit.xml   original framework's JUnit
                                                          (absent with SKIP_ORIGINAL=1)
    gut_migration_report.json | gdunit4_migration_report.json
    gdtest_junit.xml, gdtest_stderr.txt                    the migrated run

The original framework's results only change with its version, so they are kept
in coverage/upstream/<framework>-<version>.json: `compare` writes that file after a
full run, and reads it when the eval script ran with SKIP_ORIGINAL=1.

Each test the original framework ran lands in one bucket:

    pass                  migrated with no warning, passes in gdtest
    regression            migrated with no warning, passes in the original, but
                          fails, is skipped or does not run in gdtest. These are
                          silent behaviour changes and the ones to fix.
    flagged               the migrator asked for a manual follow-up in this test,
                          its inner class, or file-wide (outside any test)
    not_convertible       the migrator reports a blocked pattern for this test, or
                          did not migrate its file at all
    baseline_not_passing  failed, skipped or pending in the original run: no
                          reference to compare with

An issue outside any test function (a helper, a hook, the class body) applies to
every test in its file or inner class, since the script cannot tell which tests
use it.

Usage:
    # Clone an upstream release (latest unless --ref); prints dir=... and version=...
    python3 benchmarks/migration_e2e.py fetch --framework gut --cache /tmp/up

    # Classify, compare with the committed baseline, fail on new regressions
    python3 benchmarks/migration_e2e.py compare --framework gut --version v9.7.1 \\
        --project /tmp/up/gut-v9.7.1 --results results/gut \\
        --baseline benchmarks/coverage/migration_e2e.json --fail-on-new-regressions \\
        --json out.json --markdown out.md

    # Record the current result as the baseline for that framework
    python3 benchmarks/migration_e2e.py compare ... --write-baseline benchmarks/coverage/migration_e2e.json

    # Merge result JSONs (e.g. downloaded CI artifacts) into the baseline
    python3 benchmarks/migration_e2e.py baseline gut.json gdunit4.json \\
        --out benchmarks/coverage/migration_e2e.json

Exit codes: 0 ok, 1 usage/setup error, 2 `--fail-on-new-regressions` found tests
that regress now and did not in the baseline.
"""

from __future__ import annotations

import argparse
import collections
import datetime
import json
import os
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
from api_coverage import fetch  # noqa: E402  (same clone logic as the API check)

BUCKETS = ["pass", "regression", "flagged", "not_convertible", "baseline_not_passing"]
RANK = {"pass": 0, "skipped": 1, "fail": 2}


# ── JUnit ─────────────────────────────────────────────────────────────────────

def _outcome(case: ET.Element) -> tuple[str, str]:
    for tag in ("failure", "error"):
        el = case.find(tag)
        if el is not None:
            return "fail", (el.get("message") or el.text or "").strip()
    if case.find("skipped") is not None or case.get("status") in ("pending", "risky", "skipped"):
        return "skipped", ""
    return "pass", ""


def _func(name: str) -> str:
    """Parameterised cases carry suffixes like `test_x:0 [1, 2]`; keep the function."""
    m = re.match(r"[^\W\d]\w*", name)
    return m.group(0) if m else name


def _merge(out: dict, key: str, outcome: str, message: str) -> None:
    old = out.get(key)
    if old is None or RANK[outcome] > RANK[old[0]]:
        out[key] = (outcome, message)


def read_gut_junit(path: Path) -> dict[str, tuple[str, str]]:
    """GUT: classname `test/unit/x.gd` or `test/unit/x.gd.InnerClass`."""
    out: dict = {}
    for case in ET.parse(path).iter("testcase"):
        cls = case.get("classname", "")
        file, _, inner = cls.partition(".gd")
        inner = inner.lstrip(".")
        key = f"{file}.gd::{inner + '.' if inner else ''}{_func(case.get('name', ''))}"
        _merge(out, key, *_outcome(case))
    return out


def read_gdunit4_junit(path: Path, project: Path) -> dict[str, tuple[str, str]]:
    """gdUnit4: <testsuite package="dir" name="SuiteFileStem">."""
    out: dict = {}
    stems: dict[str, list[str]] | None = None
    for suite in ET.parse(path).iter("testsuite"):
        rel = f"{suite.get('package', '')}/{suite.get('name', '')}.gd".lstrip("/")
        if not (project / rel).is_file():
            if stems is None:
                stems = collections.defaultdict(list)
                for f in project.rglob("*.gd"):
                    stems[f.stem].append(f.relative_to(project).as_posix())
            found = [p for p in stems.get(suite.get("name", ""), []) if p.startswith(suite.get("package", ""))]
            rel = found[0] if found else rel
        for case in suite.iter("testcase"):
            _merge(out, f"{rel}::{_func(case.get('name', ''))}", *_outcome(case))
    return out


def original_path(res: str, migrated_prefix: str) -> str:
    """`res://[.gdtest_rewrite/]<migrated dir>/<path>` -> `<path>`. gdtest runs some
    files from its assert-rewriting copy under .gdtest_rewrite/."""
    res = res.removeprefix("res://").removeprefix(".gdtest_rewrite/")
    return res.removeprefix(migrated_prefix.strip("/") + "/")


def read_gdtest_junit(path: Path, migrated_prefix: str) -> dict[str, tuple[str, str]]:
    """gdtest: classname `res://<migrated dir>/<original path>`, name `[Inner/]test_x`."""
    out: dict = {}
    if not path.is_file() or path.stat().st_size == 0:
        return out
    try:
        root = ET.parse(path)
    except ET.ParseError:
        return out
    for case in root.iter("testcase"):
        cls = case.get("classname", "").removeprefix("res://")
        cls = original_path(cls, migrated_prefix)
        inner, _, name = case.get("name", "").rpartition("/")
        # `gdtest migrate gut` renames GUT's inner `TestX` classes to `describe_TestX`.
        inner = inner.removeprefix("describe_")
        key = f"{cls}::{inner + '.' if inner else ''}{_func(name)}"
        _merge(out, key, *_outcome(case))
    return out


def read_parse_errors(stderr: Path, migrated_prefix: str) -> dict[str, str]:
    """First Godot parse error per migrated file, keyed by original path."""
    if not stderr.is_file():
        return {}
    return parse_errors_in(stderr.read_text(encoding="utf-8", errors="replace"), migrated_prefix)


def check_parse_errors(godot: str, project: Path, files: list[str], migrated_prefix: str) -> dict[str, str]:
    """Ask Godot why migrated files do not load. gdtest's stderr carries Godot's
    parse errors on some platforms only, so `--check-only` each file."""
    errors: dict[str, str] = {}
    for rel in files:
        res = f"res://{migrated_prefix.strip('/')}/{rel}"
        try:
            run = subprocess.run([godot, "--headless", "--path", str(project), "--check-only", "--script", res],
                                 capture_output=True, text=True, timeout=120)
        except (OSError, subprocess.TimeoutExpired):
            continue
        errors.update(parse_errors_in(run.stdout + "\n" + run.stderr, migrated_prefix))
    return errors


def parse_errors_in(text: str, migrated_prefix: str) -> dict[str, str]:
    errors: dict[str, str] = {}
    lines = text.splitlines()
    for i, line in enumerate(lines):
        m = re.search(r"Parse Error: (.*)", line)
        if not m:
            continue
        for nxt in lines[i + 1:i + 4]:
            at = re.search(r"\(res://([^:)]+\.gd):(\d+)\)", nxt)
            if at:
                rel = original_path(at.group(1), migrated_prefix)
                errors.setdefault(rel, f"line {at.group(2)}: {m.group(1).strip()}")
                break
    return errors


# ── Mapping migrator issues to tests ──────────────────────────────────────────

_HEADER = re.compile(r"^([ \t]*)(?:static\s+)?(func|class)\s+([A-Za-z_]\w*)")


def scopes(text: str) -> list[tuple[int, int, str, str | None]]:
    """(start, end, kind, qualified name) for classes and test functions, 1-based lines."""
    lines = text.splitlines()
    heads = []
    for i, line in enumerate(lines, 1):
        m = _HEADER.match(line)
        if m:
            heads.append((i, len(m.group(1).expandtabs(4)), m.group(2), m.group(3)))
    def width(line: str) -> int | None:
        """Indent of a code line; None for blank and comment lines."""
        stripped = line.lstrip()
        if not stripped or stripped.startswith("#"):
            return None
        return len(line[:len(line) - len(stripped)].expandtabs(4))

    out = []
    for start, indent, kind, name in heads:
        end = len(lines)
        for j in range(start, len(lines)):  # lines[j] is line j + 1
            w = width(lines[j])
            if w is not None and w <= indent:
                end = j
                break
        out.append((start, end, kind, name, indent))
    result = []
    for start, end, kind, name, indent in out:
        owner = None
        if indent > 0:
            for s2, e2, k2, n2, i2 in out:
                if k2 == "class" and i2 < indent and s2 < start <= e2:
                    owner = n2
        if kind == "class":
            result.append((start, end, "class", name))
        elif name.startswith("test"):
            result.append((start, end, "test", f"{owner + '.' if owner else ''}{name}"))
    return result


def issues_by_test(project: Path, report: dict) -> tuple[dict, dict]:
    """Per original file: {test or class or '*': [(kind, pattern)]}, plus the file statuses."""
    per_file: dict[str, dict[str, list]] = {}
    statuses: dict[str, str] = {}
    for f in report["files"]:
        statuses[f["input"]] = f["status"]
        src = project / f["input"]
        text = src.read_text(encoding="utf-8", errors="replace") if src.is_file() else ""
        lines = text.splitlines()
        sc = scopes(text)
        table: dict[str, list] = collections.defaultdict(list)
        for kind, items in (("blocked", f["blocked"]), ("flagged", f["manual_followups"])):
            for issue in items:
                line = issue["line"]
                # An annotation (@GdUnitTestParameters, ...) belongs to the function below it.
                while 0 < line < len(lines) and lines[line - 1].lstrip().startswith("@"):
                    line += 1
                tests = [s for s in sc if s[2] == "test" and s[0] <= line <= s[1]]
                classes = [s for s in sc if s[2] == "class" and s[0] <= line <= s[1]]
                if tests:
                    target = tests[-1][3]
                elif classes:
                    target = classes[-1][3] + ".*"
                else:
                    target = "*"
                table[target].append((kind, issue["pattern"]))
        per_file[f["input"]] = table
    return per_file, statuses


def test_issues(table: dict, test: str) -> list:
    inner = test.rpartition(".")[0]
    return table.get(test, []) + (table.get(inner + ".*", []) if inner else []) + table.get("*", [])


# ── Classification ────────────────────────────────────────────────────────────

def original_junit(framework: str, results: Path) -> Path:
    return results / ("baseline_gut_junit.xml" if framework == "gut" else "baseline_gdunit4_junit.xml")


def read_original(framework: str, project: Path, results: Path) -> dict[str, str]:
    """Outcome of each test in the original framework's own run."""
    path = original_junit(framework, results)
    parsed = read_gut_junit(path) if framework == "gut" else read_gdunit4_junit(path, project)
    return {key: outcome for key, (outcome, _msg) in parsed.items()}


def upstream_cache(directory: Path, framework: str, version: str) -> Path:
    return directory / f"{framework}-{version}.json"


def write_upstream_cache(path: Path, framework: str, version: str, outcomes: dict[str, str]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    data = {"framework": framework, "version": version, "outcomes": dict(sorted(outcomes.items()))}
    path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8", newline="\n")


def classify(framework: str, project: Path, results: Path, migrated_prefix: str,
             baseline: dict[str, str], godot: str | None = None) -> dict:
    report = json.loads((results / f"{framework}_migration_report.json").read_text(encoding="utf-8"))
    migrated = read_gdtest_junit(results / "gdtest_junit.xml", migrated_prefix)
    parse_errors = read_parse_errors(results / "gdtest_stderr.txt", migrated_prefix)
    unloadable = sorted({k.partition("::")[0] for k, (_, msg) in migrated.items()
                         if "cannot be instantiated" in msg} - parse_errors.keys())
    if godot and unloadable:
        parse_errors.update(check_parse_errors(godot, project, unloadable, migrated_prefix))
    per_file, statuses = issues_by_test(project, report)

    tests = {}
    for key, base in sorted(baseline.items()):
        file, _, test = key.partition("::")
        got, message = migrated.get(key, ("not_run", ""))
        if "cannot be instantiated" in message and file in parse_errors:
            message = "parse error " + parse_errors[file]
        issues = test_issues(per_file.get(file, {}), test)
        row = {"baseline": base, "gdtest": got}
        if base != "pass":
            bucket = "baseline_not_passing"
        elif file not in statuses:
            bucket = "not_convertible"
            row["detail"] = "file not migrated"
        elif any(k == "blocked" for k, _ in issues):
            bucket = "not_convertible"
        elif issues:
            bucket = "flagged"
        elif got == "pass":
            bucket = "pass"
        else:
            bucket = "regression"
            if got == "not_run" and file in parse_errors:
                message = "parse error " + parse_errors[file]
            row["detail"] = message or {"not_run": "not run by gdtest", "skipped": "skipped"}.get(got, got)
            # A file that does not load fails all its tests for one reason: the
            # report counts those apart from tests that run and fail.
            unloaded = row["detail"].startswith("parse error") or "cannot be instantiated" in row["detail"]
            row["cause"] = "load" if unloaded or got == "not_run" else "run"
        if issues:
            row["issues"] = sorted({f"{k}: {p}" for k, p in issues})
        row["bucket"] = bucket
        tests[key] = row

    counts = {b: 0 for b in BUCKETS}
    for row in tests.values():
        counts[row["bucket"]] += 1
    counts["flagged_but_passes"] = sum(1 for r in tests.values() if r["bucket"] == "flagged" and r["gdtest"] == "pass")
    counts["total"] = len(tests)
    compared = counts["pass"] + counts["regression"]
    counts["pass_pct"] = round(100 * counts["pass"] / compared, 1) if compared else 0.0
    return {
        "framework": framework,
        "counts": counts,
        "migration": report["summary"],
        "tests": tests,
    }


def rerun_alone(tests: list[str], project: Path, migrated_prefix: str, gdtest_bin: str,
                godot: str | None, harness: str, scratch: Path) -> dict[str, tuple[str, str]]:
    """Run `tests` again with one worker, a file at a time, so no other file runs
    beside them. gdtest runs files in parallel and GUT one after another: a test
    that shares something on disk with another file (a save file, a data file of
    the project) can fail only in parallel. Returns gdtest's outcome per test."""
    by_file: dict[str, list[str]] = collections.defaultdict(list)
    for t in tests:
        file, _, test = t.partition("::")
        by_file[file].append(test.rpartition(".")[2])
    out: dict = {}
    scratch.mkdir(parents=True, exist_ok=True)
    for i, (file, funcs) in enumerate(sorted(by_file.items())):
        target = project / migrated_prefix / file
        if not target.is_file():
            continue
        names = "|".join(re.escape(f) for f in sorted(set(funcs)))
        cmd = [gdtest_bin, str(target), "--project-path", str(project), "--harness", harness,
               "--reporter", "junit", "-j", "1", "--retries", "0", "--filter", rf" :: (?:.*/)?(?:{names})\b"]
        if godot:
            cmd += ["--godot-exe", godot]
        xml = scratch / f"alone_{i}.xml"
        with xml.open("w", encoding="utf-8") as fh:
            subprocess.run(cmd, stdout=fh, stderr=subprocess.DEVNULL, timeout=900)
        out.update(read_gdtest_junit(xml, migrated_prefix))
    return out


def set_aside_parallel_only(result: dict, alone: dict[str, tuple[str, str]]) -> None:
    """New regressions that pass when run alone fail only beside other files:
    they move from `new_regressions` to `parallel_only`, which does not fail the job."""
    cmp_ = result["comparison"]
    parallel = [t for t in cmp_["new_regressions"] if alone.get(t, ("",))[0] == "pass"]
    for t in parallel:
        result["tests"][t]["parallel_only"] = True
    cmp_["new_regressions"] = [t for t in cmp_["new_regressions"] if t not in parallel]
    cmp_["parallel_only"] = parallel


def compare(current: dict, base: dict) -> dict:
    old = {t: b for b, ids in base.get("buckets", {}).items() for t in ids}
    cur = {t: r["bucket"] for t, r in current["tests"].items()}
    return {
        "baseline_version": base.get("version"),
        "new_regressions": sorted(t for t, b in cur.items() if b == "regression" and old.get(t) != "regression"),
        "fixed": sorted(t for t, b in cur.items() if b == "pass" and old.get(t) == "regression"),
        "now_flagged": sorted(t for t, b in cur.items()
                              if old.get(t) == "pass" and b in ("flagged", "not_convertible")),
        "added_upstream": len(cur.keys() - old.keys()),
        "removed_upstream": len(old.keys() - cur.keys()),
    }


def baseline_entry(result: dict) -> dict:
    buckets = {b: sorted(t for t, r in result["tests"].items() if r["bucket"] == b) for b in BUCKETS}
    return {"version": result["version"], "gdtest_version": result["gdtest_version"],
            "counts": result["counts"], "buckets": buckets}


def write_baseline(path: Path, results: list[dict]) -> None:
    data = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}
    data.setdefault("frameworks", {})
    for r in results:
        data["frameworks"][r.get("name", r["framework"])] = baseline_entry(r)
    data["generated_at"] = max(r["generated_at"] for r in results)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")


# ── Report ────────────────────────────────────────────────────────────────────

def verdict(r: dict) -> list[str]:
    """The lines a reader needs first: did anything get worse, and is there
    anything to do."""
    name = {"gut": "GUT", "gdunit4": "gdUnit4"}[r["framework"]]
    cmp_ = r.get("comparison")
    lines = []
    if cmp_ is not None:
        new = len(cmp_["new_regressions"])
        if new:
            lines.append(f"**{new} new regression(s)** since the baseline: tests that passed or were not "
                         f"compared before, and now pass in {name} but not after migration. "
                         "They are listed under *Changes since baseline*: fix them, or refresh the baseline "
                         "if the change is expected.")
        else:
            lines.append("**No new regressions** since the baseline.")
        if cmp_.get("parallel_only"):
            lines.append(f"{len(cmp_['parallel_only'])} test(s) failed in this run but pass when run alone: "
                         "they likely share something on disk with another file that gdtest runs at the same "
                         "time. They do not fail the job. See *Changes since baseline*.")
        extra = []
        if cmp_["fixed"]:
            extra.append(f"{len(cmp_['fixed'])} regression(s) fixed")
        if cmp_["now_flagged"]:
            extra.append(f"{len(cmp_['now_flagged'])} passing test(s) now flagged or blocked by the migrator")
        if cmp_["baseline_version"] != r["version"]:
            extra.append(f"{r.get('name', name)} changed from `{cmp_['baseline_version']}` to `{r['version']}` "
                         f"({cmp_['added_upstream']} tests added, {cmp_['removed_upstream']} removed)")
        if extra:
            text = "; ".join(extra)
            lines.append(text[0].upper() + text[1:] + ": refresh the baseline once reviewed.")
    if r.get("upstream_cache_written"):
        lines.append(f"New {r.get('name', name)} version: the results of its original {name} run were saved to "
                     f"`{r['upstream_cache_written']}` (in this run's artifact). Commit that file so later runs "
                     "skip the original run.")
    if not lines:
        return []
    quoted = [q for line in lines for q in (">", "> " + line)][1:]
    return quoted + [""]


def _groups(rows: list[tuple[str, dict]], limit: int) -> list[str]:
    """`| tests | files | reason |` rows, most tests first."""
    tests = collections.Counter(_reason(row["detail"]) for _, row in rows)
    files: dict[str, set] = collections.defaultdict(set)
    for t, row in rows:
        files[_reason(row["detail"])].add(t.partition("::")[0])
    return [f"| {n} | {len(files[reason])} | {_md(reason)} |" for reason, n in tests.most_common(limit)]


def render_markdown(r: dict, limit: int = 40) -> str:
    c = r["counts"]
    name = {"gut": "GUT", "gdunit4": "gdUnit4"}[r["framework"]]
    regs = [(t, row) for t, row in r["tests"].items() if row["bucket"] == "regression"]
    unloaded = [(t, row) for t, row in regs if row.get("cause") == "load"]
    if r.get("name", r["framework"]) == r["framework"]:
        title = f"{name} `{r['version']}`: migrated suite vs original"
        about = (f"Each test {name} ran on its own suite, after `gdtest migrate {r['framework']}` and a run with "
                 f"gdtest. {name}'s suite tests {name} itself, so it calls parts of its API that game tests rarely "
                 "use: the absolute numbers say less than the changes since the baseline.")
    else:
        title = f"{r['name']} `{r['version']}` ({name} tests): migrated suite vs original"
        about = (f"Each test {name} ran in the {r['name']} project, after `gdtest migrate {r['framework']}` "
                 "and a run with gdtest.")
    out = [f"## {title}", "", *verdict(r),
           f"gdtest {r['gdtest_version']}, generated {r['generated_at']}. {about}", "",
           "| Bucket | Tests | Meaning |", "| --- | ---: | --- |",
           f"| Migrated and pass | {c['pass']} | no migrator warning, passes in gdtest |",
           f"| **Behaviour regressions** | {c['regression']} | no migrator warning, passes in {name}, fails or does not "
           f"run in gdtest ({len(unloaded)} in files that do not load) |",
           f"| Flagged | {c['flagged']} | migrator asked for a manual follow-up ({c['flagged_but_passes']} pass anyway) |",
           f"| Not convertible | {c['not_convertible']} | blocked pattern, or file not migrated |",
           f"| Not passing in {name} | {c['baseline_not_passing']} | failed, skipped or pending upstream: not compared |",
           f"| Total | {c['total']} | |", "",
           f"Of the tests migrated without a warning, {c['pass_pct']}% behave the same.", ""]
    m = r["migration"]
    out.append(f"Migrator: {m['discovered_files']} files ({m['candidate_files']} clean, "
               f"{m['incomplete_files']} with follow-ups), {m['blocked_patterns']} blocked patterns, "
               f"{m['manual_followups']} manual follow-ups.")
    cmp_ = r.get("comparison")
    if cmp_:
        out += ["", f"### Changes since baseline (`{cmp_['baseline_version']}`)", "",
                f"- **New regressions**: {len(cmp_['new_regressions'])}",
                f"- Fixed (regression → pass): {len(cmp_['fixed'])}",
                f"- Passing before, flagged or blocked now: {len(cmp_['now_flagged'])}",
                f"- Tests added upstream: {cmp_['added_upstream']}, removed: {cmp_['removed_upstream']}"]
        if cmp_.get("parallel_only"):
            out.append(f"- Failed beside other files, pass alone (not counted as new): {len(cmp_['parallel_only'])}")
        for label, key in [("New regressions", "new_regressions"), ("Fixed", "fixed"),
                           ("Now flagged", "now_flagged"), ("Pass alone, fail in parallel", "parallel_only")]:
            items = cmp_.get(key, [])
            if items:
                out += ["", f"<details><summary>{label} ({len(items)})</summary>", ""]
                out += [f"- `{t}`: {r['tests'][t].get('detail', r['tests'][t]['bucket'])}" for t in items[:200]]
                out += ["", "</details>"]
    if unloaded:
        out += ["", "### Regressions in files that do not load",
                "", "The migrated file still calls something gdtest does not have, and the migrator did not "
                "warn about it. One line usually fails a whole file.", "",
                "| Tests | Files | Reason |", "| ---: | ---: | --- |", *_groups(unloaded, limit)]
    ran = [(t, row) for t, row in regs if row.get("cause") != "load"]
    if ran:
        out += ["", "### Regressions in tests that run and fail", "",
                "| Tests | Files | Reason |", "| ---: | ---: | --- |", *_groups(ran, limit)]
    if regs:
        per_file = collections.Counter(t.partition("::")[0] for t, _ in regs)
        out += ["", "### Regressions by file", "", "| Tests | File |", "| ---: | --- |"]
        out += [f"| {n} | `{f}` |" for f, n in per_file.most_common(limit)]
    issues = collections.Counter(i for row in r["tests"].values()
                                 if row["bucket"] in ("flagged", "not_convertible") for i in row.get("issues", []))
    unmigrated = sum(1 for row in r["tests"].values() if row.get("detail") == "file not migrated")
    if issues or unmigrated:
        out += ["", "### Why tests are flagged or not convertible", "", "| Tests | Migrator issue |", "| ---: | --- |"]
        if unmigrated:
            out.append(f"| {unmigrated} | file not migrated (not recognised as a {name} test file) |")
        out += [f"| {n} | {_md(i)} |" for i, n in issues.most_common(limit)]
    return "\n".join(out) + "\n"


def _reason(detail: str) -> str:
    """Group failure messages: drop line numbers, paths and quoted values."""
    d = re.sub(r"res://\S+", "<path>", detail)
    d = re.sub(r"^parse error line \d+: ", "parse error: ", d)
    d = re.sub(r"(?<![\w.])\d+(\.\d+)?\b", "N", d)  # not the 4 in GdUnit4Chain
    return d[:160]


def annotate(level: str, message: str) -> None:
    """A GitHub Actions annotation, shown on the run page; plain stderr elsewhere."""
    prefix = f"::{level}::" if os.environ.get("GITHUB_ACTIONS") else f"migration_e2e: {level}: "
    print(prefix + message, file=sys.stderr)


def _md(text: str) -> str:
    return text.replace("|", "\\|").replace("\n", " ")


# ── CLI ───────────────────────────────────────────────────────────────────────

def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    f = sub.add_parser("fetch", help="clone an upstream release tag")
    f.add_argument("--framework", choices=["gut", "gdunit4"], required=True)
    f.add_argument("--ref", help="tag (default: latest release)")
    f.add_argument("--cache", type=Path, required=True)

    c = sub.add_parser("compare", help="classify a migrated run and compare with the baseline")
    c.add_argument("--framework", choices=["gut", "gdunit4"], required=True)
    c.add_argument("--name", help="what the suite is, for the baseline and the results cache: the framework "
                                  "(its own suite, the default) or a project that uses it")
    c.add_argument("--version", required=True, help="upstream tag or commit the suite came from")
    c.add_argument("--project", type=Path, required=True, help="the upstream checkout")
    c.add_argument("--results", type=Path, required=True, help="eval script RESULTS_DIR")
    c.add_argument("--migrated-dir", default="gdtest_migrated", help="MIGRATED_DIR, relative to --project")
    c.add_argument("--gdtest-bin", default="gdtest")
    c.add_argument("--godot-exe", help="explain files that fail to load with `godot --check-only`")
    c.add_argument("--baseline", type=Path, help="committed baseline to compare with")
    c.add_argument("--fail-on-new-regressions", action="store_true")
    c.add_argument("--harness", default="addons/gdtest/gdtest_worker.gd",
                   help="gdtest worker, relative to --project, to re-run new regressions alone")
    c.add_argument("--no-rerun-alone", action="store_true",
                   help="do not re-run new regressions with one worker before reporting them")
    c.add_argument("--write-baseline", type=Path, help="store this result as the framework's baseline")
    c.add_argument("--upstream-dir", type=Path, default=Path(__file__).parent / "coverage" / "upstream",
                   help="results of the original framework's own run, one file per upstream version: "
                        "read when the run was skipped (SKIP_ORIGINAL=1), written when it was not")
    c.add_argument("--json", type=Path)
    c.add_argument("--markdown", type=Path)

    b = sub.add_parser("baseline", help="merge compare --json outputs into a baseline file")
    b.add_argument("results", type=Path, nargs="+")
    b.add_argument("--out", type=Path, required=True)

    args = ap.parse_args()

    if args.cmd == "fetch":
        args.cache.mkdir(parents=True, exist_ok=True)
        root, version = fetch(args.framework, args.ref, args.cache)
        print(f"dir={root}")
        print(f"version={version}")
        return

    if args.cmd == "baseline":
        # An artifact also holds a new version's results cache: not a compare result.
        results = [json.loads(p.read_text(encoding="utf-8")) for p in args.results]
        write_baseline(args.out, [r for r in results if "tests" in r])
        return

    project = args.project.resolve()
    name = args.name or args.framework
    report = args.results / f"{args.framework}_migration_report.json"
    if not report.is_file():
        sys.exit(f"migration_e2e: missing {report}")
    cache = upstream_cache(args.upstream_dir, name, args.version)
    written = None
    if original_junit(args.framework, args.results).is_file():
        original = read_original(args.framework, project, args.results)
        if original and not cache.is_file():
            write_upstream_cache(cache, args.framework, args.version, original)
            written = cache
            annotate("warning", f"new {name} version {args.version}: commit {cache.name} "
                                f"(in the run's artifact) to benchmarks/coverage/upstream/ so later runs "
                                f"skip the original suite")
    elif cache.is_file():
        original = json.loads(cache.read_text(encoding="utf-8"))["outcomes"]
    else:
        sys.exit(f"migration_e2e: no {original_junit(args.framework, args.results).name} "
                 f"in {args.results} and no cached {cache}")
    result = classify(args.framework, project, args.results, args.migrated_dir, original, args.godot_exe)
    if result["counts"]["total"] == 0:
        sys.exit("migration_e2e: the original run reported no tests")
    try:
        ver = subprocess.run([args.gdtest_bin, "--version"], capture_output=True, text=True).stdout.split()
    except OSError:
        ver = []
    result.update({
        "name": name,
        "version": args.version,
        "gdtest_version": ver[-1] if ver else "unknown",
        "generated_at": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC"),
    })
    if written:
        result["upstream_cache_written"] = f"benchmarks/coverage/upstream/{written.name}"
    status = 0
    if args.baseline and args.baseline.is_file():
        base = json.loads(args.baseline.read_text(encoding="utf-8")).get("frameworks", {}).get(name)
        if base:
            result["comparison"] = compare(result, base)
            new = result["comparison"]["new_regressions"]
            if new and not args.no_rerun_alone:
                alone = rerun_alone(new, project, args.migrated_dir, args.gdtest_bin, args.godot_exe,
                                    args.harness, args.results / "rerun_alone")
                set_aside_parallel_only(result, alone)
                if result["comparison"]["parallel_only"]:
                    annotate("warning", f"{name}: {len(result['comparison']['parallel_only'])} test(s) fail "
                                        "only in parallel and pass alone: "
                                        + ", ".join(result["comparison"]["parallel_only"][:5]))
            if args.fail_on_new_regressions and result["comparison"]["new_regressions"]:
                status = 2
    md = render_markdown(result)
    if args.json:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(result, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    if args.markdown:
        args.markdown.parent.mkdir(parents=True, exist_ok=True)
        args.markdown.write_text(md, encoding="utf-8", newline="\n")
    else:
        sys.stdout.write(md)
    if args.write_baseline:
        write_baseline(args.write_baseline, [result])
    if status:
        annotate("error", f"{len(result['comparison']['new_regressions'])} new behaviour regression(s) "
                          f"in {name} since the baseline: see the run summary")
    elif result.get("comparison") and (result["comparison"]["fixed"] or result["comparison"]["now_flagged"]):
        annotate("notice", f"{name}: {len(result['comparison']['fixed'])} regression(s) fixed, "
                           f"{len(result['comparison']['now_flagged'])} passing test(s) now flagged: "
                           "refresh the baseline once reviewed")
    sys.exit(status)


if __name__ == "__main__":
    main()
