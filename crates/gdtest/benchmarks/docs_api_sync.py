#!/usr/bin/env python3
"""benchmarks/docs_api_sync.py — are the API tables of the migration guides in
step with GUT, gdUnit4 and gdtest?

docs/migrate-from-gut.mdx and docs/migrate-from-gdunit4.mdx map each upstream
call to its gdtest equivalent. They are written by hand, so they drift: upstream
adds or removes functions, gdtest gains a helper, the migrator learns a rewrite.
This checks them against api_coverage.py's measure, which reads the upstream
sources and runs the real migrator on a probe call per function:

  missing    an upstream function that does not work unchanged after migration
             (rewritten, flagged or a silent gap) and that no table row mentions.
             Functions that work under the same name need no row.
  stale      a row names an upstream function that the upstream sources no
             longer have.
  says-works a row marks the call as supported (Direct, Same name…), but the
             migrator flags it or leaves a call gdtest does not have.
  says-gap   a row marks the call as missing (none, Gap, Workaround, Blocking),
             but it works unchanged after migration.
  no-gdtest  a gdtest function named in a row does not exist in addons/gdtest.

A row is read from its first column (the upstream call: every `name(` in it,
the last call of a chain being the one the row is about; `prefix_*` covers every
name with that prefix) and the rest of the row: status words in any cell, gdtest
calls in the code spans of the gdtest columns (not the Notes column). A row
whose other cells have neither, such as an effort table, only counts as
documentation. Probe limits that make a supported call look flagged are listed,
with the reason, in KNOWN_PROBE_LIMITS.

    python3 benchmarks/docs_api_sync.py --fetch                      # latest releases
    python3 benchmarks/docs_api_sync.py --gut-src ~/up/gut-v9.7.1 --gdunit4-src ~/up/gdunit4-v6.2.3

Exit codes: 0 in step, 1 setup error, 2 the tables need an update.
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import api_coverage  # noqa: E402

DOCS = {
    "gut": SCRIPT_DIR.parent / "docs" / "migrate-from-gut.mdx",
    "gdunit4": SCRIPT_DIR.parent / "docs" / "migrate-from-gdunit4.mdx",
}
NAME = {"gut": "GUT", "gdunit4": "gdUnit4"}
WORKS = {"native", "rewritten", "hook"}

# GDScript and Godot functions, and placeholder names, a row may use.
GODOT_GLOBALS = {
    "absf", "abs", "print", "typeof", "is_instance_valid", "range", "len", "str", "preload", "load",
    "has_method", "has_signal", "is_connected", "file_exists", "get_tree", "create_timer", "queue_free",
    "new", "test_x", "get_test_x_cases", "method",
}

# Calls api_coverage's probe (one call, placeholder arguments) reports as flagged
# although the migrator converts the form the row shows.
KNOWN_PROBE_LIMITS = {
    ("gut", "use_parameters"): "rewritten as the default of a test's parameter, the form the row shows",
}

_CODE_RE = re.compile(r"`([^`]+)`")
_CALL_RE = re.compile(r"(?:^|[^\w])(\.?)([A-Za-z_]\w*)\s*\(")
_GAP_WORDS = re.compile(r"\b(?:Gap|Workaround|Blocking)\b|^\s*none\b|^\s*recreate\b", re.IGNORECASE)
_WORKS_WORDS = re.compile(r"^\s*(?:Direct|Same names?|Same)\b")


@dataclass
class Row:
    line: int
    upstream: list[str]          # every upstream name in the first column (`x_*` for a prefix)
    subjects: list[str]          # the call each code span is about: the last of a chain
    status: str | None           # "works", "gap", "partial", or None
    gdtest_calls: list[tuple[str, str]] = field(default_factory=list)  # (receiver, name)


def row_status(cells: list[str]) -> str | None:
    """works / gap / partial from the status words of a row's cells; None when
    the row says nothing about support (an effort table, say)."""
    if any(c.strip().startswith("Partial") for c in cells):
        return "partial"
    if any(_GAP_WORDS.search(c) for c in cells):
        return "gap"
    if any(_WORKS_WORDS.match(c) for c in cells):
        return "works"
    # Otherwise a row that names a gdtest call says that call stands in for the upstream one.
    return "works" if any(_CODE_RE.search(c) for c in cells) else None


def upstream_calls(code: str) -> list[tuple[str, bool]]:
    """(name, chained) for each call in an upstream code span. `@Annotation(`
    and calls on another object (`gut.p(`, `get_tree().x(`) are not API calls."""
    out = []
    for m in re.finditer(r"([@.]?)([A-Za-z_]\w*)\s*\(", code):
        if m.group(1) == "@":
            continue
        before = code[: m.start()].rstrip()
        chained = m.group(1) == "." and before.endswith(")")
        if m.group(1) == "." and not chained:
            continue  # obj.method(): not the framework's
        out.append((m.group(2), chained))
    return out


def gdtest_calls(code: str) -> list[tuple[str, str]]:
    """(receiver, name) for the calls of a gdtest code span that a test makes on
    gdtest: bare calls and `Gdt.x()`. Chained or object calls are left out."""
    out = []
    for m in re.finditer(r"([.@]?)(?:(\w+)\.)?([A-Za-z_]\w*)\s*\(", code):
        if m.group(1):
            continue
        receiver = m.group(2) or ""
        if receiver and receiver != "Gdt":
            continue
        out.append((receiver, m.group(3)))
    if re.fullmatch(r"[a-z_]\w*", code.strip()):
        out.append(("", code.strip()))
    return out


def parse_rows(path: Path) -> list[Row]:
    """The API rows of the tables: first column holds an upstream call."""
    rows = []
    header: list[str] = []
    for no, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.startswith("|"):
            header = []
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if set(line) <= set("|- :"):
            continue
        if not header:
            header = cells
            continue
        upstream, subjects = [], []
        for code in _CODE_RE.findall(cells[0]):
            code = code.strip()
            if re.fullmatch(r"[a-z_]\w*_\*(?:\(\))?", code):  # `simulate_screen_touch_*`
                upstream.append(code.split("*")[0])
                continue
            calls = upstream_calls(code)
            # `assert_eq`, `assert_ne`: bare names in a list stand for calls too.
            if not calls and re.fullmatch(r"[a-z_]\w*", code):
                calls = [(code, False)]
            calls = [(n, c) for n, c in calls if n not in GODOT_GLOBALS]
            upstream += [n for n, _ in calls]
            if calls:
                subjects.append(calls[-1][0])
        if not upstream:
            continue  # a non-API table
        others = cells[1:]
        row = Row(no, upstream, subjects, row_status(others))
        gdtest_cols = [c for h, c in zip(header[1:], others) if h.lower() not in ("notes", "status")]
        for cell in gdtest_cols:
            for code in _CODE_RE.findall(cell):
                row.gdtest_calls += gdtest_calls(code)
        rows.append(row)
    return rows


def gdtest_names() -> tuple[set[str], set[str]]:
    """Functions a migrated test can call bare, and `Gdt.*` statics."""
    surfaces = api_coverage.gdtest_surfaces()
    bare = set().union(surfaces["GdTest"], surfaces["GdTestCompatGdUnit"], surfaces["SceneRunner"],
                       surfaces["Gdunit4Chain"], surfaces["GdtSignalAssert"], surfaces["GdtFileAssert"],
                       surfaces["hooks"])
    gdt = api_coverage.names(api_coverage.ADDON / "gdt.gd")
    for path in api_coverage.ADDON.glob("*.gd"):  # GdtFixture, GdtReporter… hooks and chains
        bare |= api_coverage.names(path)
    return bare, gdt


def check(framework: str, rows: list[Row], coverage: list[dict], upstream_all: set[str]) -> list[str]:
    bare, gdt = gdtest_names()
    live = [r for r in coverage if not r["deprecated"]]
    # Best status per name: a name that works on one surface (asserters share names) works.
    status: dict[str, str] = {}
    for r in live:
        if status.get(r["name"]) not in WORKS:
            status[r["name"]] = r["status"]
    for (fw, name) in KNOWN_PROBE_LIMITS:
        if fw == framework and name in status:
            status[name] = "rewritten"
    documented = {n for row in rows for n in row.upstream}
    prefixes = [n for n in documented if n.endswith("_")]
    problems = []

    for name in sorted({r["name"] for r in live}):
        if status[name] in WORKS:
            continue
        if name in documented or any(name.startswith(p) for p in prefixes):
            continue
        detail = next(r for r in live if r["name"] == name and r["status"] == status[name])
        problems.append(f"missing: `{name}()` ({detail['surface']}, {status[name]}) has no row")

    for row in rows:
        for n in row.upstream:
            if n not in upstream_all and not n.endswith("_") and n not in GODOT_GLOBALS:
                problems.append(f"line {row.line}: stale: `{n}()` is not in {NAME[framework]}'s sources")
        subjects = [n for n in row.subjects if n in status]
        if row.status and subjects:
            works = all(status[n] in WORKS for n in subjects)
            if row.status == "works" and not works:
                bad = ", ".join(f"`{n}()` {status[n]}" for n in subjects if status[n] not in WORKS)
                problems.append(f"line {row.line}: says-works: {bad} after migration")
            if row.status == "gap" and all(status[n] == "native" for n in subjects):
                problems.append(f"line {row.line}: says-gap: {', '.join(f'`{n}()`' for n in subjects)} "
                                f"works unchanged after migration")
        for receiver, name in row.gdtest_calls:
            if name in GODOT_GLOBALS:
                continue
            known = name in gdt if receiver == "Gdt" else name in bare or name in gdt
            if not known:
                problems.append(f"line {row.line}: no-gdtest: `{receiver + '.' if receiver else ''}{name}()` "
                                f"is not in addons/gdtest")
    return problems


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fetch", action="store_true", help="clone upstream release tags (latest unless --*-ref)")
    ap.add_argument("--gut-ref")
    ap.add_argument("--gdunit4-ref")
    ap.add_argument("--gut-src", type=Path)
    ap.add_argument("--gdunit4-src", type=Path)
    ap.add_argument("--cache", type=Path, default=Path(tempfile.gettempdir()) / "gdtest-upstream")
    ap.add_argument("--gdtest-bin", default=os.environ.get("GDTEST_BIN", str(api_coverage.GDTEST_ROOT.parents[1] / "target" / "release" / "gdtest")))
    ap.add_argument("--markdown", type=Path, help="also write the report here")
    args = ap.parse_args()
    if not shutil.which(args.gdtest_bin) and not Path(args.gdtest_bin).is_file():
        sys.exit(f"docs_api_sync: gdtest binary not found at {args.gdtest_bin}")

    roots, versions = {}, {}
    for fw in ("gut", "gdunit4"):
        src = args.gut_src if fw == "gut" else args.gdunit4_src
        if src:
            roots[fw], versions[fw] = src.expanduser().resolve(), api_coverage.local_version(src.expanduser(), fw)
        elif args.fetch:
            args.cache.mkdir(parents=True, exist_ok=True)
            roots[fw], versions[fw] = api_coverage.fetch(fw, args.gut_ref if fw == "gut" else args.gdunit4_ref, args.cache)
    if not roots:
        sys.exit("docs_api_sync: pass --fetch, --gut-src or --gdunit4-src")

    surfaces = api_coverage.upstream_surfaces(roots.get("gut"), roots.get("gdunit4"))
    gdtest = api_coverage.gdtest_surfaces()
    out, status = [], 0
    for fw in roots:
        fw_surfaces = [s for s in surfaces if s.framework == fw]
        coverage = api_coverage.probe(fw, fw_surfaces, args.gdtest_bin, gdtest)
        # Any public function of the addon, not only the probed surfaces: `on()`
        # (gdUnit4's stubber), `spy()`… are upstream API too.
        addon = roots[fw] / "addons" / ("gut" if fw == "gut" else "gdUnit4")
        upstream_all = {f.name for path in addon.rglob("*.gd") if "/test/" not in path.as_posix()
                        for f in api_coverage.parse_funcs(path.read_text(encoding="utf-8", errors="replace"))}
        upstream_all |= {f.name for s in fw_surfaces for f in s.funcs}
        problems = check(fw, parse_rows(DOCS[fw]), coverage, upstream_all)
        doc = DOCS[fw].relative_to(api_coverage.GDTEST_ROOT)
        out.append(f"### `{doc}` against {NAME[fw]} {versions[fw]}\n")
        if problems:
            status = 2
            out.append(f"{len(problems)} problem(s):\n")
            out += [f"- {p}" for p in problems]
        else:
            out.append("In step.")
        out.append("")
    md = "\n".join(out) + "\n"
    sys.stdout.write(md)
    if args.markdown:
        args.markdown.parent.mkdir(parents=True, exist_ok=True)
        args.markdown.write_text(md, encoding="utf-8")
    sys.exit(status)


if __name__ == "__main__":
    main()
