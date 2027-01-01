"""Run the in-engine Godot Node2D benchmark and retain all samples."""

import argparse
import csv
import itertools
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
BUILD = "4.8.stable.node2d_bench"
REVISION = "6b1d9928d"
DEPTHS = (1, 4, 16)
LEAVES = 64
SAMPLE_IDS = tuple(range(-2, 7))
WARMUPS = SAMPLE_IDS.index(0)
CASES = (
    "local_read",
    "cached_global_read",
    "leaf_write",
    "ancestor_write",
    "ancestor_write_read",
    "sparse_ancestor_write_read",
)


def run(label, command, env, logs, timeout):
    stdout = logs / f"{label}.stdout.log"
    stderr = logs / f"{label}.stderr.log"
    with stdout.open("wb") as out, stderr.open("wb") as err:
        try:
            result = subprocess.run(command, env=env, stdout=out, stderr=err, timeout=timeout)
        except subprocess.TimeoutExpired as error:
            raise ValueError(f"{label} exceeded {timeout} seconds") from error
    if result.returncode:
        raise ValueError(f"{label} exited with code {result.returncode}")
    for line in stderr.read_text(encoding="utf-8", errors="replace").splitlines():
        if os.name == "nt" and line == "ERROR: Failed to read the root certificate store.":
            continue
        if "ERROR:" in line:
            raise ValueError(f"{label}: {line}")
    return stdout.read_text(encoding="utf-8")


def summarize(output, rounds):
    rows = list(csv.reader(output.splitlines()))
    expected = list(itertools.product(DEPTHS, CASES, SAMPLE_IDS))
    if len(rows) != len(expected):
        raise ValueError(f"expected {len(expected)} sample rows, got {len(rows)}")

    batches = {}
    for row, (depth, case, sample) in zip(rows, expected):
        prefix = ["sample", case, str(depth), str(LEAVES), str(rounds), str(sample)]
        if len(row) != 8 or row[:6] != prefix:
            raise ValueError(f"expected row beginning with {prefix}, got {row}")
        elapsed, checksum = map(int, row[6:])
        if elapsed <= 0:
            raise ValueError(f"invalid elapsed time in {row}")
        batches.setdefault((depth, case), []).append((elapsed, checksum))

    for (depth, case), samples in batches.items():
        checksums = {checksum for _, checksum in samples}
        if len(checksums) != 1:
            raise ValueError(f"inconsistent checksums for {case} at depth {depth}")
        elapsed = [ns for ns, _ in samples]
        measured = elapsed[WARMUPS:]
        yield {
            "depth": depth,
            "case": case,
            "checksum": checksums.pop(),
            "warmup_ns": elapsed[:WARMUPS],
            "sample_ns": measured,
            "median_ns": statistics.median(measured),
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rounds", type=int, default=4097, help="rounds per sample (default: %(default)s)")
    args = parser.parse_args()
    if not 1 <= args.rounds <= 65536:
        parser.error("--rounds must be between 1 and 65536")
    if not os.environ.get("GODOT_EXE"):
        parser.error("set GODOT_EXE to the custom Godot executable")
    godot = Path(os.environ["GODOT_EXE"]).resolve()

    out = HERE / "out"
    out.mkdir(exist_ok=True)
    logs = Path(tempfile.mkdtemp(prefix="run-", dir=out))
    print(f"Logs in {logs}", flush=True)
    try:
        with tempfile.TemporaryDirectory(dir=out) as profile:
            env = dict(os.environ, APPDATA=profile, LOCALAPPDATA=profile, XDG_DATA_HOME=profile,
                       XDG_CONFIG_HOME=profile, XDG_CACHE_HOME=profile)
            version = run("version", [godot, "--version"], env, logs, timeout=15).strip()
            if version not in (BUILD, f"{BUILD}.{REVISION}"):
                raise ValueError(f"expected the benchmark build {BUILD}, got {version!r}")
            project = Path(profile) / "project"
            shutil.copytree(HERE / "project", project, ignore=shutil.ignore_patterns(".godot"))
            # Release templates expect this cache even in a project with no scripts.
            cache = project / ".godot" / "global_script_class_cache.cfg"
            cache.parent.mkdir()
            cache.write_text("list=[]\n", encoding="utf-8")
            command = [godot, "--headless", "--no-header", "--path", project, "--", str(args.rounds)]
            output = run("benchmark", command, env, logs, timeout=60)
        batches = list(summarize(output, args.rounds))
    except (OSError, ValueError) as error:
        raise SystemExit(f"Benchmark failed: {error}. See {logs}") from error

    report = {"build": version, "leaves": LEAVES, "rounds": args.rounds, "batches": batches}
    (logs / "results.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"{'Depth':>5}  {'Case':<27}  {'Median ms':>10}")
    for batch in batches:
        print(f"{batch['depth']:>5}  {batch['case']:<27}  {batch['median_ns'] / 1e6:>10.3f}")


if __name__ == "__main__":
    main()
