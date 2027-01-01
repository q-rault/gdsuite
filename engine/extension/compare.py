"""Exercise the same trusted library in Godot, the standalone host and the engine."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
TARGET = HERE / "target"
LOGS = TARGET / "logs"
BUILD = "4.8.stable.official.6b1d9928d"
EXPECTED = """probe allocated
start 0 expected 0
start 1 expected 1
start 2 expected 2
start 3 expected 3
stop 3 expected 3
stop 2 expected 2
stop 1 expected 1
stop 0 expected 0
probe freed
"""


def run(label, command, env):
    stdout = LOGS / f"{label}.stdout.log"
    stderr = LOGS / f"{label}.stderr.log"
    with stdout.open("wb") as out, stderr.open("wb") as err:
        subprocess.run(command, env=env, stdout=out, stderr=err, timeout=15, check=True)
    diagnostics = stderr.read_text(encoding="utf-8").splitlines()
    for line in diagnostics:
        if label == "godot" and line == "ERROR: Failed to read the root certificate store.":
            continue
        if "ERROR:" in line:
            raise SystemExit(f"{label}: {line}")
    return stdout.read_text(encoding="utf-8")


def main():
    LOGS.mkdir(parents=True, exist_ok=True)
    print(f"Logs in {LOGS}", flush=True)
    godot = os.environ["GODOT_EXE"]
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        env = dict(os.environ, APPDATA=tmp, LOCALAPPDATA=tmp, XDG_DATA_HOME=tmp,
                   XDG_CONFIG_HOME=tmp, XDG_CACHE_HOME=tmp)
        version = run("version", [godot, "--version"], env).strip()
        if version != BUILD:
            raise SystemExit(f"expected {BUILD}, got {version!r}")
        project = shutil.copytree(HERE / "project", Path(tmp) / "project")
        cache = project / ".godot"
        cache.mkdir(exist_ok=True)
        (cache / "extension_list.cfg").write_text("res://probe.gdextension\n", encoding="utf-8")
        filename = "probe.dll" if os.name == "nt" else "libprobe.so"
        suffix = ".exe" if os.name == "nt" else ""
        dll = shutil.copyfile(TARGET / "debug" / filename, project / filename)
        oracle = run("godot", [godot, "--headless", "--no-header", "--quit",
                               "--path", project], env)
        actual = run("host", [TARGET / f"debug/extension-trial{suffix}", dll], env)
        engine = run("engine", [HERE.parent / f"target/debug/gdsuite-engine{suffix}",
                     "--extension-trial", project / "probe.gdextension"], env)
        if oracle != EXPECTED or actual != oracle or engine != oracle:
            raise SystemExit(f"unexpected trace\nGodot: {oracle!r}\nhost: {actual!r}\nengine: {engine!r}")
        print(f"{BUILD}: matched all {len(oracle.splitlines())} lines")


if __name__ == "__main__":
    main()
