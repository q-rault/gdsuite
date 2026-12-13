#!/usr/bin/env python3
"""benchmarks/api_coverage.py — how much of GUT's and gdUnit4's public API gdtest's migration handles.

Nothing here is a hand-written list of "supported" functions. The script:

1. reads the public API straight from the GUT / gdUnit4 sources (a local checkout,
   or a release tag fetched with git),
2. writes one probe call per upstream function into a throwaway test file,
3. runs the real migrator (`gdtest migrate gut|gdunit4`) on it and reads its JSON report,
4. checks whether the name the migrated line calls exists in gdtest's runtime
   (addons/gdtest/*.gd).

Each upstream function lands in one bucket:

    native     left as is by the migrator, and gdtest has a function with that name
    rewritten  the migrator renamed the call, and gdtest has the new name
    flagged    the migrator reports it as blocked or needing a manual follow-up
    gap        left as is, and gdtest has no such function: the migrated file looks
               clean but fails when Godot loads it. These are the ones to fix.
    hook       a lifecycle hook (empty body upstream); "supported" when the gdtest
               worker calls a hook with that name

Limits: the check is by name. It does not compare signatures or behaviour, so
"native" means "the call resolves", not "it behaves exactly like upstream".
Probes pass placeholder arguments (one per required parameter), so a rewrite
that only fires for specific arguments, like `wait_idle_frames(1)`, may show
as "flagged" here.

Usage:
    # Fetch the latest release tags and print a report
    python3 benchmarks/api_coverage.py --fetch

    # Pin versions, write JSON + Markdown, compare with the committed baseline
    python3 benchmarks/api_coverage.py --fetch --gut-ref v9.7.1 --gdunit4-ref v6.2.3 \\
        --json out.json --markdown out.md --baseline benchmarks/coverage/baseline.json

    # Use the addon versions your game ships, and weight by what its tests actually call
    python3 benchmarks/api_coverage.py --gut-src ~/game --usage-from ~/game

Exit codes: 0 ok, 1 usage/setup error, 2 `--fail-on-new-gaps` and the baseline
comparison found gaps that were not there before.
"""

from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import asdict, dataclass, field
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
GDTEST_ROOT = SCRIPT_DIR.parent
ADDON = GDTEST_ROOT / "addons" / "gdtest"

REPOS = {
    "gut": "https://github.com/bitwes/Gut.git",
    "gdunit4": "https://github.com/MikeSchulze/gdUnit4.git",
}

# ── GDScript parsing ──────────────────────────────────────────────────────────

_FUNC_RE = re.compile(
    r"^(?P<indent>[ \t]*)(?:@abstract\s+)?(?:static\s+)?func\s+(?P<name>[A-Za-z_][A-Za-z0-9_]*)\s*\(",
    re.MULTILINE,
)


@dataclass
class Func:
    name: str
    required: int
    deprecated: bool
    hook: bool


def _split_params(params: str) -> list[str]:
    out, depth, cur = [], 0, ""
    for ch in params:
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
        if ch == "," and depth == 0:
            out.append(cur)
            cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur)
    return [p.strip() for p in out if p.strip()]


def parse_funcs(text: str, indent: str = "") -> list[Func]:
    """Public funcs declared at `indent` (\"\" = top level of the script)."""
    lines = text.splitlines()
    starts = {}
    pos = 0
    for i, ln in enumerate(lines):
        starts[pos] = i
        pos += len(ln) + 1
    funcs: list[Func] = []
    for m in _FUNC_RE.finditer(text):
        if m.group("indent") != indent or m.group("name").startswith("_"):
            continue
        # Parameter list may span lines: scan to the matching paren.
        i, depth = m.end(), 1
        while i < len(text) and depth:
            depth += {"(": 1, ")": -1}.get(text[i], 0)
            i += 1
        params = _split_params(text[m.end(): i - 1])
        required = sum(1 for p in params if "=" not in p and not p.startswith("..."))
        line_no = starts.get(m.start(), text.count("\n", 0, m.start()))
        # Doc comments right above, and the body right below.
        above = []
        j = line_no - 1
        while j >= 0 and lines[j].strip().startswith("#"):
            above.append(lines[j])
            j -= 1
        body = []
        k = text.count("\n", 0, i) + 1
        while k < len(lines) and (not lines[k].strip() or lines[k].startswith(indent + "\t") or lines[k].startswith(indent + "    ")):
            if lines[k].strip() and not lines[k].strip().startswith("#"):
                body.append(lines[k].strip())
            k += 1
        deprecated = any("deprecated" in a.lower() for a in above) or any(
            "deprecated" in b.lower() for b in body[:3]
        )
        hook = body == ["pass"] or (not body and "@abstract" not in text[m.start():m.end()])
        funcs.append(Func(m.group("name"), required, deprecated, hook))
    # Keep the first declaration of each name.
    seen, uniq = set(), []
    for f in funcs:
        if f.name not in seen:
            seen.add(f.name)
            uniq.append(f)
    return uniq


