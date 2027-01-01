"""Measure how much of Godot the engine covers and write coverage.json for the docs.

Every total comes from the pinned Godot: its GDScript tests, the API its binary
dumps, and its output for each script of LANGUAGE. --check fails when
coverage.json no longer matches the measurement.
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib

from compare import BUILD, CASES, ENGINE, HERE, TARGET
from language import LANGUAGE

ROOT = HERE.parents[1]
OUTPUT = HERE / "coverage.json"
TAG = "4.8-stable"
TESTS = "modules/gdscript/tests/scripts"
SUITES = ["parser/features", "analyzer/features", "runtime/features", "runtime/errors"]

# The first base class that matches gives a class its area.
AREAS = [
    ("User interface", ["Control", "Window", "CanvasLayer", "Theme", "StyleBox", "Font", "TextServer",
                        "ButtonGroup", "SyntaxHighlighter", "TreeItem", "TextLine", "TextParagraph"]),
    ("Physics", ["CollisionObject2D", "CollisionObject3D", "Joint2D", "Joint3D", "Shape2D", "Shape3D",
                 "CollisionShape2D", "CollisionShape3D", "CollisionPolygon2D", "CollisionPolygon3D",
                 "RayCast2D", "RayCast3D", "ShapeCast2D", "ShapeCast3D", "SoftBody3D", "SpringArm3D",
                 "PhysicsMaterial", "PhysicsServer2D", "PhysicsServer3D", "PhysicsDirectBodyState2D",
                 "PhysicsDirectBodyState3D", "PhysicsDirectSpaceState2D", "PhysicsDirectSpaceState3D",
                 "KinematicCollision2D", "KinematicCollision3D"]),
    ("Animation", ["AnimationMixer", "Animation", "AnimationLibrary", "AnimationNode", "Tween", "Tweener",
                   "AnimationNodeStateMachinePlayback", "SpriteFrames", "SkeletonModifier3D"]),
    ("Audio", ["AudioStream", "AudioStreamPlayback", "AudioStreamPlayer", "AudioStreamPlayer2D",
               "AudioStreamPlayer3D", "AudioListener2D", "AudioListener3D", "AudioServer", "AudioEffect",
               "AudioEffectInstance", "AudioBusLayout", "AudioSample", "AudioSamplePlayback"]),
    ("Navigation", ["AStar2D", "AStar3D", "AStarGrid2D", "NavigationServer2D", "NavigationServer3D",
                    "NavigationAgent2D", "NavigationAgent3D", "NavigationRegion2D", "NavigationRegion3D",
                    "NavigationLink2D", "NavigationLink3D", "NavigationObstacle2D", "NavigationObstacle3D",
                    "NavigationMesh", "NavigationPolygon"]),
    ("Networking", ["PacketPeer", "StreamPeer", "TCPServer", "SocketServer", "UDPServer", "HTTPClient",
                    "HTTPRequest", "MultiplayerAPI", "MultiplayerSpawner", "MultiplayerSynchronizer",
                    "ENetConnection", "IP", "TLSOptions", "DTLSServer", "WebRTCPeerConnection", "UPNP"]),
    ("Input", ["InputEvent", "Input", "InputMap", "Shortcut"]),
    ("Rendering and shaders", ["RenderingServer", "RenderingDevice", "Shader", "Material", "Texture", "Mesh",
                               "Environment", "Sky", "Image", "Viewport", "VisualShaderNode", "World3D",
                               "World2D", "CameraAttributes", "Compositor", "CompositorEffect",
                               "RenderData", "RenderSceneBuffers", "RenderSceneData"]),
    ("3D nodes", ["Node3D"]),
    ("2D nodes", ["CanvasItem"]),
    ("Nodes and scene tree", ["Node", "MainLoop", "PackedScene", "SceneState", "SceneTreeTimer"]),
    ("Files and system", ["FileAccess", "DirAccess", "OS", "Time", "DisplayServer", "ConfigFile", "JSON",
                          "XMLParser", "ZIPReader", "ZIPPacker", "PCKPacker", "ProjectSettings", "Engine"]),
    ("Objects and resources", ["Resource", "ClassDB", "ResourceLoader", "ResourceSaver", "Script"]),
]
CORE = {"Object", "RefCounted"}
OTHER = "Other services"

# What the passing cases observe in both engines: the class, its members and
# the scripts that use them. Members whose effect no case compares, such as
# drawing and sound, are left out.
VERIFIED = [
    ("Object", ["get_class", "is_class"], "core/values.gd"),
    ("Object", ["call_deferred", "is_queued_for_deletion"], "mutations/carrier.gd"),
    ("Node", ["name", "get_node", "get_child", "move_child", "reparent", "queue_free",
              "_enter_tree", "_ready", "_exit_tree"], "mutations/carrier.gd"),
    ("Node2D", ["position", "global_position"], "mutations/carrier.gd"),
    ("Node3D", ["position", "global_position"], "spatial/route.gd"),
    ("Resource", ["resource_name"], "core/badge.tres"),
    ("ClassDB", ["class_exists", "is_parent_class"], "core/values.gd"),
    ("OS", ["get_cmdline_user_args"], "node2d/motion.gd"),
    ("FileAccess", ["open", "store_string"], "relay/relay.gd"),
    ("Shader", ["get_mode"], "spatial/route.gd"),
    ("AStar3D", ["add_point", "connect_points", "get_id_path"], "spatial/route.gd"),
    ("PacketPeer", ["get_packet", "put_packet"], "loopback/packet.gd"),
    ("PacketPeerUDP", ["bind", "close", "get_local_port", "is_bound", "set_dest_address", "wait"],
     "loopback/packet.gd"),
]
BUILTIN_METHODS = [
    ("String", ["to_int"], "node2d/motion.gd"),
    ("Signal", ["connect", "emit"], "mutations/carrier.gd"),
    ("Rect2", ["has_point"], "relay/relay.gd"),
]
FUNCTIONS = [
    (["print", "var_to_bytes", "bytes_to_var"], "core/values.gd"),
    (["maxi", "mini", "str"], "relay/relay.gd"),
]


def count(items, passes):
    items = list(items)
    return {"passed": sum(map(passes, items)), "total": len(items)}


def check_used(names, source):
    text = (HERE / source).read_text(encoding="utf-8")
    missing = [name for name in names if name not in text]
    if missing:
        raise SystemExit(f"{source} doesn't use {missing}")


def members(cls):
    """Each property once, without the methods that read and write it."""
    properties = cls.get("properties", [])
    accessors = {p.get(key) for p in properties for key in ("getter", "setter")}
    return ({p["name"] for p in properties}
            | {m["name"] for m in cls.get("methods", []) if m["name"] not in accessors}
            | {s["name"] for s in cls.get("signals", [])})


def measure_api(api):
    classes = {c["name"]: c for c in api["classes"] if c["api_type"] == "core"}

    def bases(name):
        while name in classes:
            yield name
            name = classes[name].get("inherits")

    def area(name):
        if name in CORE:
            return "Objects and resources"
        chain = list(bases(name))
        # The closest base decides: a Viewport is rendering, a Window is UI.
        for base in chain:
            for title, roots in AREAS:
                if base in roots:
                    return title
        return OTHER

    verified = {}
    for name, used, source in VERIFIED:
        check_used(used, source)
        unknown = set(used) - members(classes[name])
        if unknown:
            raise SystemExit(f"Godot's {name} has no {sorted(unknown)}")
        verified.setdefault(name, set()).update(used)
    rows = {title: {"area": title, "classes": 0, "classes_used": 0, "members": 0, "members_verified": 0}
            for title in [*(title for title, _ in reversed(AREAS)), OTHER]}
    for name, cls in classes.items():
        row = rows[area(name)]
        row["classes"] += 1
        row["classes_used"] += name in verified
        row["members"] += len(members(cls))
        row["members_verified"] += len(verified.get(name, ()))

    builtins = {c["name"]: {m["name"] for m in c.get("methods", [])} for c in api["builtin_classes"]}
    for name, used, source in BUILTIN_METHODS:
        check_used(used, source)
        if set(used) - builtins[name]:
            raise SystemExit(f"Godot's {name} lacks one of {used}")
    functions = {f["name"] for f in api["utility_functions"]}
    for used, source in FUNCTIONS:
        check_used(used, source)
        if set(used) - functions:
            raise SystemExit(f"Godot lacks one of {used}")
    nodes = sorted(name for name, c in classes.items() if c["is_instantiable"] and "Node" in bases(name))
    return {
        "areas": list(rows.values()),
        "builtin_methods": {"passed": sum(len(used) for _, used, _ in BUILTIN_METHODS),
                            "total": sum(map(len, builtins.values()))},
        "functions": {"passed": sum(len(used) for used, _ in FUNCTIONS), "total": len(functions)},
    }, nodes


def project(folder, script=None, node="Node2D"):
    folder.mkdir()
    (folder / "project.godot").write_text(
        'config_version=5\n\n[application]\nconfig/name="Probe"\nrun/main_scene="res://world.tscn"\n',
        encoding="utf-8", newline="\n")
    scene = "[gd_scene format=3]\n\n"
    if script is not None:
        (folder / "probe.gd").write_text(script, encoding="utf-8", newline="\n")
        scene += '[ext_resource type="Script" path="res://probe.gd" id="1"]\n\n'
    scene += f'[node name="Probe" type="{node}"]\n'
    if script is not None:
        scene += 'script = ExtResource("1")\n'
    (folder / "world.tscn").write_text(scene, encoding="utf-8", newline="\n")
    return folder


def run(command, env, cwd=None):
    result = subprocess.run(command, env=env, cwd=cwd, capture_output=True, timeout=30)
    return (result.returncode, result.stdout.decode("utf-8", "replace").replace("\r\n", "\n"),
            result.stderr.decode("utf-8", "replace"))


def measure_language(tmp, env):
    results = []
    for index, (group, name, script) in enumerate(LANGUAGE):
        folder = project(tmp / f"language-{index}", script)
        code, expected, errors = run([env["GODOT_EXE"], "--headless", "--no-header", "--quit-after", "3",
                                      "--path", folder, "--", "0"], env)
        if code or not expected.strip() or "SCRIPT ERROR" in errors:
            raise SystemExit(f"Godot can't run {name!r}:\n{expected}{errors}")
        code, actual, _ = run([ENGINE, "--path", folder, "--", "0"], env)
        results.append({"group": group, "name": name, "passed": code == 0 and actual == expected})
    return results


def measure_tests(tmp, env):
    source = tmp / "godot-tests"
    git = ["git", "-c", "advice.detachedHead=false", "-c", "core.autocrlf=false"]
    subprocess.run([*git, "clone", "--quiet", "--depth", "1", "--filter=blob:none", "--sparse", "--branch", TAG,
                    "https://github.com/godotengine/godot", source], check=True, timeout=300)
    subprocess.run([*git, "-C", source, "sparse-checkout", "set", TESTS], check=True, timeout=300)
    report = tmp / "tests.json"
    subprocess.run(["cargo", "test", "--quiet", "--locked", "--manifest-path", "engine/Cargo.toml",
                    "--bin", "gdsuite-engine", "godot_test_coverage", "--", "--ignored"],
                   cwd=ROOT, check=True, timeout=600,
                   env=dict(os.environ, GODOT_TESTS=str(source / TESTS), GODOT_TESTS_REPORT=str(report)))
    passed = set(report.read_text(encoding="utf-8").splitlines())
    suites = []
    for suite in SUITES:
        folder = source / TESTS / suite
        cases = [f.relative_to(source / TESTS).with_suffix("").as_posix() for f in folder.rglob("*.out")]
        if not cases:
            raise SystemExit(f"no test in {suite}")
        suites.append({"suite": suite, **count(cases, passed.__contains__)})
    return suites


def measure():
    with tempfile.TemporaryDirectory(dir=TARGET, ignore_cleanup_errors=True) as folder:
        tmp = Path(folder)
        env = dict(os.environ, APPDATA=folder, LOCALAPPDATA=folder, XDG_DATA_HOME=folder,
                   XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=folder)
        build = run([env["GODOT_EXE"], "--version"], env)[1].strip()
        if build != BUILD:
            raise SystemExit(f"expected {BUILD}, got {build!r}")
        code, _, errors = run([env["GODOT_EXE"], "--headless", "--dump-extension-api"], env, cwd=tmp)
        if code:
            raise SystemExit(f"API dump failed: {errors}")
        api, nodes = measure_api(json.loads((tmp / "extension_api.json").read_text(encoding="utf-8")))
        loaded = [name for name in nodes
                  if run([ENGINE, "--path", project(tmp / f"node-{name}", node=name), "--", "0"], env)[0] == 0]
        return {
            "engine": tomllib.loads((ROOT / "engine/Cargo.toml").read_text(encoding="utf-8"))["package"]["version"],
            "godot": BUILD,
            "projects": len(CASES),
            "gdscript_tests": measure_tests(tmp, env),
            "language": measure_language(tmp, env),
            "nodes": {"loaded": loaded, "total": len(nodes)},
            "api": api,
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail when coverage.json is out of date")
    args = parser.parse_args()
    text = json.dumps(measure(), indent=2) + "\n"
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != text:
            (TARGET / "conformance" / "coverage.json").write_text(text, encoding="utf-8", newline="\n")
            raise SystemExit("coverage.json is out of date. Run python -B engine/conformance/coverage.py.\n" + text)
        print("coverage.json is up to date")
    else:
        OUTPUT.write_text(text, encoding="utf-8", newline="\n")
        print(text)


if __name__ == "__main__":
    main()
