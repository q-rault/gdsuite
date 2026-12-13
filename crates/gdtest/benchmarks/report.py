#!/usr/bin/env python3
"""benchmarks/report.py — format bench.sh TSV output as a table, verdicts and JSON.

Reads TSV from stdin:  category  tool  j  total  passed  median_ms  min_ms  max_ms

Usage:
    benchmarks/bench.sh ... | python3 benchmarks/report.py [--save]
                                          [--gdtest-bin PATH] [--godot-exe PATH]
                                          [--project NAME]

Verdicts are deliberately conservative:
- a tool that passed a different number of tests than gdtest is not compared;
- when the min..max ranges of the two tools overlap, the verdict is "no clear
  difference" rather than a ratio;
- gdtest is compared at j=1 (one worker, like GUT and gdUnit4) whenever a j=1
  row exists, and at its parallel setting separately.
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import platform
import subprocess
import sys
from pathlib import Path

CAVEATS = [
    "Tests are gdtest test files; GUT and gdUnit4 run copies converted by transpile.py. "
    "This measures runner overhead on gdtest-style tests, not GUT or gdUnit4 on suites written for them.",
    "Results come from small prototype projects on one machine. Godot start-up dominates small suites; "
    "the ratio changes with suite size, test kind (pure logic vs scenes vs physics) and hardware.",
    "Files run with --isolation test start a fresh Godot process per test in gdtest; GUT and gdUnit4 "
    "share one process, so they do less work there and can be faster.",
    "With -j > 1, gdtest runs several Godot processes in parallel while GUT and gdUnit4 use one. "
    "Compare at j=1 for per-test overhead.",
]


def load(stream) -> list[dict]:
    rows = []
    for ln in stream:
        if not ln.strip():
            continue
        cat, tool, j, total, passed, med, mn, mx = ln.rstrip("\n").split("\t")
        rows.append({
            "category": cat, "tool": tool, "jobs": int(j), "total": int(total), "passed": int(passed),
            "median_s": int(med) / 1000, "min_s": int(mn) / 1000, "max_s": int(mx) / 1000,
        })
    return rows


def verdict(ref: dict, other: dict) -> tuple[str, float | None]:
    """Compare `other` against gdtest row `ref`. Returns (sentence, ratio other/ref or None)."""
    name = other["tool"]
    if other["total"] == 0:
        return f"{name} ran no tests (setup problem?) - not compared", None
    if other["passed"] != ref["passed"]:
        return (f"{name} passed {other['passed']}/{other['total']}, gdtest {ref['passed']}/{ref['total']} "
                f"- different results, not compared"), None
    ratio = other["median_s"] / ref["median_s"] if ref["median_s"] else None
    overlap = other["min_s"] <= ref["max_s"] and ref["min_s"] <= other["max_s"]
    if ratio is None or overlap:
        return (f"no clear difference between gdtest j={ref['jobs']} and {name} "
                f"({ref['median_s']:.1f}s vs {other['median_s']:.1f}s, ranges overlap)"), ratio
    if ratio >= 1:
        return (f"gdtest j={ref['jobs']} was {ratio:.2f}x faster than {name} "
                f"({ref['median_s']:.1f}s vs {other['median_s']:.1f}s)"), ratio
    return (f"{name} was {1 / ratio:.2f}x faster than gdtest j={ref['jobs']} "
            f"({other['median_s']:.1f}s vs {ref['median_s']:.1f}s)"), ratio


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--save", action="store_true", help="write a JSON record to benchmarks/results/")
    ap.add_argument("--gdtest-bin", default=os.environ.get("GDTEST_BIN", str(Path(__file__).resolve().parents[3] / "target" / "release" / "gdtest")))
    ap.add_argument("--godot-exe", default=os.environ.get("GODOT_EXE", ""))
    ap.add_argument("--project", default=os.path.basename(os.environ.get("GODOT_PROJECT_PATH", "")) or "unknown",
                    help="label for the project the numbers come from")
    ap.add_argument("--runs", type=int, default=int(os.environ.get("RUNS", os.environ.get("BENCH_RUNS", 3))))
    args = ap.parse_args()

    rows = load(sys.stdin)
    if not rows:
        print("  (no results)")
        return

    hdr = (f"{'category':<12}  {'tool':<10}  {'j':>3}  {'passed':>9}"
           f"  {'median':>8}  {'min':>8}  {'max':>8}  {'spread':>7}")
    print(hdr)
    print("-" * len(hdr))
    for r in rows:
        spread = (r["max_s"] - r["min_s"]) / r["median_s"] * 100 if r["median_s"] else 0
        print(f"{r['category']:<12}  {r['tool']:<10}  {r['jobs']:>3}  {r['passed']:>4}/{r['total']:<4}"
              f"  {r['median_s']:>7.2f}s  {r['min_s']:>7.2f}s  {r['max_s']:>7.2f}s  {spread:>6.0f}%")

    print()
    comparisons = []
    for cat in dict.fromkeys(r["category"] for r in rows):
        refs = sorted((r for r in rows if r["category"] == cat and r["tool"] == "gdtest"), key=lambda r: r["jobs"])
        others = [r for r in rows if r["category"] == cat and r["tool"] in ("gut", "gdunit4")]
        for ref in refs:
            for other in others:
                text, ratio = verdict(ref, other)
                print(f"SUMMARY [{cat}]: {text}")
                comparisons.append({"category": cat, "gdtest_jobs": ref["jobs"], "tool": other["tool"],
                                    "ratio_vs_gdtest": round(ratio, 3) if ratio else None, "verdict": text})
        for rt in (r for r in rows if r["category"] == cat and r["tool"].endswith("-rt")):
            same = refs and rt["passed"] == refs[0]["passed"] and rt["total"] == refs[0]["total"]
            print(f"ROUNDTRIP [{cat}]: {rt['tool']} {rt['passed']}/{rt['total']} passed - "
                  + ("matches gdtest" if same else "differs from gdtest: transpile.py lost something"))

    print()
    for c in CAVEATS:
        print(f"NOTE: {c}")
    if not any(r["tool"] == "gdtest" and r["jobs"] == 1 for r in rows):
        print("NOTE: no j=1 gdtest run in this report; run with --j-sweep or -j 1 for a like-for-like comparison.")

    if not args.save:
        return

    def run(cmd: list[str]) -> str:
        try:
            return subprocess.check_output(cmd, stderr=subprocess.DEVNULL, text=True).strip()
        except Exception:
            return "unknown"

    ver = run([args.gdtest_bin, "--version"]).split()[-1] if args.gdtest_bin else "unknown"
    gver = run([args.godot_exe, "--version"]) if args.godot_exe else "unknown"
    now = datetime.datetime.now(datetime.timezone.utc)
    payload = {
        "timestamp": now.isoformat(),
        "project": args.project,
        "gdtest_version": ver,
        "godot_version": gver,
        "machine": {"os": platform.platform(), "cpu": platform.processor() or platform.machine(),
                    "cpu_count": os.cpu_count()},
        "runs": args.runs,
        "results": rows,
        "comparisons": comparisons,
        "caveats": CAVEATS,
    }
    results_dir = Path(__file__).parent / "results"
    results_dir.mkdir(exist_ok=True)
    saved = results_dir / f"{now.strftime('%Y-%m-%d-%H%M%S')}-{args.project}.json"
    saved.write_text(json.dumps(payload, indent=2) + "\n")
    print(f"\nSaved: {saved}")


if __name__ == "__main__":
    main()
