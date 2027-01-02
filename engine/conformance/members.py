"""Write engine/src/gdscript/members.tres: what Godot's ClassDB knows of each class.

GODOT_EXE is the pinned build. The classes come in the order Godot registers them,
and their members in Godot's order. Each line is a member:

    class = [parent, can be instantiated, API type, is exposed]
    property = [setter, getter, name, type, hint, hint_string, usage, class_name]
    method = [name, id, hash, flags, return, arguments, default values]
    enum = [name, is a bit field, names of its constants]
    constant = [name, value, enum]
    default = [property, value]
    set = [property, value]

A return value and an argument are written as a property without accessors. What ends
a property and has its default value is left out. The methods scripts can only define
come apart, as Godot lists those of every class after the others.

A default value is only written where it differs from that of the class it inherits.
Those of an abstract class are for those that inherit it. Godot only gives it the values
its code sets, in the "set" lines.
nil is a null object, and a value that is another object is left out. "default = []" stands for a class whose default
values can't be written: a singleton has those of the machine, and some classes report
an error when Godot makes one to read them.

conformance/gdscript/classdb.gd and members.gd compare what the engine makes from this file.
"""

import os
from pathlib import Path
import subprocess
import tempfile

from compare import HERE

MEMBERS = HERE.parent / "src/gdscript/members.tres"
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

func line(value: Variant) -> String:
	if typeof(value) == TYPE_ARRAY and not value.is_typed():
		return "[%s]" % ", ".join(value.map(line))
	if typeof(value) == TYPE_DICTIONARY:
		# var_to_str sorts the keys.
		assert(not value.is_typed())
		return "{%s}" % ", ".join(value.keys().map(func(key): return line(key) + ": " + line(value[key])))
	if typeof(value) == TYPE_OBJECT:
		assert(not value)
		return "nil"
	if typeof(value) == TYPE_FLOAT and str_to_var(var_to_str(value)) != value:
		return JSON.stringify(value, "", true, true)
	return var_to_str(value).replace("\\n", " ")

# Godot prints an error when it makes one of these, or stops its own physics server.
const REFUSED: Array[String] = ["AwaitTweener", "CallbackTweener", "FramebufferCacheRD",
		"IntervalTweener", "MethodTweener", "OpenXRRenderModelManager", "PhysicsServer2DExtension",
		"PhysicsServer3DExtension", "PropertyTweener", "RenderingDevice", "SubtweenTweener", "Tween",
		"UniformSetCacheRD", "WebRTCPeerConnection"]
var defaults := {}

func has_defaults(name: StringName) -> bool:
	return ClassDB.can_instantiate(name) and not Engine.has_singleton(name) and name not in REFUSED

func default_lines(name: StringName, parent: StringName) -> PackedStringArray:
	var out := PackedStringArray()
	var of := name
	if Engine.has_singleton(name) or name in REFUSED:
		out.append("default = []")
		return out
	if not has_defaults(name):
		for p in ClassDB.class_get_property_list(name):
			var value: Variant = ClassDB.class_get_property_default_value(name, p.name)
			if typeof(value) != TYPE_NIL:
				out.append("set = " + line([p.name, value]))
		# Only what most classes that inherit it have: it has no value of its own.
		var heirs := Array(ClassDB.get_inheriters_from_class(name)).filter(has_defaults)
		if heirs.is_empty():
			return out
		of = heirs[0]
	while parent and parent not in defaults:
		parent = ClassDB.get_parent_class(parent)
	var inherited: Dictionary = defaults.get(parent, {})
	var found := inherited.duplicate()
	var names := ClassDB.class_get_property_list(name).map(func(p): return p.name)
	if of == name:
		# An object can have more.
		var object: Object = ClassDB.instantiate(of)
		names.append_array(object.get_property_list().map(func(p): return p.name))
		if object is not RefCounted:
			object.free()
	for key: String in names + inherited.keys():
		var value: Variant = ClassDB.class_get_property_default_value(of, key)
		if typeof(value) != TYPE_NIL or key in inherited:
			found[key] = value
	for key: String in found:
		var value: Variant = found[key]
		if key in inherited and typeof(value) == typeof(inherited[key]) and value == inherited[key]:
			continue
		if typeof(value) == TYPE_OBJECT and value:
			out.append("default = " + line([key]))
		else:
			out.append("default = " + line([key, value]))
	defaults[name] = found
	return out

func _initialize() -> void:
	var out := PackedStringArray()
	var classes := PackedStringArray(["Object"]) + ClassDB.get_inheriters_from_class("Object")
	assert(classes.size() == ClassDB.get_class_list().size())
	for name in classes:
		out.append("\\n[%s]" % name)
		assert(ClassDB.is_class_enabled(name))
		var parent := ClassDB.get_parent_class(name)
		out.append("class = " + line([parent, ClassDB.can_instantiate(name),
				ClassDB.class_get_api_type(name), ClassDB.is_class_exposed(name)]))
		for p in ClassDB.class_get_property_list(name, true):
			var accessors := ["", ""]
			if not p.usage & (PROPERTY_USAGE_GROUP | PROPERTY_USAGE_SUBGROUP):
				accessors = [str(ClassDB.class_get_property_setter(name, p.name)),
						str(ClassDB.class_get_property_getter(name, p.name))]
			out.append("property = " + line(accessors + written(p)))
		var methods := ClassDB.class_get_method_list(name, true)
		# Those of the whole class are its own, then the inherited ones.
		var bound := 0
		while bound < methods.size() and ClassDB.class_has_method(name, methods[bound].name, true):
			bound += 1
		out.append_array(lines("method", methods.slice(0, bound)))
		out.append_array(lines("virtual", methods.slice(bound)))
		out.append_array(lines("signal", ClassDB.class_get_signal_list(name, true)))
		for of in ClassDB.class_get_enum_list(name, true):
			out.append("enum = " + line([of, ClassDB.is_class_enum_bitfield(name, of, true),
					Array(ClassDB.class_get_enum_constants(name, of, true))]))
		for constant in ClassDB.class_get_integer_constant_list(name, true):
			var of := ClassDB.class_get_integer_constant_enum(name, constant, true)
			var value := [constant, ClassDB.class_get_integer_constant(name, constant)]
			out.append("constant = " + line(value + ([str(of)] if of else [])))
		out.append_array(default_lines(name, parent))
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
                                 "-s", "res://members.gd", "--", written.as_posix()],
                                env=env, capture_output=True, timeout=120)
        if result.returncode or result.stderr or not written.is_file():
            raise SystemExit(result.stderr.decode("utf-8", "replace"))
        text = written.read_text(encoding="utf-8")
    MEMBERS.write_text("; Written by conformance/members.py from Godot 4.8-stable.\n" + text,
                       encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
