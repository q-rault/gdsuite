"""Verify standalone PCK interchange with the pinned Godot build."""
import os
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
WORK = HERE.parent / "target/pack"
BUILD = "4.8.stable.official.6b1d9928d"


def godot(label, *args):
    log = WORK / f"{label}.log"
    with log.open("wb") as stream:
        subprocess.run([os.environ["GODOT_EXE"], *args], cwd=WORK,
                       env=dict(os.environ, APPDATA=str(WORK), LOCALAPPDATA=str(WORK)),
                       stdout=stream, stderr=subprocess.STDOUT, timeout=20, check=True)
    return [line for line in log.read_text(encoding="utf-8").splitlines()
            if line != "ERROR: Failed to read the root certificate store."
            and not line.strip().startswith("at: get_system_ca_certificates ")]


def main():
    WORK.mkdir(parents=True, exist_ok=True)
    print(f"Logs in {WORK}", flush=True)
    if godot("version", "--version") != [BUILD]:
        raise SystemExit(f"expected {BUILD}")
    project = shutil.copytree(HERE / "project", WORK / "project", dirs_exist_ok=True)
    (project / "data").mkdir(exist_ok=True)
    (project / "data/café.bin").write_bytes(bytes(range(256)))
    (project / "empty").write_bytes(b"")
    if godot("write", "--headless", "--no-header", "--path", project,
             "--script", HERE / "write.gd", "--", WORK / "godot.pck") != ["pack written"]:
        raise SystemExit("unexpected output in write.log")
    (WORK / "Cargo.toml").write_text(f"""
[workspace]
[package]
name = "pack-check"
version = "0.0.0"
edition = "2024"
[[bin]]
name = "pack-check"
path = "{(HERE / 'check.rs').as_posix()}"
[dependencies]
anyhow = "1"
indexmap = "2"
""", encoding="utf-8")
    for action in ["test", "run"]:
        subprocess.run(["cargo", action], cwd=WORK, check=True, timeout=120)
    if (WORK / "godot.pck").read_bytes() != (WORK / "rust.pck").read_bytes():
        raise SystemExit("archives differ")
    if godot("launch", "--headless", "--no-header", "--main-pack",
             WORK / "rust.pck") != [bytes(range(256)).hex(), "true"]:
        raise SystemExit("unexpected output in launch.log")
    print(f"{BUILD}: identical archives, all five files matched, packed scene ran")


if __name__ == "__main__":
    main()
