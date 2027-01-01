"""Sample release CLI startup only after checking the exact workload against Godot."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import statistics
import tempfile

import compare

WORKLOADS = {"node2d": "3", "mutations": "-5", "core": "0", "spatial": "0", "loopback": "0"}
SAMPLES = 9


def fingerprint(project):
    files = sorted(p for p in project.rglob("*") if p.is_file()
                   and ".godot" not in p.parts and not p.name.endswith(".uid"))
    contents = [(p.relative_to(project).as_posix(), hashlib.sha256(p.read_bytes()).hexdigest())
                for p in files]
    return hashlib.sha256(json.dumps(contents).encode()).hexdigest()


def regressions(previous, current, limit):
    if previous["environment"] != current["environment"]:
        raise ValueError("baseline environment or protocol changed")
    old, new = previous["workloads"], current["workloads"]
    if old.keys() != new.keys() or new.keys() != WORKLOADS.keys():
        raise ValueError("workload inventory changed")
    changes = {}
    for case, batch in new.items():
        if old[case]["identity"] != batch["identity"]:
            raise ValueError(f"{case}: source, input or trace changed")
        before, after = old[case]["samples_ns"], batch["samples_ns"]
        if any(len(values) != SAMPLES or any(type(v) is not int or v <= 0 for v in values)
               for values in (before, after)):
            raise ValueError(f"{case}: invalid samples")
        ratio = statistics.median(after) / statistics.median(before)
        if ratio > 1 + limit / 100:
            changes[case] = round((ratio - 1) * 100, 2)
    return changes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--limit-percent", type=float)
    args = parser.parse_args()
    if args.baseline is not None:
        if args.limit_percent is None or not math.isfinite(args.limit_percent) or args.limit_percent < 0:
            parser.error("choose a finite nonnegative --limit-percent with --baseline")
    elif args.limit_percent is not None:
        parser.error("--limit-percent needs --baseline")

    out = compare.LOGS / "performance"
    out.mkdir(parents=True, exist_ok=True)
    report = out / "startup.json"
    if args.baseline and args.baseline.resolve() == report.resolve():
        parser.error("save the previous report outside the output directory")
    compare.LOGS = out
    compare.ENGINE = compare.TARGET / "release" / compare.ENGINE.name
    results = {
        "environment": {"protocol": 1, "oracle": compare.BUILD, "system": platform.system(),
                        "machine": platform.machine(), "profile": "release"},
        "revision": os.getenv("GITHUB_SHA"), "workloads": {},
    }
    with tempfile.TemporaryDirectory(dir=compare.TARGET) as tmp:
        env = dict(os.environ, APPDATA=tmp, LOCALAPPDATA=tmp, XDG_DATA_HOME=tmp,
                   XDG_CONFIG_HOME=tmp, XDG_CACHE_HOME=tmp)
        build = compare.run("godot-version", [env["GODOT_EXE"], "--version"], env).strip()
        if build != compare.BUILD:
            raise SystemExit(f"unexpected build {build}")
        for case, value in WORKLOADS.items():
            project = compare.HERE / case
            expected = compare.compare(case, project, value, env)
            samples = []
            for index in range(SAMPLES):
                label = f"engine-{case}-{index}"
                actual = compare.run(label, [compare.ENGINE, "--path", project, "--", value], env)
                if actual != expected:
                    raise SystemExit(f"{label}: behavior changed during sampling")
                samples.append(compare.elapsed[label])
            results["workloads"][case] = {
                "identity": [fingerprint(project), value, hashlib.sha256(expected.encode()).hexdigest()],
                "samples_ns": samples, "median_ns": statistics.median(samples),
            }
    report.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
    print(f"Recorded {len(WORKLOADS)} workloads in {report}")
    if args.baseline:
        previous = json.loads(args.baseline.read_text(encoding="utf-8"))
        changes = regressions(previous, results, args.limit_percent)
        if changes:
            raise SystemExit(f"median regressions above {args.limit_percent}%: {changes}")


if __name__ == "__main__":
    main()