def parse_inner_class(text: str, class_name: str) -> list[Func]:
    m = re.search(rf"^class\s+{class_name}\b[^\n]*:\s*$", text, re.MULTILINE)
    if not m:
        return []
    block = []
    for ln in text[m.end() + 1:].splitlines():
        if ln.strip() and not ln[0].isspace():
            break
        block.append(ln)
    return parse_funcs("\n".join(block), indent="\t")


def names(path: Path, inner: str | None = None) -> set[str]:
    text = path.read_text(encoding="utf-8", errors="replace")
    funcs = parse_inner_class(text, inner) if inner else parse_funcs(text)
    return {f.name for f in funcs}


# ── What gdtest provides (read from the addon, not hard-coded) ────────────────

def gdtest_surfaces() -> dict[str, set[str]]:
    gd_test = names(ADDON / "gd_test.gd")
    gdt = ADDON / "gdt.gd"
    worker = (ADDON / "gdtest_worker.gd").read_text(encoding="utf-8")
    return {
        "GdTest": gd_test,
        # GdTestCompatGdUnit is a Node, like GdUnitTestSuite: add_child() comes from Node.
        "GdTestCompatGdUnit": names(ADDON / "gdunit4_compat.gd") | {"add_child"},
        # What assert_signal(obj), assert_error(fn), assert_failure(fn) and scene_runner(...) return in a migrated gdUnit4 suite.
        "CompatSignalAssert": names(ADDON / "gdunit4_compat.gd", "CompatSignalAssert"),
        "CompatSceneRunner": names(ADDON / "gdunit4_compat.gd", "CompatSceneRunner"),
        "CompatErrorAssert": names(ADDON / "gdunit4_compat.gd", "CompatErrorAssert"),
        "CompatFailureAssert": names(ADDON / "gdunit4_compat.gd", "CompatFailureAssert"),
        "Gdunit4Chain": names(ADDON / "gdunit4_chain.gd"),
        "GdtSignalAssert": names(gdt, "GdtSignalAssert"),
        "GdtFileAssert": names(gdt, "GdtFileAssert"),
        "SceneRunner": names(ADDON / "scene_runner.gd"),
        # Hooks the worker calls by name: `has_method("before_each")` and friends.
        "hooks": set(re.findall(r'"([a-z_]+)"', worker)),
    }


# ── Upstream surfaces ─────────────────────────────────────────────────────────

@dataclass
class Surface:
    framework: str          # gut | gdunit4
    name: str               # label in the report
    source: Path            # upstream file
    probe: str              # format string for the probe call, {call} = name(args)
    receiver: str           # key in gdtest_surfaces()
    funcs: list[Func] = field(default_factory=list)


# Which gdtest object answers each gdUnit4 fluent asserter. The compat layer returns
# the generic chain for every typed asserter except these (see gdunit4_compat.gd).
_GDUNIT4_ASSERT_RECEIVER = {
    "GdUnitSignalAssert": "CompatSignalAssert",
    "GdUnitGodotErrorAssert": "CompatErrorAssert",
    "GdUnitFailureAssert": "CompatFailureAssert",
    "GdUnitFileAssert": "GdtFileAssert",
}


