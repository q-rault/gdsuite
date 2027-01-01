"""Run from the repository root with GODOT_EXE set to the console executable."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess

HERE = Path(__file__).resolve().parent
OUT = HERE / "out"
OUT.mkdir(exist_ok=True)
GODOT = Path(os.environ["GODOT_EXE"]).resolve()
PROGRAMS = {"blood": OUT / "motion.exe"}
HASHES = {
    GODOT: "63b3b2208819714c9677fbfdd8217c5b7dee8ecf5f383502e826bc9e2227ff5a",
    GODOT.with_name("Godot_v4.6.3-stable_win64.exe"):
        "ef90e929ba1a6a4322860285d97f40f4aa349c90329a91b0e8b55b8df0f4cb00",
}


def run(engine, args):
    cmd = ([GODOT, "--headless", "--path", HERE, "--script", "oracle.gd", "--"]
           if engine == "godot" else [PROGRAMS[engine]])
    log = OUT / (engine + "-" + "-".join(map(str, args)) + ".log")
    env = dict(os.environ, APPDATA=str(OUT), LOCALAPPDATA=str(OUT))
    with log.open("wb") as stream:
        with subprocess.Popen([*cmd, *map(str, args)], env=env, stdout=stream,
                              stderr=subprocess.STDOUT) as proc:
            try:
                code = proc.wait(timeout=90)
            except subprocess.TimeoutExpired:
                subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"], timeout=10)
                raise
    lines = log.read_text(encoding="utf-8").splitlines()
    if code or any("ERROR" in line for line in lines):
        raise RuntimeError(f"Failed, see {log}")
    return lines


VERSION = "V 4.6.3-stable (official) 7d41c59c457bd5a245092b4e7eb2d833e3b3f8c3"


def compare(n, seed, ticks, warmups, repeats, trace):
    args = [n, seed, ticks, warmups, repeats, trace]
    samples = {}
    for engine in ("godot", *PROGRAMS):
        lines = run(engine, args)
        if engine == "godot" and VERSION not in lines:
            raise ValueError("Wrong Godot build")
        rows = [line for line in lines if line.startswith("T ")]
        results = [line.split() for line in lines if line.startswith("R ")]
        if len(rows) != n * ticks * trace or len(results) != warmups + repeats:
            raise ValueError(f"{engine} {args} incomplete output")
        if engine == "godot":
            expected = rows
            checksum = int(results[0][3])
        for actual, wanted in zip(rows, expected, strict=True):
            if actual != wanted:
                raise ValueError(f"{args} got {actual}, expected {wanted}")
        times = []
        for k, (_, index, elapsed, value) in enumerate(results):
            if int(index) != k or int(value) != checksum:
                raise ValueError(f"{engine} {args} run {k} got {value}, expected {checksum}")
            times.append(int(elapsed))
        if not trace:
            samples[engine] = dict(warmup_us=times[:warmups], samples_us=times[warmups:],
                                   median_us=statistics.median(times[warmups:]))
    return dict(args=args, checksum=checksum, rows=len(rows), **samples)


def main():
    for path, digest in HASHES.items():
        with path.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
                raise ValueError(f"Unexpected executable {path}")
    parser = argparse.ArgumentParser()
    parser.add_argument("--rust", type=Path, help="Optional sibling motion.rs")
    rust = parser.parse_args().rust
    version = subprocess.check_output(["blood", "--version"], text=True).strip()
    if not version.startswith("blood 0.0.30 (#29ac5249,"):
        raise ValueError(f"Unexpected compiler {version}")
    subprocess.run(["blood", "build", "--release", "-o", PROGRAMS["blood"]],
                   cwd=HERE, env=dict(os.environ, BLOOD_CPU="x86-64-v3"),
                   check=True, timeout=180)
    report = dict(godot_version=VERSION, blood_version=version, traces=[], benchmarks=[])
    if rust:
        PROGRAMS["rust"] = OUT / "rust.exe"
        subprocess.run(["rustc", "--edition", "2024", "-O", "-C", "target-cpu=x86-64-v3",
                        rust, "-o", PROGRAMS["rust"]],
                       check=True, timeout=180)
        report["rustc"] = subprocess.check_output(["rustc", "-V"], text=True).strip()
        report["rust_source_sha256_lf"] = hashlib.sha256(
            rust.read_text(encoding="utf-8").encode()).hexdigest()
    for seed in (0, 42, 64):
        for n, ticks in [(0, 3), (1, 0), (1, 120), (11, 9), (16, 8), (17, 13), (33, 17), (65, 130)]:
            report["traces"].append(compare(n, seed, ticks, 0, 1, 1))
    print("Matched", len(report["traces"]), "cases,",
          sum(case["rows"] for case in report["traces"]), "rows", flush=True)
    for n in (64, 1024, 8192):
        result = compare(n, 42, 120, 2, 7, 0)
        print(result, flush=True)
        report["benchmarks"].append(result)
    (OUT / "results.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
