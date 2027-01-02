"""Compare the complete stdout of the two runtimes, retaining raw logs."""

from concurrent.futures import ThreadPoolExecutor
import difflib
import json
import os
import platform
import re
import struct
from pathlib import Path
import shutil
import subprocess
import tempfile
import wave
from time import perf_counter_ns

HERE = Path(__file__).resolve().parent
TARGET = HERE.parent / "target"
LOGS = TARGET / "conformance"
BUILD = "4.8.stable.official.6b1d9928d"
ENGINE = TARGET / "debug" / ("gdsuite-engine.exe" if os.name == "nt" else "gdsuite-engine")
CONTRACT = "v27"
CASES = {
    "positive": "startup", "negative": "startup", "edited": "scene and script edits",
    "mutations-3": "tree", "mutations--5": "tree", "mutations-edited": "signal order",
    "core": "values and resources", "relay": "input and persistence",
    "relay-wav": "WAV import and replay", "pack": "PCK", "spatial": "3D and navigation",
    "maths": "math types and functions", "strings": "strings, formats and node paths",
    "containers": "arrays, dictionaries, callables and signals",
    "bytes": "values as bytes and as text, conversions and compression", "loopback": "UDP",
    "scenes": "instanced scenes, autoloads and exported resources",
    "pack-scenes": "PCK with instanced scenes", "frames": "main loop, pause and timers",
    "changing": "changes of the current scene",
    "transforms": "rotated, scaled and skewed transforms", "changes": "notifications and live tree changes",
    "errors": "runtime errors, which don't stop the project",
    "settings": "project settings and the singletons", "pack-settings": "PCK with settings",
    "input": "input events, actions and how nodes get them",
    "binary": "binary scenes and resources", "export-scenes": "text scenes that an export made binary",
    "export-changing": "changes between exported scenes", "pack-export-scenes": "PCK with exported scenes",
    "files": "files and folders", "pack-files": "the files and folders of a PCK",
    "data": "configuration files, JSON, base64, hashes and encryption",
    "regex": "regular expressions and random numbers",
    "export-settings": "project settings that an export made binary",
    "game-exported": "compiled scripts of an exported game", "game-tokens": "compiled scripts without compression",
    "game-old": "the first PCK format of Godot 4", "game-program": "a PCK at the end of a program",
    "game-scenes": "scenes and scripts of an exported game", "game-errors": "runtime errors of an exported game",
    "saving": "resources and scenes that scripts save", "reading": "the files that each runtime saved",
}
# How long the cases that need frames run. A fixed frame rate makes the
# number of physics steps the same each time.
FRAMES = {
    "scenes": ["--quit-after", "3", "--fixed-fps", "60"],
    "frames": ["--quit-after", "60", "--fixed-fps", "40"],
    "changing": ["--quit-after", "12", "--fixed-fps", "60"],
    "transforms": ["--quit-after", "3", "--fixed-fps", "60"],
    "changes": ["--quit-after", "3", "--fixed-fps", "60"],
    "errors": ["--quit-after", "8", "--fixed-fps", "60"],
    "settings": ["--quit-after", "14", "--fixed-fps", "40"],
    "binary": ["--quit-after", "3", "--fixed-fps", "60"],
    "input": ["--quit-after", "14", "--fixed-fps", "40"],
}
# The cases that must report errors, and how many. Windows has more to say about the names and attributes of files.
ERRORS = {"errors": 41, "binary": 7, "settings": 10, "pack-settings": 11, "input": 32, "maths": 1424, "strings": 2189,
          "containers": 3708, "bytes": 2371, "files": 89 if os.name == "nt" else 76, "pack-files": 5, "data": 1555, "regex": 316,
          "export-settings": 10, "game-exported": 5, "game-tokens": 5, "game-old": 5, "game-program": 5, "game-errors": 41}
