"""Run projects with native extensions in Godot and in the engine, and compare what they print.

Build the engine and the extensions first. GODOT_EXE is the pinned build.
"""
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
TARGET = HERE / "target"
LOGS = TARGET / "logs"
BUILD = "4.8.stable.official.6b1d9928d"
SUFFIX = ".exe" if os.name == "nt" else ""
ENGINE = HERE.parent / f"target/debug/gdsuite-engine{SUFFIX}"
CERTIFICATES = "ERROR: Failed to read the root certificate store."
# The project, the library and where the project expects it.
PROJECTS = {
    "probe": (HERE / "project", "probe", "."),
    "bindings": (HERE / "bindings/project", "bindings", "bin"),
    "refusals": (HERE / "refusals", "probe", "."),
}
# What changes from one run to the next: identifiers of objects, the folder of the project
# and the words of the system.
VARYING = re.compile(r"(?<=#)-?\d+(?=>)|(?<=dynamic library: ).*(?=\. Error: )|(?<=\. Error: ).*"
                     r"|(?<=, error: ).*|(?<=in library ).*(?=/)")


def library(name):
    return f"{name}.dll" if os.name == "nt" else f"lib{name}.so"


def run(label, command, env):
    stdout = LOGS / f"{label}.stdout.log"
    stderr = LOGS / f"{label}.stderr.log"
    with stdout.open("wb") as out, stderr.open("wb") as err:
        code = subprocess.run(command, env=env, stdout=out, stderr=err, timeout=30).returncode
    errors = [VARYING.sub("...", line) for line in stderr.read_text(encoding="utf-8", errors="replace").splitlines()
              if "ERROR:" in line and line != CERTIFICATES]
    return code, stdout.read_text(encoding="utf-8"), errors


def stage(name, folder):
    """A copy of a project with its library, imported by Godot, which notes its extensions."""
    source, lib, place = PROJECTS[name]
    project = folder / name
    shutil.copytree(source, project)
    (project / place).mkdir(exist_ok=True)
    shutil.copyfile(TARGET / "debug" / library(lib), project / place / library(lib))
    # Godot crashes as it quits when the import itself finds the extension.
    (project / ".godot").mkdir()
    descriptors = sorted(f"res://{path.name}\n" for path in project.glob("*.gdextension"))
    (project / ".godot/extension_list.cfg").write_text("".join(descriptors), encoding="utf-8")
    env = environment(folder / f"{name}-data")
    code, _, errors = run(f"{name}.import", [os.environ["GODOT_EXE"], "--headless", "--no-header",
                                             "--import", "--path", project], env)
    if code or errors and name != "refusals":
        raise SystemExit(f"{name}: the import failed: {code} {errors}")
    return project, env


def environment(data):
    data.mkdir()
    return dict(os.environ, **{key: str(data) for key in
                               ["APPDATA", "LOCALAPPDATA", "XDG_DATA_HOME", "XDG_CONFIG_HOME",
                                "XDG_CACHE_HOME"]})


def compare(name, folder):
    project, env = stage(name, folder)
    frames = ["--no-header", "--fixed-fps", "60", "--quit-after", "10"]
    oracle = run(f"{name}.godot", [os.environ["GODOT_EXE"], "--headless", *frames,
                                   "--path", project], env)
    engine = run(f"{name}.engine", [ENGINE, "--path", project, *frames], env)
    # Without the list, the engine finds the extensions itself.
    (project / ".godot/extension_list.cfg").unlink()
    found = run(f"{name}.found", [ENGINE, "--path", project, *frames], env)
    oracle, engine, found = ((code, VARYING.sub("ID", out).splitlines(), errors)
                             for code, out, errors in (oracle, engine, found))
    if not oracle[1]:
        raise SystemExit(f"{name}: Godot printed nothing")
    for label, other in ("engine", engine), ("engine without the list", found):
        if other != oracle:
            for i, (a, b) in enumerate(zip(oracle[1] + [None], other[1] + [None])):
                if a != b:
                    raise SystemExit(f"{name}, {label}: line {i + 1}\nGodot:  {a}\nengine: {b}")
            raise SystemExit(f"{name}, {label}:\nGodot:  {oracle[0]} {oracle[2]}\n"
                             f"engine: {other[0]} {other[2]}")
    return f"{name}: matched {len(oracle[1])} lines"


def check_interface():
    """Whether interface.rs declares each function of the interface, if only to refuse it."""
    with tempfile.TemporaryDirectory(dir=TARGET, ignore_cleanup_errors=True) as folder:
        env = environment(Path(folder) / "data")
        subprocess.run([os.environ["GODOT_EXE"], "--headless", "--dump-gdextension-interface"],
                       cwd=folder, env=env, check=True, timeout=30, capture_output=True)
        header = (Path(folder) / "gdextension_interface.h").read_text(encoding="utf-8")
    wanted = set(re.findall(r"@name (\w+)", header))
    source = (HERE.parent / "src/gdscript/extension/interface.rs").read_text(encoding="utf-8")
    _, table = source.split("\ninterface! {", 1)
    made, refused = table.split("missing:", 1)
    made = set(re.findall(r"^    fn (\w+)\(", made, re.M))
    refused = set(re.findall(r"\w+", refused))
    if not wanted or made | refused != wanted:
        raise SystemExit(f"interface.rs differs from the interface: {(made | refused) ^ wanted}")
    return f"interface: {len(made)} of {len(wanted)} functions"


def main():
    LOGS.mkdir(parents=True, exist_ok=True)
    print(f"Logs in {LOGS}", flush=True)
    version = subprocess.run([os.environ["GODOT_EXE"], "--version"], capture_output=True,
                             text=True, timeout=15).stdout.strip()
    if version != BUILD:
        raise SystemExit(f"expected {BUILD}, got {version!r}")
    print(check_interface(), flush=True)
    with (tempfile.TemporaryDirectory(dir=TARGET, ignore_cleanup_errors=True) as folder,
          ThreadPoolExecutor() as pool):
        for line in pool.map(lambda name: compare(name, Path(folder)), PROJECTS):
            print(line, flush=True)


if __name__ == "__main__":
    main()