def upstream_surfaces(gut_root: Path | None, gdunit4_root: Path | None) -> list[Surface]:
    out: list[Surface] = []
    if gut_root:
        test_gd = gut_root / "addons" / "gut" / "test.gd"
        if not test_gd.is_file():
            sys.exit(f"api_coverage: {test_gd} not found (expected a GUT checkout or a project with addons/gut)")
        out.append(Surface("gut", "GutTest", test_gd, "\t{call}", "GdTest"))
    if gdunit4_root:
        src = gdunit4_root / "addons" / "gdUnit4" / "src"
        suite = src / "GdUnitTestSuite.gd"
        if not suite.is_file():
            sys.exit(f"api_coverage: {suite} not found (expected a gdUnit4 checkout or a project with addons/gdUnit4)")
        out.append(Surface("gdunit4", "GdUnitTestSuite", suite, "\t{call}", "GdTestCompatGdUnit"))
        for f in sorted(src.glob("GdUnit*Assert.gd")):
            if f.stem == "GdUnitAssert":
                continue  # abstract base: its methods are re-declared on every typed asserter
            receiver = _GDUNIT4_ASSERT_RECEIVER.get(f.stem, "Gdunit4Chain")
            out.append(Surface("gdunit4", f.stem, f, "\tassert_that(null).{call}", receiver))
        runner = src / "GdUnitSceneRunner.gd"
        if runner.is_file():
            out.append(Surface("gdunit4", "GdUnitSceneRunner", runner, "\trunner.{call}", "CompatSceneRunner"))
    for s in out:
        s.funcs = parse_funcs(s.source.read_text(encoding="utf-8", errors="replace"))
    return out


# ── Fetching upstream ─────────────────────────────────────────────────────────

def latest_tag(url: str) -> str:
    out = subprocess.check_output(["git", "ls-remote", "--tags", "--refs", url], text=True)
    tags = [ln.split("refs/tags/")[1] for ln in out.splitlines() if "refs/tags/" in ln]
    stable = [t for t in tags if re.fullmatch(r"v?\d+(\.\d+)*", t)]

    def key(t: str) -> tuple:
        return tuple(int(x) for x in t.lstrip("v").split("."))

    if not stable:
        sys.exit(f"api_coverage: no release tags found at {url}")
    return max(stable, key=key)


def fetch(framework: str, ref: str | None, cache: Path) -> tuple[Path, str]:
    url = REPOS[framework]
    ref = ref or latest_tag(url)
    dest = cache / f"{framework}-{ref}"
    if not dest.exists():
        print(f"  fetching {framework} {ref} ...", file=sys.stderr)
        subprocess.check_call(
            ["git", "-c", "advice.detachedHead=false", "clone", "-q", "--depth", "1", "--branch", ref, url, str(dest)],
            stdout=subprocess.DEVNULL,
        )
    return dest, ref


def local_version(root: Path, framework: str) -> str:
    cfg = root / "addons" / ("gut" if framework == "gut" else "gdUnit4") / "plugin.cfg"
    if cfg.is_file():
        m = re.search(r'^version\s*=\s*"([^"]+)"', cfg.read_text(encoding="utf-8"), re.MULTILINE)
        if m:
            return m.group(1)
    return "unknown"


# ── Probing the migrator ──────────────────────────────────────────────────────

_CALL_RE = re.compile(r"([A-Za-z_][A-Za-z0-9_]*)\s*\(")


