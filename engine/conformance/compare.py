"""Compare the complete stdout of the two runtimes, retaining raw logs."""

import difflib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
TARGET = HERE.parent / "target"
LOGS = TARGET / "conformance"
BUILD = "4.8.stable.official.6b1d9928d"
ENGINE = TARGET / "debug" / ("gdsuite-engine.exe" if os.name == "nt" else "gdsuite-engine")


def run(label, command, env):
    stdout = LOGS / f"{label}.stdout.log"
    stderr = LOGS / f"{label}.stderr.log"
    print(f"{label}: {command}", flush=True)
    with stdout.open("wb") as out, stderr.open("wb") as err:
        subprocess.run(command, env=env, stdout=out, stderr=err, timeout=15, check=True)
    diagnostics = stderr.read_text(encoding="utf-8")
    # Windows sandboxes can deny access to the system certificate store.
    if os.name == "nt" and label.startswith("godot"):
        diagnostics = "".join(
            line for line in diagnostics.splitlines(keepends=True)
            if line != "ERROR: Failed to read the root certificate store.\n"
        )
    if "ERROR:" in diagnostics:
        raise SystemExit(f"{label}: {diagnostics}")
    return stdout.read_text(encoding="utf-8")


def compare(label, project, value, env):
    args = ["--path", project, "--", value]
    expected = run(f"godot-{label}", [env["GODOT_EXE"], "--headless", "--no-header", "--quit", *args], env)
    actual = run(f"engine-{label}", [ENGINE, *args], env)
    if not expected.strip():
        raise SystemExit(f"{label}: empty oracle trace")
    if actual != expected:
        diff = difflib.unified_diff(expected.splitlines(True), actual.splitlines(True),
                                    fromfile="Godot", tofile="GDSuite Engine")
        raise SystemExit(f"{label}: trace mismatch\n{''.join(diff)}")
    print(f"{label}: matched {len(expected.splitlines())} lines")
    return expected


def main():
    LOGS.mkdir(parents=True, exist_ok=True)
    print(f"Logs in {LOGS}")
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        env = dict(os.environ, APPDATA=tmp, LOCALAPPDATA=tmp, XDG_DATA_HOME=tmp,
                   XDG_CONFIG_HOME=tmp, XDG_CACHE_HOME=tmp)
        build = run("godot-version", [env["GODOT_EXE"], "--version"], env).strip()
        if build != BUILD:
            raise SystemExit(f"expected {BUILD}, got {build!r}")
        project = HERE / "node2d"
        positive = compare("positive", project, "3", env)
        negative = compare("negative", project, "-5", env)
        if positive == negative:
            raise SystemExit("user argument did not affect the trace")

        # Both runtimes receive exactly the same edited copy.
        variant = shutil.copytree(project, Path(tmp) / "variant", ignore=shutil.ignore_patterns(".godot"))
        scene = variant / "world.tscn"
        script = variant / "motion.gd"
        scene.write_text(scene.read_text().replace("10, -2", "-9, 6").replace("Tip", "Leaf"))
        script.write_text(script.read_text().replace("reset ", "moved ").replace("2, 5", "-3, 0"))
        edited = compare("edited", variant, "3", env)
        if "moved Leaf " not in edited or edited == positive:
            raise SystemExit("scene or script edit did not reach the trace")
        for value in ("3", "-5"):
            compare(f"mutations-{value}", HERE / "mutations", value, env)
        compare("core", HERE / "core", "0", env)


if __name__ == "__main__":
    main()
