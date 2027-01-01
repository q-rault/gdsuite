"""Compare the complete stdout of the two runtimes, retaining raw logs."""

import difflib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import wave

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


def replay(tmp, env, project, label):
    actions = ["ui_right"] * 6 + ["ui_up"] * 2 + ["ui_right"] * 6 + ["ui_down"] * 2
    expected = run(f"godot-{label}", [env["GODOT_EXE"], "--headless", "--no-header",
                   "--quit-after", "30", "--max-fps", "60", "--path", project, "--", *actions], env)
    saves = list(Path(tmp).rglob("relay.txt"))
    if len(saves) != 1 or saves[0].read_bytes() != b"260,90,1":
        raise SystemExit(f"unexpected oracle save: {saves}")
    for attempt in range(2):
        destination = Path(tmp) / f"save-{attempt}"
        actual = run(f"engine-{label}-{attempt}", [ENGINE, "--replay", project, destination, *actions], env)
        if not expected.strip() or actual != expected or (destination / "relay.txt").read_bytes() != saves[0].read_bytes():
            raise SystemExit("replay trace or save mismatch")
        frame = (destination / "frame.ppm").read_bytes()
        if attempt and frame != previous:
            raise SystemExit("non-repeatable framebuffer")
        previous = frame
    print(f"{label}: matched {len(expected.splitlines())} actions and save bytes")


def imported_replay(tmp, env):
    project = shutil.copytree(HERE / "relay", tmp / "game", ignore=shutil.ignore_patterns(".godot"))
    scene = project / "world.tscn"
    scene.write_text(scene.read_text().replace("click.tres", "click.wav"))
    with wave.open(str(project / "click.wav"), "wb") as audio:
        audio.setparams((1, 1, 8000, 0, "NONE", ""))
        audio.writeframes(bytes([96, 128, 160, 128]) * 100)
    env = dict(env, APPDATA=str(tmp), LOCALAPPDATA=str(tmp), XDG_DATA_HOME=str(tmp),
               XDG_CONFIG_HOME=str(tmp), XDG_CACHE_HOME=str(tmp))
    run("godot-wav-import", [env["GODOT_EXE"], "--headless", "--import", "--path", project], env)
    if not (project / "click.wav.import").is_file():
        raise SystemExit("missing WAV import metadata")
    replay(tmp, env, project, "relay-wav")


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
        replay(tmp, env, HERE / "relay", "relay")
        imported_replay(Path(tmp) / "import", env)
        pack = Path(tmp) / "world.pck"
        run("engine-export", [ENGINE, "--export-pack", project, pack], env)
        packed = run("godot-pack", [env["GODOT_EXE"], "--headless", "--no-header",
                     "--quit", "--main-pack", pack, "--", "3"], env)
        actual = run("engine-pack", [ENGINE, "--path", pack, "--", "3"], env)
        if packed != positive or actual != packed:
            raise SystemExit("packed trace differs from source project")
        print("pack: matched source and packed traces")
        compare("spatial", HERE / "spatial", "0", env)
        compare("loopback", HERE / "loopback", "0", env)


if __name__ == "__main__":
    main()