def probe(framework: str, surfaces: list[Surface], gdtest_bin: str, gdtest: dict[str, set[str]]) -> list[dict]:
    base = "extends GutTest" if framework == "gut" else "extends GdUnitTestSuite"
    lines = [base, "", "func test_probe():"]
    index: list[tuple[Surface, Func, int]] = []
    for s in surfaces:
        for f in s.funcs:
            if f.hook:
                continue
            args = ", ".join(["1"] * f.required)
            lines.append(s.probe.format(call=f"{f.name}({args})") + f"  # probe:{len(index)}")
            index.append((s, f, len(lines)))  # 1-based line number

    with tempfile.TemporaryDirectory(prefix="gdtest-api-cov-") as tmp:
        proj = Path(tmp)
        (proj / "project.godot").write_text("config_version=5\n", encoding="utf-8")
        (proj / "test_probe.gd").write_text("\n".join(lines) + "\n", encoding="utf-8")
        out_dir = proj / "out"
        res = subprocess.run(
            [gdtest_bin, "migrate", framework, "test_probe.gd", "--project-path", str(proj), "--out", str(out_dir)],
            capture_output=True, text=True,
        )
        if res.returncode != 0:
            sys.exit(f"api_coverage: gdtest migrate {framework} failed:\n{res.stderr}")
        report = json.loads((out_dir / f"{framework}_migration_report.json").read_text(encoding="utf-8"))
        migrated = (out_dir / "test_probe.gd").read_text(encoding="utf-8").splitlines()

    file_rep = report["files"][0]
    rewritten = {a["line"]: a for a in file_rep["rewritten"]}
    issues = {i["line"]: ("blocked", i) for i in file_rep["blocked"]}
    issues.update({i["line"]: ("manual", i) for i in file_rep["manual_followups"] if i["line"] not in issues})
    migrated_by_probe = {}
    for ln in migrated:
        m = re.search(r"# probe:(\d+)\s*$", ln)
        if m:
            migrated_by_probe[int(m.group(1))] = ln

    rows = []
    for pid, (s, f, line_no) in enumerate(index):
        receiver = gdtest[s.receiver]
        out_line = migrated_by_probe.get(pid, "")
        calls = [c for c in _CALL_RE.findall(out_line.split("#")[0]) if c not in ("assert_that",)]
        if s.probe.lstrip().startswith("runner."):
            calls = calls[-1:]
        called = calls[-1] if calls else f.name
        row = {"framework": framework, "surface": s.name, "name": f.name, "deprecated": f.deprecated}
        if line_no in issues:
            kind, issue = issues[line_no]
            row.update(status="flagged", detail=f"{kind}: {issue['message']}")
        elif line_no in rewritten and not calls:
            # The call was replaced by a plain statement (e.g. pass_test(...) -> pass).
            row.update(status="rewritten", detail=f"-> {rewritten[line_no]['replacement']}")
        elif line_no in rewritten:
            ok = called in receiver
            row.update(status="rewritten" if ok else "gap",
                       detail=f"-> {called}" + ("" if ok else " (target missing in gdtest)"))
        elif f.name in receiver:
            row.update(status="native", detail="")
        else:
            row.update(status="gap", detail=f"no `{f.name}` on {s.receiver}; migration report does not mention it")
        rows.append(row)

    for s in surfaces:
        for f in s.funcs:
            if f.hook:
                ok = f.name in gdtest["hooks"]
                rows.append({"framework": framework, "surface": s.name, "name": f.name,
                             "deprecated": f.deprecated, "status": "hook" if ok else "gap",
                             "detail": "worker calls it" if ok else "lifecycle hook the gdtest worker never calls"})
    return rows


# ── Reporting ─────────────────────────────────────────────────────────────────

STATUSES = ["native", "rewritten", "hook", "flagged", "gap"]


def summarize(rows: list[dict]) -> dict:
    live = [r for r in rows if not r["deprecated"]]
    counts = {s: sum(1 for r in live if r["status"] == s) for s in STATUSES}
    total = len(live)
    works = counts["native"] + counts["rewritten"] + counts["hook"]
    return {
        "total": total,
        "deprecated_excluded": len(rows) - total,
        **counts,
        "works_pct": round(100 * works / total, 1) if total else 0.0,
        "reported_pct": round(100 * (works + counts["flagged"]) / total, 1) if total else 0.0,
    }


def usage(rows: list[dict], project: Path, framework: str) -> dict:
    """Weight the buckets by how often a real test suite calls each upstream function."""
    marker = re.compile(r"^\s*extends\s+(GutTest\b|['\"]res://addons/gut/test\.gd)" if framework == "gut"
                        else r"^\s*extends\s+GdUnitTestSuite\b", re.MULTILINE)
    texts = []
    for f in project.rglob("*.gd"):
        if "addons" in f.parts or ".gdtest_rewrite" in f.parts:
            continue
        text = f.read_text(encoding="utf-8", errors="replace")
        if marker.search(text):
            texts.append(re.sub(r"#.*", "", text))
    calls: dict[str, int] = {}
    by_status = {s: 0 for s in STATUSES}
    top_gaps: dict[str, int] = {}
    seen = set()
    for r in rows:
        if r["name"] in seen:  # same name on several surfaces: count the call once, first surface wins
            continue
        seen.add(r["name"])
        name = re.escape(r["name"])
        n = sum(len(re.findall(rf"(?<![A-Za-z0-9_]){name}\s*\(", t)) for t in texts)
        if r["status"] != "hook":  # a hook counts when a test defines it; anything else only when called
            n -= sum(len(re.findall(rf"\bfunc\s+{name}\s*\(", t)) for t in texts)
        if n:
            calls[r["name"]] = n
            by_status[r["status"]] += n
            if r["status"] in ("gap", "flagged"):
                top_gaps[f"{r['name']} ({r['status']})"] = n
    total = sum(by_status.values())
    works = by_status["native"] + by_status["rewritten"] + by_status["hook"]
    return {
        "project": str(project),
        "test_files": len(texts),
        "calls": total,
        **{f"calls_{k}": v for k, v in by_status.items()},
        "works_pct": round(100 * works / total, 1) if total else 0.0,
        "top_unhandled": dict(sorted(top_gaps.items(), key=lambda kv: -kv[1])[:15]),
    }