# The long cases, which share no file and run at the same time as the others.
APART = ["spatial", "maths", "strings", "containers", "bytes", "files", "data", "regex"]
# What frames/world.gd gives to quit().
EXIT_CODES = {"frames": 3}
CERTIFICATES = "ERROR: Failed to read the root certificate store."
passed = {}
elapsed = {}
codes = {}


def report(status):
    results = {
        "contract": CONTRACT, "oracle": BUILD, "system": platform.system(),
        "architecture": platform.machine(), "status": status,
        "revision": os.getenv("GITHUB_SHA"), "passed": len(passed), "total": len(CASES),
        "cases": [{"id": name, "feature": feature, "matched_lines": passed.get(name)}
                  for name, feature in CASES.items()],
        "process_ns": elapsed,
    }
    (LOGS / "results.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")


def reported(diagnostics):
    """The errors and warnings on stderr, with the place of those of scripts.

    The engine doesn't have the other lines: where Godot's own code made the
    error, and the calls that led to it. The ids of objects change from a run to the next.
    """
    diagnostics = re.sub(r"(<\w+#)-?\d+>", r"\1ID>", diagnostics)
    lines = diagnostics.splitlines()
    found = []
    for line, after in zip(lines, lines[1:] + [""]):
        if re.match(r"(ERROR|WARNING): ", line):
            found.append(line)
        elif line.startswith("SCRIPT ERROR: "):
            found.append(f"{line} {after.strip()}")
    return found


def run(label, command, env, code=0, errors=0, checked=True):
    stdout = LOGS / f"{label}.stdout.log"
    stderr = LOGS / f"{label}.stderr.log"
    print(f"{label}: {command}", flush=True)
    with stdout.open("wb") as out, stderr.open("wb") as err:
        start = perf_counter_ns()
        result = subprocess.run(command, env=env, stdout=out, stderr=err, timeout=180)
        elapsed[label] = perf_counter_ns() - start
    codes[label] = result.returncode
    diagnostics = stderr.read_text(encoding="utf-8")
    # Windows sandboxes can deny access to the system certificate store.
    if os.name == "nt" and label.startswith("godot"):
        diagnostics = "".join(
            line for line in diagnostics.splitlines(keepends=True)
            if line != CERTIFICATES + "\n"
        )
    wrong = len(reported(diagnostics)) != errors if errors else errors == 0 and "ERROR:" in diagnostics
    if checked and (result.returncode != code or wrong):
        raise SystemExit(f"{label}: exit code {result.returncode}\n{diagnostics}")
    return stdout.read_text(encoding="utf-8")


def written(name, script, tmp, env, errors=0):
    """A copy of a project, where Godot ran the script that writes binary files.

    Without its main scene, a project can have errors: None accepts them, as the
    comparison that follows needs every file.
    """
    project = shutil.copytree(HERE / name, tmp / f"{script.stem}-{name}", ignore=shutil.ignore_patterns(".godot"))
    shutil.copy(script, project)
    run(f"godot-write-{project.name}",
        [env["GODOT_EXE"], "--headless", "--no-header", "--path", project, "--script", script.name], env, errors=errors)
    (project / script.name).unlink()
    return project


