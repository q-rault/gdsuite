## What Godot reads in a scene, one line for each node, in the order of the tree.
extends RefCounted

## The resources embedded in the scene, in the order of the tree: two nodes that share one say so.
static var known: Array[Resource] = []

static func lines(scene: Node) -> PackedStringArray:
	var out := PackedStringArray()
	known.clear()
	_node(scene, scene, out)
	known.clear()
	for node: Node in [scene] + scene.find_children("*", "", true, false):
		for info in node.get_signal_list():
			for link in node.get_signal_connection_list(info.name):
				var target := link.callable.get_object() as Node
				if link.flags & Object.CONNECT_PERSIST and target and (target == scene or scene.is_ancestor_of(target)) and _ours(node, scene):
					out.append("%s.%s -> %s.%s()" % [_path(node, scene), info.name, _path(target, scene), link.callable.get_method()])
	return out

static func _path(node: Node, scene: Node) -> String:
	return "." if node == scene else str(scene.get_path_to(node))

static func _ours(node: Node, scene: Node) -> bool:
	return node == scene or node.owner == scene

static func _node(node: Node, scene: Node, out: PackedStringArray) -> void:
	var line := "%s: %s" % [_path(node, scene), node.get_class()]
	if node != scene and not node.scene_file_path.is_empty():
		line += " de " + node.scene_file_path.get_file()
	var notes := PackedStringArray()
	if node.unique_name_in_owner:
		notes.append("%unique")
	for group in node.get_groups():
		if not str(group).begins_with("_"):
			notes.append("groupe " + group)
	if node is Node3D:
		if not node.position.is_zero_approx():
			notes.append("position " + _short(node.position))
		if not node.rotation.is_zero_approx():
			notes.append("rotation " + _short(node.rotation_degrees))
		if not node.scale.is_equal_approx(Vector3.ONE):
			notes.append("échelle " + _short(node.scale))
	for info in node.get_property_list():
		var name := str(info.name)
		if not int(info.usage) & PROPERTY_USAGE_STORAGE or name in ["unique_name_in_owner", "scene_file_path", "owner", "name", "multiplayer"]:
			continue
		# Said above, in degrees. A 2D node has them as plain properties.
		if node is Node3D and name in ["position", "rotation", "scale", "transform"]:
			continue
		var value: Variant = node.get(name)
		if value == null or value == node.property_get_revert(name) and node.property_can_revert(name) or value == ClassDB.class_get_property_default_value(node.get_class(), name):
			continue
		notes.append("%s %s" % [name, _short(value)])
	out.append(line + (" (%s)" % ", ".join(notes) if not notes.is_empty() else ""))
	for child in node.get_children():
		if _ours(child, scene) or node != scene and child.owner == node:
			if _ours(child, scene):
				_node(child, scene, out)

static func _short(value: Variant) -> String:
	if value is Vector3:
		return "(%s, %s, %s)" % [_number(value.x), _number(value.y), _number(value.z)]
	if value is float:
		return _number(value)
	if value is Resource:
		if not value.resource_path.is_empty() and not "::" in value.resource_path:
			return value.resource_path.get_file()
		if value in known:
			return "%s n°%d" % [value.get_class(), known.find(value) + 1]
		known.append(value)
		var said := "%s n°%d" % [value.get_class(), known.size()]
		var notes := PackedStringArray()
		for info in value.get_property_list():
			var name := str(info.name)
			var inside: Variant = value.get(name)
			if int(info.usage) & PROPERTY_USAGE_STORAGE and not name.begins_with("resource_") and name != "script" \
					and inside != null and inside != ClassDB.class_get_property_default_value(value.get_class(), name):
				notes.append("%s %s" % [name, _short(inside)])
		return said + (" {%s}" % ", ".join(notes) if not notes.is_empty() else "")
	return var_to_str(value)

static func _number(value: float) -> String:
	return str(snappedf(value, 0.001) + 0.0).trim_suffix(".0")
