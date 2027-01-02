extends RefCounted
## What ClassDB knows of every class of Godot, and what it does with objects.

signal own

var mine := 1


func lists(name: StringName) -> void:
	for alone: bool in [false, true]:
		var methods := ClassDB.class_get_method_list(name, alone)
		var properties := ClassDB.class_get_property_list(name, alone)
		var signals := ClassDB.class_get_signal_list(name, alone)
		var enums := ClassDB.class_get_enum_list(name, alone)
		var constants := ClassDB.class_get_integer_constant_list(name, alone)
		print("  ", methods.size(), " methods ", methods.hash(), ", ", properties.size(), " properties ",
				properties.hash(), ", ", signals.size(), " signals ", signals.hash(), ", ", enums.size(),
				" enums ", hash(enums), ", ", constants.size(), " constants ", hash(constants))


func members(name: StringName) -> void:
	var found := []
	for p in ClassDB.class_get_property_list(name, true):
		found.append([p.name, ClassDB.class_get_property_setter(name, p.name),
				ClassDB.class_get_property_getter(name, p.name)])
	for m in ClassDB.class_get_method_list(name, true):
		found.append([m.name, ClassDB.class_has_method(name, m.name),
				ClassDB.class_get_method_argument_count(name, m.name)])
	for s in ClassDB.class_get_signal_list(name, true):
		found.append([s.name, ClassDB.class_has_signal(name, s.name), ClassDB.class_get_signal(name, s.name)])
	for e in ClassDB.class_get_enum_list(name, true):
		found.append([e, ClassDB.class_has_enum(name, e), ClassDB.is_class_enum_bitfield(name, e),
				ClassDB.class_get_enum_constants(name, e)])
	for c in ClassDB.class_get_integer_constant_list(name, true):
		found.append([c, ClassDB.class_has_integer_constant(name, c), ClassDB.class_get_integer_constant(name, c),
				ClassDB.class_get_integer_constant_enum(name, c)])
	print("  ", found.size(), " members ", found.hash())


## The classes whose default values the engine leaves out.
func has_defaults(name: StringName) -> bool:
	return not Engine.has_singleton(name) and name not in [&"AwaitTweener", &"CallbackTweener",
			&"FramebufferCacheRD", &"IntervalTweener", &"MethodTweener", &"OpenXRRenderModelManager",
			&"PhysicsServer2DExtension", &"PhysicsServer3DExtension", &"PropertyTweener", &"RenderingDevice",
			&"SubtweenTweener", &"Tween", &"UniformSetCacheRD", &"WebRTCPeerConnection"]


func classes() -> void:
	var names := ClassDB.get_class_list()
	print(names.size(), " classes")
	# Godot only registers a few others when it makes an object that uses them.
	for name in names:
		print(name, " ", hash(ClassDB.get_inheriters_from_class(name)))
	for name in names:
		print(name, " ", Engine.has_singleton(name), " < ", ClassDB.get_parent_class(name), " ", ClassDB.class_exists(name), " ",
				ClassDB.can_instantiate(name), " ", ClassDB.class_get_api_type(name), " ",
				ClassDB.is_class_enabled(name), " ", ClassDB.is_class_exposed(name))
		lists(name)
		members(name)
		if has_defaults(name):
			var values := []
			for p in ClassDB.class_get_property_list(name):
				values.append(ClassDB.class_get_property_default_value(name, p.name))
			print("  ", var_to_str(values), values.hash())
		if not ClassDB.can_instantiate(name) and name not in [&"Light2D", &"Viewport"]:
			print("  ", ClassDB.instantiate(name))


func samples() -> void:
	print(var_to_str(ClassDB.class_get_method_list("Node2D", true).slice(0, 3)))
	print(var_to_str(ClassDB.class_get_property_list("Node2D").slice(0, 3)))
	print(var_to_str(ClassDB.class_get_signal_list("Node").slice(0, 3)))
	print(var_to_str(ClassDB.class_get_signal("Node2D", "ready")))
	print(var_to_str(ClassDB.class_get_enum_list("Control")))
	print(var_to_str(ClassDB.class_get_enum_constants("Control", "ProcessMode")))
	print(var_to_str(ClassDB.class_get_integer_constant_list("SceneTree")))
	print(var_to_str(ClassDB.class_get_integer_constant_enum("Control", "PROCESS_MODE_INHERIT")))
	print(var_to_str(ClassDB.class_get_integer_constant_enum("Control", "PROCESS_MODE_INHERIT", true)))
	print(var_to_str(ClassDB.class_get_enum_list("Node2D", true)), var_to_str(ClassDB.get_parent_class("Object")))
	print(ClassDB.get_inheriters_from_class("CanvasItem"))
	print(var_to_str(ClassDB.class_get_property_default_value("Sprite2D", "texture")))
	print(typeof(ClassDB.class_get_property_default_value("Sprite2D", "texture")))
	print(ClassDB.is_parent_class("Sprite2D", "Node"), ClassDB.is_parent_class("Node", "Sprite2D"),
			ClassDB.is_parent_class("Nope", "Nope"), ClassDB.is_parent_class("GodotPhysicsServer2D", "Object"))
	for name in ["free", "_ready", "add_child", "ready", "position", "ProcessMode", "PROCESS_MODE_INHERIT", "", "nope"]:
		print(name, " ", ClassDB.class_has_method("Node2D", name), ClassDB.class_has_method("Node2D", name, true),
				ClassDB.class_has_signal("Node2D", name), ClassDB.class_has_enum("Node2D", name),
				ClassDB.class_has_integer_constant("Node2D", name), ClassDB.class_get_method_argument_count("Node2D", name),
				ClassDB.class_get_property_getter("Node2D", name), var_to_str(ClassDB.class_get_signal("Node2D", name)),
				ClassDB.class_get_enum_constants("Node2D", name), ClassDB.class_get_integer_constant("Node2D", name),
				ClassDB.class_get_property_default_value("Node2D", name))
	# A class_name or an inner class isn't there.
	print(ClassDB.class_exists("Part"), ClassDB.class_exists("Vector2"), ClassDB.class_exists("node"))


