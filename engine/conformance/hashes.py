"""Write engine/src/gdscript/extension/hashes.txt: what extensions ask functions by.

    python hashes.py 4.1.json 4.2.json ...

GODOT_EXE is the pinned build. The files are the extension_api.json of older versions, from
the branches of godot-cpp or `--dump-extension-api`. Extensions built for these ask for
methods as they were then. Each line is a function with its hashes:

    sin 2140049587                          of a built-in type or a utility function
    Node.add_child 3070154285=              an older hash for the arguments of today
    Node.set_name 83702148:void(String)     older types, which convert to those of today
    Control.method 1234                     a signature that the engine doesn't take
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from compare import HERE

HASHES = HERE.parent / "src/gdscript/extension/hashes.txt"
TEXTS = {"String", "StringName"}
# What `*.compat.inc` does for these isn't to add the default values of today.
OTHERWISE = {
    "AnimationMixer._post_process_key_value",
    "AnimationNodeBlendSpace1D.add_blend_point", "AnimationNodeBlendSpace2D.add_blend_point",
    "Image.compress", "Image.compress_from_channels",
    "RenderSceneBuffersRD.get_color_layer", "RenderSceneBuffersRD.get_color_texture",
    "RenderSceneBuffersRD.get_depth_layer", "RenderSceneBuffersRD.get_depth_texture",
    "RenderSceneBuffersRD.get_velocity_layer", "RenderSceneBuffersRD.get_velocity_texture",
    "RichTextLabel.add_image", "RichTextLabel.update_image",
    "TextServer.shaped_text_get_word_breaks",
}


def signature(method):
    args = [a["type"] for a in method.get("arguments", [])]
    return method.get("return_value", {}).get("type", "void"), args


def is_same(old, new):
    """Whether a value of the old type is one of the new type for the engine."""
    numbers = ("enum::", "bitfield::")
    return (old == new or {old, new} <= TEXTS
            or all(t == "int" or t.startswith(numbers) for t in (old, new)))


def older(name, hash, old, method):
    if old is None or name in OTHERWISE:
        return str(hash)
    (ret, args), (now, wanted) = old, signature(method)
    if (ret, args) == (now, wanted):
        return f"{hash}="
    added = method.get("arguments", [])[len(args):]
    if (len(args) > len(wanted) or not (ret == "void" or is_same(ret, now))
            or not all(map(is_same, args, wanted))
            or not all("default_value" in a for a in added)):
        return str(hash)
    return f"{hash}:{ret}({','.join(args)})"


def dump():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        env = dict(os.environ, APPDATA=folder, LOCALAPPDATA=folder)
        subprocess.run([os.environ["GODOT_EXE"], "--headless", "--dump-extension-api"], cwd=folder,
                       env=env, check=True, timeout=60, capture_output=True)
        return json.loads((Path(folder) / "extension_api.json").read_text(encoding="utf-8"))


def main():
    known = {}
    for path in sys.argv[1:]:
        for c in json.loads(Path(path).read_text(encoding="utf-8"))["classes"]:
            for m in c.get("methods", []):
                known[c["name"], m["name"], m.get("hash")] = signature(m)
    api = dump()
    lines = [f"{f['name']} {f['hash']}" for f in api["utility_functions"]]
    for c in api["builtin_classes"]:
        for m in c.get("methods", []):
            all_of = [m["hash"], *m.get("hash_compatibility", [])]
            lines.append(f"{c['name']}.{m['name']} {' '.join(map(str, all_of))}")
    for c in api["classes"]:
        for m in c.get("methods", []):
            name = f"{c['name']}.{m['name']}"
            old = [older(name, h, known.get((c["name"], m["name"], h)), m)
                   for h in m.get("hash_compatibility", []) if h != m["hash"]]
            if old:
                lines.append(f"{name} {' '.join(old)}")
    HASHES.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