def compare(current: dict, baseline: dict) -> dict:
    def keyed(payload):
        return {(r["framework"], r["surface"], r["name"]): r for r in payload["rows"]}

    cur, old = keyed(current), keyed(baseline)
    return {
        "added_upstream": sorted("/".join(k) for k in cur.keys() - old.keys()),
        "removed_upstream": sorted("/".join(k) for k in old.keys() - cur.keys()),
        "status_changes": sorted(
            f"{'/'.join(k)}: {old[k]['status']} -> {cur[k]['status']}"
            for k in cur.keys() & old.keys() if cur[k]["status"] != old[k]["status"]
        ),
        "new_gaps": sorted(
            "/".join(k) for k, r in cur.items()
            if r["status"] == "gap" and not r["deprecated"] and old.get(k, {}).get("status") != "gap"
        ),
        "baseline_versions": baseline.get("versions", {}),
    }


def render_markdown(payload: dict) -> str:
    out = ["# GUT / gdUnit4 API coverage of gdtest migration", ""]
    out.append(f"Generated {payload['generated_at']} with gdtest {payload['gdtest_version']}.")
    out.append("")
    out.append("Upstream versions: " + ", ".join(f"{k} `{v}`" for k, v in payload["versions"].items()))
    out.append("")
    out.append("Deprecated upstream functions are listed but left out of the percentages. "
               "\"Works\" = native + rewritten + supported hooks. \"Reported\" adds the ones the migrator "
               "flags for manual work. Gaps are calls the migrator leaves untouched that gdtest cannot resolve. "
               "Checks are by name only: same name does not guarantee same behaviour.")
    out.append("")
    out.append("| Framework | Surface | Functions | Native | Rewritten | Hooks | Flagged | Gaps | Works | Reported |")
    out.append("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for key, s in payload["summary"].items():
        fw, _, surf = key.partition("/")
        out.append(f"| {fw} | {surf or '**all**'} | {s['total']} | {s['native']} | {s['rewritten']} | {s['hook']} "
                   f"| {s['flagged']} | {s['gap']} | {s['works_pct']}% | {s['reported_pct']}% |")
    for fw, u in payload.get("usage", {}).items():
        out += ["", f"## {fw} usage in `{u['project']}`", "",
                f"{u['test_files']} test files, {u['calls']} calls to {fw} API functions. "
                f"{u['works_pct']}% of those calls migrate to something gdtest can run "
                f"({u['calls_native']} native, {u['calls_rewritten']} rewritten, {u['calls_hook']} hooks); "
                f"{u['calls_flagged']} are flagged for manual work and {u['calls_gap']} are silent gaps.", ""]
        if u["top_unhandled"]:
            out.append("Most-called functions that do not migrate cleanly: "
                       + ", ".join(f"`{k}` ×{v}" for k, v in u["top_unhandled"].items()))
    if payload.get("comparison"):
        c = payload["comparison"]
        out += ["", "## Changes since baseline", "",
                "Baseline versions: " + ", ".join(f"{k} `{v}`" for k, v in c["baseline_versions"].items()), ""]
        for label, key in [("New gaps", "new_gaps"), ("New upstream functions", "added_upstream"),
                           ("Removed upstream functions", "removed_upstream"), ("Status changes", "status_changes")]:
            items = c[key]
            out.append(f"- **{label}** ({len(items)})" + (": " + ", ".join(f"`{i}`" for i in items[:40]) if items else ""))
            if len(items) > 40:
                out.append(f"  - … and {len(items) - 40} more")
    out += ["", "## Gaps", "", "| Framework | Surface | Function | Detail |", "| --- | --- | --- | --- |"]
    for r in payload["rows"]:
        if r["status"] == "gap" and not r["deprecated"]:
            out.append(f"| {r['framework']} | {r['surface']} | `{r['name']}` | {r['detail']} |")
    out += ["", "## Flagged for manual migration", "", "| Framework | Surface | Function | Detail |", "| --- | --- | --- | --- |"]
    for r in payload["rows"]:
        if r["status"] == "flagged" and not r["deprecated"]:
            out.append(f"| {r['framework']} | {r['surface']} | `{r['name']}` | {r['detail']} |")
    return "\n".join(out) + "\n"


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fetch", action="store_true", help="clone upstream release tags (latest unless --*-ref)")
    ap.add_argument("--gut-ref", help="GUT tag to fetch, e.g. v9.7.1")
    ap.add_argument("--gdunit4-ref", help="gdUnit4 tag to fetch, e.g. v6.2.3")
    ap.add_argument("--gut-src", type=Path, help="GUT checkout or project containing addons/gut")
    ap.add_argument("--gdunit4-src", type=Path, help="gdUnit4 checkout or project containing addons/gdUnit4")
    ap.add_argument("--framework", choices=["gut", "gdunit4", "all"], default="all")
    ap.add_argument("--cache", type=Path, default=Path(tempfile.gettempdir()) / "gdtest-upstream",
                    help="where --fetch keeps clones")
    ap.add_argument("--gdtest-bin", default=os.environ.get("GDTEST_BIN", str(GDTEST_ROOT.parents[1] / "target" / "release" / "gdtest")))
    ap.add_argument("--usage-from", type=Path, metavar="PROJECT",
                    help="also weight results by how often this project's GUT/gdUnit4 tests call each function")
    ap.add_argument("--json", type=Path, help="write the full result as JSON")
    ap.add_argument("--markdown", type=Path, help="write the Markdown report here (default: stdout)")
    ap.add_argument("--baseline", type=Path, help="previous --json output to compare against")
    ap.add_argument("--fail-on-new-gaps", action="store_true", help="exit 2 if gaps appeared since --baseline")
    args = ap.parse_args()

    if not shutil.which(args.gdtest_bin) and not Path(args.gdtest_bin).is_file():
        sys.exit(f"api_coverage: gdtest binary not found at {args.gdtest_bin} (cargo build -p gdtest --release or set GDTEST_BIN)")

    want = ["gut", "gdunit4"] if args.framework == "all" else [args.framework]
    roots: dict[str, Path] = {}
    versions: dict[str, str] = {}
    for fw in want:
        src = args.gut_src if fw == "gut" else args.gdunit4_src
        if src:
            roots[fw], versions[fw] = src.expanduser().resolve(), local_version(src.expanduser(), fw)
        elif args.fetch:
            args.cache.mkdir(parents=True, exist_ok=True)
            roots[fw], versions[fw] = fetch(fw, args.gut_ref if fw == "gut" else args.gdunit4_ref, args.cache)
    if not roots:
        sys.exit("api_coverage: pass --fetch, --gut-src or --gdunit4-src")

    surfaces = upstream_surfaces(roots.get("gut"), roots.get("gdunit4"))
    gdtest = gdtest_surfaces()
    rows: list[dict] = []
    for fw in roots:
        rows += probe(fw, [s for s in surfaces if s.framework == fw], args.gdtest_bin, gdtest)

    summary = {}
    for fw in roots:
        fw_rows = [r for r in rows if r["framework"] == fw]
        summary[fw] = summarize(fw_rows)
        for s in surfaces:
            if s.framework == fw:
                summary[f"{fw}/{s.name}"] = summarize([r for r in fw_rows if r["surface"] == s.name])

    ver = subprocess.run([args.gdtest_bin, "--version"], capture_output=True, text=True).stdout.split()
    payload = {
        "generated_at": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC"),
        "gdtest_version": ver[-1] if ver else "unknown",
        "versions": versions,
        "summary": summary,
        "rows": sorted(rows, key=lambda r: (r["framework"], r["surface"], r["name"])),
    }
    if args.usage_from:
        payload["usage"] = {fw: usage([r for r in rows if r["framework"] == fw], args.usage_from.expanduser(), fw)
                            for fw in roots}
    exit_code = 0
    if args.baseline and args.baseline.is_file():
        payload["comparison"] = compare(payload, json.loads(args.baseline.read_text(encoding="utf-8")))
        if args.fail_on_new_gaps and payload["comparison"]["new_gaps"]:
            exit_code = 2

    md = render_markdown(payload)
    if args.json:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    if args.markdown:
        args.markdown.parent.mkdir(parents=True, exist_ok=True)
        args.markdown.write_text(md, encoding="utf-8")
    else:
        sys.stdout.write(md)
    for fw in roots:
        s = summary[fw]
        print(f"COVERAGE: {fw} {versions[fw]} - {s['works_pct']}% works, {s['reported_pct']}% reported, "
              f"{s['gap']} silent gaps out of {s['total']} functions", file=sys.stderr)
    sys.exit(exit_code)


if __name__ == "__main__":
    main()