func unknown() -> void:
	var c := "Nope"
	print(var_to_str(ClassDB.get_parent_class(c)), ClassDB.can_instantiate(c), ClassDB.instantiate(c))
	print(ClassDB.is_class_enabled(c), ClassDB.is_class_exposed(c), ClassDB.class_get_api_type(c))
	print(ClassDB.get_inheriters_from_class(c), ClassDB.class_exists(c))
	print(ClassDB.class_get_method_list(c), ClassDB.class_get_property_list(c), ClassDB.class_get_signal_list(c))
	print(ClassDB.class_get_enum_list(c), ClassDB.class_get_integer_constant_list(c))
	print(ClassDB.class_get_enum_constants(c, "x"), ClassDB.class_has_enum(c, "x"), ClassDB.is_class_enum_bitfield(c, "x"))
	print(ClassDB.class_has_method(c, "x"), ClassDB.class_has_signal(c, "x"), ClassDB.class_has_integer_constant(c, "x"))
	print(ClassDB.class_get_signal(c, "x"), ClassDB.class_get_method_argument_count(c, "x"))
	print(ClassDB.class_get_integer_constant(c, "x"), var_to_str(ClassDB.class_get_integer_constant_enum(c, "x")))
	print(var_to_str(ClassDB.class_get_property_getter(c, "x")), var_to_str(ClassDB.class_get_property_setter(c, "x")))
	print(ClassDB.class_get_property_default_value(c, "x"), ClassDB.class_get_property_default_value(c, "y"))


func objects() -> void:
	var node: Node2D = ClassDB.instantiate("Node2D")
	print(node.get_class(), " ", node.position)
	var counted: Variant = ClassDB.instantiate(&"RefCounted")
	print(counted is RefCounted, " ", counted.get_reference_count())
	print(ClassDB.class_set_property(node, "position", Vector2(1, 2)), " ", node.position)
	print(ClassDB.class_set_property(node, "position", Vector2i(3, 4)), " ", node.position)
	print(ClassDB.class_set_property(node, "position", "no"), " ", node.position)
	print(ClassDB.class_set_property(node, "rotation", 2), " ", ClassDB.class_get_property(node, "rotation"))
	for name in ["nope", "add_child", "ready", "ProcessMode", "PROCESS_MODE_ALWAYS", "Transform", "multiplayer", "free", "script"]:
		print(name, " ", ClassDB.class_set_property(node, name, 1))
	for name in ["nope", "ProcessMode", "PROCESS_MODE_ALWAYS", "Transform", "script", "global_position"]:
		print(name, " ", var_to_str(ClassDB.class_get_property(node, name)))
	print(ClassDB.class_get_property(node, "add_child").get_method(), ClassDB.class_get_property(node, "free").get_method())
	print(ClassDB.class_get_property(node, "ready").get_name())
	print(ClassDB.class_get_property(null, "position"), ClassDB.class_set_property(null, "position", 1))
	node.free()
	# Only what the class of Godot has.
	print(ClassDB.class_get_property(self, "mine"), ClassDB.class_set_property(self, "mine", 2), mine)
	print(ClassDB.class_get_property(self, "own"))
	print(ClassDB.class_call_static("FileAccess", "file_exists", "res://nope.txt"))


class Part:
	pass


func renamed() -> void:
	# The names of Godot 3 still make objects, and that of an abstract class can be one.
	for name in ["Spatial", "Sprite", "KinematicBody2D", "Viewport", "Light2D", "AudioStreamSample", "CollisionObject",
			"VisualServer", "EditorSpatialGizmo", "TileMap"]:
		var object: Object = ClassDB.instantiate(name)
		print(name, " ", ClassDB.class_exists(name), ClassDB.is_class_enabled(name), " ",
				object.get_class() if object else "")
		if object is Node:
			object.free()


func test() -> void:
	samples()
	unknown()
	objects()
	classes()
	renamed()
