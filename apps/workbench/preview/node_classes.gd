extends RefCounted
## What Godot knows of the classes of nodes in scenes it has not opened: their
## parents, their properties and default values, and the text of a new value.
## A node of each class is made alone, never in a tree, without its script.

const TEXTS := [TYPE_STRING, TYPE_STRING_NAME, TYPE_NODE_PATH]
const VECTORS := {TYPE_VECTOR2: "Vector2", TYPE_VECTOR2I: "Vector2i", TYPE_VECTOR3: "Vector3", TYPE_VECTOR3I: "Vector3i",
	TYPE_VECTOR4: "Vector4", TYPE_VECTOR4I: "Vector4i", TYPE_RECT2: "Rect2", TYPE_QUATERNION: "Quaternion", TYPE_COLOR: "Color"}
const EDITED := [TYPE_BOOL, TYPE_INT, TYPE_FLOAT, TYPE_STRING, TYPE_STRING_NAME, TYPE_NODE_PATH, TYPE_VECTOR2, TYPE_VECTOR2I,
	TYPE_VECTOR3, TYPE_VECTOR3I, TYPE_VECTOR4, TYPE_VECTOR4I, TYPE_RECT2, TYPE_QUATERNION, TYPE_COLOR]

var engine: Node

func _init(owner: Node) -> void:
	engine = owner

func _script(path: String) -> Script:
	return load(path) as Script if not path.is_empty() and ResourceLoader.exists(path) else null

func _parents(type: String, script: Script) -> Array[String]:
	var names: Array[String] = []
	while script:
		if not script.get_global_name().is_empty():
			names.append(str(script.get_global_name()))
		script = script.get_base_script()
	while not type.is_empty():
		names.append(type)
		type = ClassDB.get_parent_class(type)
	return names

## The property of a class or of its script, or {} when a scene never stores it.
func _property(node: Object, script: Script, name: String) -> Dictionary:
	for info in node.get_property_list():
		if str(info.name) == name and int(info.usage) & PROPERTY_USAGE_STORAGE:
			return {"info": info, "default": engine._property_default(node, name)}
	if script:
		for info in script.get_script_property_list():
			if str(info.name) == name and engine._script_variable(info):
				return {"info": info, "default": script.get_property_default_value(name), "script": true}
	return {}

func _text(value: Variant) -> Variant:
	return null if value is Object else var_to_str(value)

## Every class of node that a scene of the project may hold.
func list() -> void:
	var found := []
	for name: String in ["Node"] + Array(ClassDB.get_inheriters_from_class("Node")):
		if ClassDB.class_get_api_type(name) in [ClassDB.API_CORE, ClassDB.API_EXTENSION]:
			found.append({"name": name, "parent": "" if name == "Node" else str(ClassDB.get_parent_class(name)), "creatable": ClassDB.can_instantiate(name)})
	engine._report({"kind": "node_classes", "classes": found})

func describe(payload: Dictionary) -> void:
	var found := []
	for item: Dictionary in payload.items:
		var type := str(item["class"])
		var node: Object = ClassDB.instantiate(type) if ClassDB.can_instantiate(type) else null
		if not node is Node:
			if node and not node is RefCounted:
				node.free()
			found.append({"parents": [type], "values": {}})
			continue
		var script := _script(str(item.script))
		var values := {}
		for name: String in payload.properties:
			var property := _property(node, script, name)
			if not property.is_empty():
				values[name] = _text(property.default)
		found.append({"parents": _parents(type, script), "values": values})
		node.free()
	engine._report({"kind": "class_info", "request": int(payload.request), "classes": found})

func convert_values(payload: Dictionary) -> void:
	var answers := []
	var name := str(payload.property)
	for item: Dictionary in payload.items:
		var type := str(item["class"])
		var node: Object = ClassDB.instantiate(type) if ClassDB.can_instantiate(type) else null
		var script := _script(str(item.script))
		var property := _property(node, script, name) if node else {}
		if property.is_empty():
			answers.append({"error": "Cette propriété n’existe pas ici."})
		else:
			answers.append(_converted(node, name, property, item))
		if node:
			node.free()
	# The order of the stored properties, for where a new line goes.
	engine._report({"kind": "class_values", "request": int(payload.request), "values": answers})

func _converted(node: Object, name: String, property: Dictionary, item: Dictionary) -> Dictionary:
	var info: Dictionary = property.info
	var type := int(info.type)
	if not type in EDITED:
		return {"error": "Une propriété de ce type ne se modifie pas en lot."}
	var value: Variant = _value(type, str(item.text).strip_edges(), info)
	if value == null:
		return {"error": "Valeur invalide pour cette propriété."}
	if not property.has("script"):
		node.set(name, value)
		value = node.get(name)
	var default: Variant = str_to_var(str(item.base)) if item.base != null else property.default
	var order := []
	for entry in node.get_property_list():
		if int(entry.usage) & PROPERTY_USAGE_STORAGE:
			order.append(str(entry.name))
	var script := _script(str(item.script))
	if script:
		order.append("script")
		for entry in script.get_script_property_list():
			if engine._script_variable(entry):
				order.append(str(entry.name))
	return {"text": var_to_str(value), "omitted": engine._same_value(value, default), "order": order}

func _value(type: int, text: String, info: Dictionary) -> Variant:
	if type in TEXTS:
		var quoted: Variant = str_to_var(text) if text.begins_with("\"") or text.begins_with("&\"") or text.begins_with("^\"") else text
		return type_convert(quoted, type) if typeof(quoted) in TEXTS else null
	if type == TYPE_BOOL:
		return {"true": true, "false": false, "oui": true, "non": false}.get(text.to_lower())
	if type == TYPE_INT and int(info.hint) == PROPERTY_HINT_ENUM:
		var next := 0
		for choice in str(info.hint_string).split(","):
			var named := choice.split(":")
			if named.size() > 1:
				next = int(named[1])
			if named[0].strip_edges().to_lower() == text.to_lower():
				return next
			next += 1
	if type == TYPE_COLOR and (text.begins_with("#") or not Color.from_string(text, Color.TRANSPARENT).is_equal_approx(Color.TRANSPARENT)):
		return Color.html(text) if text.begins_with("#") and Color.html_is_valid(text) else (null if text.begins_with("#") else Color.from_string(text, Color.WHITE))
	if VECTORS.has(type) and not text.contains("("):
		text = "%s(%s)" % [VECTORS[type], text.replace(";", ",")]
	var value: Variant = str_to_var(text)
	if type == TYPE_FLOAT and value is int:
		value = float(value)
	if type == TYPE_INT and value is float and value == floorf(value):
		value = int(value)
	return value if typeof(value) == type else null
