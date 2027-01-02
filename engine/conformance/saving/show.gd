extends RefCounted
## Writes resources and nodes with what they hold, and the same number for the
## same resource.

static var seen := []

static func text(value, depth := 0) -> String:
	if value is Resource and not value is Script:
		if value in seen:
			return "the resource %d" % seen.find(value)
		seen.append(value)
		var found := "%s %d at %s" % [value.get_class(), seen.size() - 1, value.resource_path]
		for property in value.get_property_list():
			if property.usage & PROPERTY_USAGE_STORAGE and not property.name.begins_with("resource_"):
				found += "\n" + "  ".repeat(depth + 1) + property.name + " = " + text(value.get(property.name), depth + 1)
		return found
	if value is Script:
		return "script " + value.resource_path
	if value is Array:
		return "%s of %d %s" % [value.size(), value.get_typed_builtin(), "[" + ", ".join(value.map(func(item): return text(item, depth + 1))) + "]"]
	if value is Dictionary:
		var parts := []
		for key in value:
			parts.append(text(key, depth + 1) + ": " + text(value[key], depth + 1))
		return "%d %d {%s}" % [value.get_typed_key_builtin(), value.get_typed_value_builtin(), ", ".join(parts)]
	if value is Object:
		return value.get_class()
	return "%d %s" % [typeof(value), var_to_str(value)]

static func show(title: String, value):
	seen.clear()
	print(title, ": ", text(value))

static func tree(node: Node, depth := 0):
	var groups := ["kept", "lost", "deep", "marked", "zoo", "ant"].filter(node.is_in_group)
	print("  ".repeat(depth), node.name, " ", node.get_class(), " ", node.scene_file_path, " ", groups, " ",
		node.owner.name if node.owner else &"", " ", node.unique_name_in_owner, " ", node.process_mode)
	if node is Node2D:
		print("  ".repeat(depth), "at ", node.position)
	if node.get_script():
		print("  ".repeat(depth), "holds ", node.target.name if node.target else &"", " ", node.crowd.size(), " ", node.speed, " ",
			node.item != null)
	for child in node.get_children():
		tree(child, depth + 1)
