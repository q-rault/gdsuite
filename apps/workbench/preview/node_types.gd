extends RefCounted
## The same node in another class, as Godot's « Change Type » makes it.

## Gives `copy` what the scene changed on `node`, for the properties both have.
## `value_of` tells the value of the scene, which the preview may hold back.
static func carry(node: Node, copy: Node, value_of: Callable) -> void:
	copy.name = node.name
	for info in node.get_property_list():
		var name := str(info.name)
		# The host keeps the script, the unique name and the metadata itself.
		if int(info.usage) & PROPERTY_USAGE_STORAGE == 0 or name in ["script", "unique_name_in_owner"] or name.begins_with("metadata/") or not name in copy:
			continue
		var value: Variant = value_of.call(node, name)
		if value != ClassDB.class_get_property_default_value(node.get_class(), name):
			copy.set(name, value)

## Why the script of a node cannot stay with this class, or "".
static func refusal(script: Script, type: String) -> String:
	if not script:
		return ""
	var base := script.get_instance_base_type()
	return "" if base == type or ClassDB.is_parent_class(type, base) else \
		"%s étend %s : un %s ne peut pas le garder. Détachez-le d’abord." % [script.resource_path.get_file(), base, type]

## The signals of a class that another one does not have.
static func lost_signals(from: String, to: String) -> Array:
	var kept := ClassDB.class_get_signal_list(to).map(func(entry: Dictionary) -> String: return str(entry.name))
	return ClassDB.class_get_signal_list(from).map(func(entry: Dictionary) -> String: return str(entry.name)).filter(func(name: String) -> bool: return not name in kept)
