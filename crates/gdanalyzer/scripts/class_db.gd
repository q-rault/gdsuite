# Writes what ClassDB holds at run time, as JSON, for slim_api.py: the
# extension API leaves out internal members (`Control._set_position`), that
# scripts still see. In an empty folder with a project.godot:
#
#     godot --headless --path FOLDER --script class_db.gd -- class_db.json
#
# Methods are written as slim_api.py writes them.
extends SceneTree

# Titles in a property list.
const TITLES := PROPERTY_USAGE_GROUP | PROPERTY_USAGE_SUBGROUP | PROPERTY_USAGE_CATEGORY


func _init() -> void:
	var classes := {}
	for name in ClassDB.get_class_list():
		classes[name] = class_of(name)
	var file := FileAccess.open(OS.get_cmdline_user_args()[0], FileAccess.WRITE)
	file.store_string(JSON.stringify(classes))
	file.close()
	quit()


func class_of(name: String) -> Dictionary:
	var methods := {}
	var bound := []
	var types := {}
	for method in ClassDB.class_get_method_list(name, true):
		methods[method.name] = signature(method)
		if ClassDB.class_has_method(name, method.name, true):
			bound.append(method.name)
	for method in ClassDB.class_get_method_list(name):
		types[method.name] = type_name(method.return)
	var properties := {}
	for property in ClassDB.class_get_property_list(name, true):
		# An array's elements ("item_") have an entry without a type; its count
		# ("item_count") is a property.
		var elements: bool = property.usage & PROPERTY_USAGE_ARRAY and property.type == TYPE_NIL
		if not property.usage & TITLES and not elements:
			var getter := ClassDB.class_get_property_getter(name, property.name)
			var setter := ClassDB.class_get_property_setter(name, property.name)
			properties[property.name] = [
				types.get(getter, type_name(property).get_slice(",", 0)), setter.is_empty()
			]
	var enums := {}
	for enum_name in ClassDB.class_get_enum_list(name, true):
		enums[enum_name] = ClassDB.class_get_enum_constants(name, enum_name, true)
	return {
		"inherits": ClassDB.get_parent_class(name),
		"methods": methods,
		"bound": bound,
		"properties": properties,
		"signals": ClassDB.class_get_signal_list(name, true).map(func(s): return s.name),
		"constants": ClassDB.class_get_integer_constant_list(name, true),
		"enums": enums,
	}


func signature(method: Dictionary) -> Array:
	return [
		type_name(method.return),
		bool(method.flags & METHOD_FLAG_STATIC),
		method.args.map(type_name),
		method.default_args.size(),
		bool(method.flags & METHOD_FLAG_VARARG),
		bool(method.flags & METHOD_FLAG_VIRTUAL),
		method.args.map(func(a): return a.name),
	]


# A type's name in the extension API.
func type_name(info: Dictionary) -> String:
	if info.type == TYPE_ARRAY and info.hint == PROPERTY_HINT_ARRAY_TYPE:
		return "typedarray::" + info.hint_string
	if info.type == TYPE_DICTIONARY and info.hint == PROPERTY_HINT_DICTIONARY_TYPE:
		return "typeddictionary::" + info.hint_string
	if info.type == TYPE_INT and info.usage & PROPERTY_USAGE_CLASS_IS_ENUM:
		return "enum::" + info["class_name"]
	if info.type == TYPE_INT and info.usage & PROPERTY_USAGE_CLASS_IS_BITFIELD:
		return "bitfield::" + info["class_name"]
	if info["class_name"]:
		return info["class_name"]
	if info.type == TYPE_NIL:
		return "Variant" if info.usage & PROPERTY_USAGE_NIL_IS_VARIANT else "void"
	return type_string(info.type)
