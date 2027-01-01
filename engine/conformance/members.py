"""Write engine/src/gdscript/members.tres: what Godot's ClassDB lists of the classes the engine has.

GODOT_EXE is the pinned build. Each line is a member, in Godot's order:

    property = [name, type, hint, hint_string, usage, class_name]
    method = [name, id, hash, flags, return, arguments, default values]

A return value and an argument are written as a property. What ends a property and
has its default value is left out. The methods scripts can only define come apart,
as Godot lists those of every class after the others.

conformance/gdscript/members.gd compares the lists the engine makes from this file.
"""

import os
from pathlib import Path
import subprocess
import tempfile

from compare import HERE

MEMBERS = HERE.parent / "src/gdscript/members.tres"
# With the classes they inherit.
CLASSES = ["AStar3D", "AudioStreamPlayer2D", "AudioStreamWAV", "FileAccess", "GDScript", "Node2D",
           "Node3D", "PackedScene", "PacketPeerUDP", "SceneTree", "SceneTreeTimer", "Shader", "WeakRef"]
SCRIPT = """extends SceneTree

const DEFAULTS := [&"", 6, "", 0]

func written(p: Dictionary) -> Array:
	var line := [p.name, p.type, p.hint, p.hint_string, p.usage, p.class_name]
	for value: Variant in DEFAULTS:
		if line[-1] != value:
			break
		line.pop_back()
	return line

func lines(key: String, methods: Array[Dictionary]) -> PackedStringArray:
	var out := PackedStringArray()
	for m in methods:
		out.append(key + " = " + line([m.name, m.id, m.hash, m.flags, written(m.return),
				m.args.map(written), m.default_args]))
	return out

func line(value: Array) -> String:
	return var_to_str(value).replace("\\n", " ")

func _init() -> void:
	var classes: Array[String] = []
	for name in OS.get_cmdline_user_args().slice(1):
		while name and name not in classes:
			classes.append(name)
			name = ClassDB.get_parent_class(name)
	classes.sort()
	var out := PackedStringArray()
	for name in classes:
		out.append("\\n[%s]" % name)
		for p in ClassDB.class_get_property_list(name, true):
			out.append("property = " + line(written(p)))
		var methods := ClassDB.class_get_method_list(name, true)
		# Those of the whole class are its own, then the inherited ones.
		var bound := 0
		while bound < methods.size() and ClassDB.class_has_method(name, methods[bound].name, true):
			bound += 1
		out.append_array(lines("method", methods.slice(0, bound)))
		out.append_array(lines("virtual", methods.slice(bound)))
		out.append_array(lines("signal", ClassDB.class_get_signal_list(name, true)))
	FileAccess.open(OS.get_cmdline_user_args()[0], FileAccess.WRITE).store_string("\\n".join(out) + "\\n")
	quit()
"""


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        project = Path(folder)
        (project / "project.godot").write_text("config_version=5\n", encoding="utf-8")
        (project / "members.gd").write_text(SCRIPT, encoding="utf-8")
        written = project / "members.tres"
        env = dict(os.environ, APPDATA=folder, LOCALAPPDATA=folder, XDG_DATA_HOME=folder,
                   XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=folder)
        result = subprocess.run([env["GODOT_EXE"], "--headless", "--no-header", "--path", project,
                                 "-s", "res://members.gd", "--", written.as_posix(), *CLASSES],
                                env=env, capture_output=True, timeout=60)
        if result.returncode or b"SCRIPT ERROR" in result.stderr or not written.is_file():
            raise SystemExit(result.stderr.decode("utf-8", "replace"))
        text = written.read_text(encoding="utf-8")
    MEMBERS.write_text("; Written by conformance/members.py from Godot 4.8-stable.\n" + text,
                       encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