def compare(label, project, value, env):
    frames = FRAMES.get(re.sub("^(export|game)-", "", label), [])
    code = EXIT_CODES.get(label, 0)
    errors = ERRORS.get(label, 0)
    args = ["--path", project, *frames, "--", value]
    quit = [] if frames else ["--quit"]
    place = ["--main-pack", *args[1:]] if Path(project).is_file() else args
    godot = [env["GODOT_EXE"], "--headless", "--no-header", *quit, *place]
    # Every difference is told at once: a system that only CI has takes one run to fix.
    expected = run(f"godot-{label}", godot, env, checked=False)
    actual = run(f"engine-{label}", [ENGINE, *args], env, checked=False)
    if not expected.strip():
        raise SystemExit(f"{label}: empty oracle trace")
    theirs, ours = (reported((LOGS / f"{runtime}-{label}.stderr.log").read_text(encoding="utf-8"))
                    for runtime in ("godot", "engine"))
    if os.name == "nt":
        theirs = [line for line in theirs if line != CERTIFICATES]
    if not errors:
        # The warnings of a project that expects nothing are not part of its contract.
        theirs, ours = ([line for line in lines if not line.startswith("WARNING: ")] for lines in (theirs, ours))
    wrong = []
    for kind, one, other in (("trace", expected.splitlines(), actual.splitlines()), ("error", theirs, ours)):
        if one != other:
            diff = difflib.unified_diff(one, other, fromfile="Godot", tofile="GDSuite Engine", lineterm="")
            wrong += [f"{label}: {kind} mismatch", *diff]
    if len(theirs) != errors:
        wrong += [f"{label}: Godot gives {len(theirs)} errors instead of {errors}", *theirs]
    if codes[f"godot-{label}"] != code or codes[f"engine-{label}"] != code:
        wrong.append(f"{label}: exit codes {codes[f'godot-{label}']} and {codes[f'engine-{label}']} instead of {code}")
    if wrong:
        # What stopped a runtime is not always an error that is compared.
        last = (LOGS / f"engine-{label}.stderr.log").read_text(encoding="utf-8").splitlines()[-5:]
        raise SystemExit("\n".join([*wrong, f"{label}: the engine ended with", *last]))
    print(f"{label}: matched {len(expected.splitlines())} lines and {errors} errors")
    passed[label] = len(expected.splitlines())
    return expected


def game(name, tmp, env, mode=2):
    """The PCK that Godot's editor exports, with scripts compressed (2) or not (1)."""
    project = tmp / f"game-{name}"
    if not project.exists():
        shutil.copytree(HERE / name, project, ignore=shutil.ignore_patterns(".godot"))
    (project / "export_presets.cfg").write_text(f"""[preset.0]
name="pack"
platform="Linux"
runnable=false
export_filter="all_resources"
include_filter=""
exclude_filter=""
export_path=""
script_export_mode={mode}
[preset.0.options]
""", encoding="utf-8")
    pack = tmp / f"{name}-{mode}.pck"
    # The editor says what it thinks of scripts that are wrong on purpose.
    run(f"godot-export-{name}-{mode}", [env["GODOT_EXE"], "--headless", "--path", project, "--export-pack", "pack", pack],
        env, checked=False)
    if not pack.is_file():
        raise SystemExit(f"{name}: Godot exported nothing")
    return pack


def games(tmp, env):
    """Both runtimes run what Godot exports, as its first versions did and as part of a program."""
    exported = game("exported", tmp, env)
    compare("game-exported", exported, "0", env)
    compare("game-tokens", game("exported", tmp, env, 1), "0", env)
    for name in ("scenes", "errors"):
        compare(f"game-{name}", game(name, tmp, env), "0", env)
    contents = exported.read_bytes()
    base, directory = struct.unpack_from("<QQ", contents, 24)
    # The directory came first, and its paths had their scheme.
    names, at = bytearray(contents[directory:directory + 4]), directory + 4
    while at < len(contents):
        size = struct.unpack_from("<I", contents, at)[0]
        path = b"res://" + contents[at + 4:at + 4 + size].rstrip(b"\0")
        names += struct.pack("<I", len(path)) + path + contents[at + 4 + size:at + 40 + size]
        at += 40 + size
    old = tmp / "old.pck"
    old.write_bytes(struct.pack("<4s5IQ64x", b"GDPC", 2, 4, 0, 0, 0, 96 + len(names)) + names + contents[base:directory])
    compare("game-old", old, "0", env)
    program = tmp / "program.exe"
    program.write_bytes(b"not a real program" + contents + struct.pack("<Q4s", len(contents), b"GDPC"))
    compare("game-program", program, "0", env)


def saving(tmp, env):
    """Both runtimes save the same resources. Their files are the same, and each reads those of the other."""
    runtimes = {"godot": [env["GODOT_EXE"], "--headless", "--no-header", "--quit"], "engine": [ENGINE]}
    traces, files, folders = {}, {}, {}

    def same(label, found):
        theirs, ours = found["godot"], found["engine"]
        if ours != theirs:
            diff = difflib.unified_diff(theirs, ours, fromfile="Godot", tofile="GDSuite Engine", lineterm="")
            raise SystemExit(f"{label}: mismatch\n" + "\n".join(diff))

    def trace(runtime, label, project, home, count):
        home = dict(env, **{name: str(home) for name in (
            "APPDATA", "LOCALAPPDATA", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME")})
        name = f"{runtime}-{label}"
        lines = run(name, [*runtimes[runtime], "--path", project, "--", label], home, errors=count).splitlines()
        errors = reported((LOGS / f"{name}.stderr.log").read_text(encoding="utf-8"))
        return lines + [line for line in errors if line != CERTIFICATES]

    for runtime in runtimes:
        project = shutil.copytree(HERE / "saving", tmp / f"saving-{runtime}", ignore=shutil.ignore_patterns(".godot"))
        home = tmp / f"home-{runtime}"
        home.mkdir()
        folders[runtime] = project, home
        traces[runtime] = trace(runtime, "saving", project, home, 36)
        users = [folder for folder in home.rglob("app_userdata") if folder.is_dir()]
        if len(users) != 1:
            raise SystemExit(f"{runtime}: expected one folder for user://, got {users}")
        files[runtime] = {
            path.relative_to(root).as_posix(): path.read_bytes() for root in (project, users[0])
            for path in root.rglob("*") if path.is_file() and not {".godot", "logs"} & set(path.parts)}
    same("saving", traces)
    same("saving", {runtime: sorted(found) for runtime, found in files.items()})
    for name, theirs in files["godot"].items():
        ours, stem = files["engine"][name], Path(name).stem
        if theirs[:4] == b"RSCC":
            # Another compressor: the blocks differ, but not their count nor the size of the content.
            theirs, ours = theirs[:16], ours[:16]
        elif stem in ("made", "space", "scene_inside"):
            # The numbers of new nodes are random.
            if name.endswith((".scn", ".res")):
                theirs, ours = len(theirs), len(ours)
            else:
                number = rb"(unique_id=|(?:parent_id_path=|\"node_ids\": )PackedInt32Array\()[-\d, ]+"
                theirs, ours = (re.sub(number, rb"\1", text) for text in (theirs, ours))
        if theirs != ours:
            raise SystemExit(f"saving: {name} differs from the file of Godot")
    print(f"saving: matched {len(traces['godot'])} lines and {len(files['godot'])} files")
    passed["saving"] = len(traces["godot"])
    other = {"godot": "engine", "engine": "godot"}
    reads = {runtime: trace(runtime, "reading", *folders[other[runtime]], 6) for runtime in runtimes}
    # Each one reads the random numbers that the other gave.
    ids = re.compile(r'("node_ids": 30 PackedInt32Array\()[-\d, ]+')
    reads = {runtime: [ids.sub(r"\1", line) for line in lines] for runtime, lines in reads.items()}
    same("reading", reads)
    print(f"reading: matched {len(reads['godot'])} lines")
    passed["reading"] = len(reads["godot"])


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
    passed[label] = len(expected.splitlines())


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
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp, ThreadPoolExecutor(3) as pool:
        env = dict(os.environ, APPDATA=tmp, LOCALAPPDATA=tmp, XDG_DATA_HOME=tmp,
                   XDG_CONFIG_HOME=tmp, XDG_CACHE_HOME=tmp)
        build = run("godot-version", [env["GODOT_EXE"], "--version"], env).strip()
        if build != BUILD:
            raise SystemExit(f"expected {BUILD}, got {build!r}")
        apart = [pool.submit(games, Path(tmp), env)]
        apart += [pool.submit(compare, name, HERE / name, "0", env) for name in APART]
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
        changed = shutil.copytree(HERE / "mutations", Path(tmp) / "changed",
                                  ignore=shutil.ignore_patterns(".godot"))
        carrier = changed / "carrier.gd"
        script_text = carrier.read_text(encoding="utf-8")
        # Reverse synchronous handlers and queue deletion twice.
        carrier.write_text(script_text.replace("connect(report)", "connect(TEMP)")
                           .replace("connect(shift)", "connect(report)")
                           .replace("connect(TEMP)", "connect(shift)")
                           .replace("queue_free()", "queue_free()\n\tqueue_free()"), encoding="utf-8")
        reordered = compare("mutations-edited", changed, "3", env)
        if "report (-10.0, 7.0) (1.0, 10.0) false" not in reordered:
            raise SystemExit("signal edits did not reach the trace")
        compare("core", HERE / "core", "0", env)
        replay(tmp, env, HERE / "relay", "relay")
        imported_replay(Path(tmp) / "import", env)
        traces = {label: compare(label, HERE / label, "0", env) for label in FRAMES if label not in ("binary", "input")}
        compare("binary", written("binary", HERE / "binary/make.gd", Path(tmp), env), "0", env)
        # What Godot's export does to text scenes changes nothing for a project.
        exported = {name: written(name, HERE / "binary/export.gd", Path(tmp), env, None) for name in ("scenes", "changing")}
        for name, folder in exported.items():
            if list(folder.glob("*.tscn")) or compare(f"export-{name}", folder, "0", env) != traces[name]:
                raise SystemExit(f"{name}: the exported project differs from its source")
        for label, folder, source, frames in (
                ("pack", project, positive, []),
                ("pack-scenes", HERE / "scenes", traces["scenes"], FRAMES["scenes"]),
                ("pack-export-scenes", exported["scenes"], traces["scenes"], FRAMES["scenes"])):
            pack = Path(tmp) / f"{label}.pck"
            run(f"engine-export-{label}", [ENGINE, "--export-pack", folder, pack], env)
            packed = run(f"godot-{label}", [env["GODOT_EXE"], "--headless", "--no-header", *(frames or ["--quit"]),
                         "--main-pack", pack, "--", "3"], env)
            actual = run(f"engine-{label}", [ENGINE, "--path", pack, *frames, "--", "3"], env)
            if packed != source or actual != packed:
                raise SystemExit(f"{label}: packed trace differs from source project")
            print(f"{label}: matched source and packed traces")
            passed[label] = len(packed.splitlines())
        # A pack has no folder to name, nor the override.cfg of its source.
        for name, value in (("settings", []), ("files", ["--", "pack"])):
            label = f"pack-{name}"
            pack = Path(tmp) / f"{name}.pck"
            run(f"engine-export-{label}", [ENGINE, "--export-pack", HERE / name, pack], env)
            args = [pack, *FRAMES.get(name, []), *value]
            packed = run(f"godot-{label}", [env["GODOT_EXE"], "--headless", "--no-header", "--main-pack", *args],
                         env, errors=ERRORS[label])
            if run(f"engine-{label}", [ENGINE, "--path", *args], env, errors=ERRORS[label]) != packed:
                raise SystemExit(f"{label}: trace mismatch")
            passed[label] = len(packed.splitlines())
        compare("export-settings", written("settings", HERE / "binary/settings.gd", Path(tmp), env, None), "0", env)
        compare("loopback", HERE / "loopback", "0", env)
        saving(Path(tmp), env)
        for case in apart:
            case.result()
        # Last and alone: Godot measures the velocity of the mouse with the real time.
        compare("input", HERE / "input", "0", env)
        if passed.keys() != CASES.keys():
            raise SystemExit("incomplete case inventory")


if __name__ == "__main__":
    LOGS.mkdir(parents=True, exist_ok=True)
    report("running")
    try:
        main()
    except BaseException:
        report("failed")
        raise
    report("passed")
