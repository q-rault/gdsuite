extends RefCounted
## Lists and edits the settings of the project from the text of its
## `project.godot`, which the host sends: this process keeps the settings it
## started with. An edit answers with the entry as Godot writes it, and the
## host changes only that entry in the file.

## The host tells a setting from a property of a node by its name.
const PREFIX := "setting:"
## Settings of the engine come before this order, those of the project after.
const OWN_ORDER := 1 << 16
## These have their own tab, or their own place in Godot.
const NOT_LISTED := ["input", "autoload", "autoload_prepend", "editor_plugins", "importer_defaults", "shader_globals"]
const DEADZONE := 0.2
## The words Godot's editor does not only capitalize.
const SPELLED := {"2d": "2D", "3d": "3D", "aa": "AA", "bptc": "BPTC", "cpu": "CPU", "csg": "CSG", "d3d12": "D3D12", "dpi": "DPI", "etc2": "ETC2",
	"astc": "ASTC", "fps": "FPS", "fsr": "FSR", "fxaa": "FXAA", "gdscript": "GDScript", "gi": "GI", "gl": "GL", "gles": "GLES", "gles3": "GLES3",
	"gpu": "GPU", "gui": "GUI", "hdr": "HDR", "hidpi": "HiDPI", "html": "HTML", "ios": "iOS", "kb": "(KB)", "lod": "LOD", "lods": "LODs", "macos": "macOS",
	"mb": "(MB)", "msaa": "MSAA", "msdf": "MSDF", "openxr": "OpenXR", "rdo": "RDO", "rgb": "RGB", "s3tc": "S3TC", "sdf": "SDF", "sdfgi": "SDFGI", "smaa": "SMAA",
	"srgb": "sRGB", "ssao": "SSAO", "ssil": "SSIL", "ssl": "SSL", "taa": "TAA", "tcp": "TCP", "uastc": "UASTC", "ui": "UI", "url": "URL", "uv": "UV", "uv2": "UV2", "vram": "VRAM",
	"vrs": "VRS", "vsync": "V-Sync", "webrtc": "WebRTC", "xr": "XR"}

const MOUSE := ["", "Clic gauche", "Clic droit", "Clic du milieu", "Molette vers le haut", "Molette vers le bas",
	"Molette vers la gauche", "Molette vers la droite", "Souris, bouton 4", "Souris, bouton 5"]
const JOY_BUTTONS := ["A / Croix", "B / Rond", "X / Carré", "Y / Triangle", "Back / Select", "Guide / PS", "Start",
	"Appui stick gauche", "Appui stick droit", "LB / L1", "RB / R1", "Croix haut", "Croix bas", "Croix gauche", "Croix droite"]
const JOY_AXES := [["Stick gauche ←", "Stick gauche →"], ["Stick gauche ↑", "Stick gauche ↓"],
	["Stick droit ←", "Stick droit →"], ["Stick droit ↑", "Stick droit ↓"], ["", "LT / L2"], ["", "RT / R2"]]

## The place of each key on a Mac keyboard, whatever its layout prints on it.
const MAC_KEYS := {
	0: KEY_A, 1: KEY_S, 2: KEY_D, 3: KEY_F, 4: KEY_H, 5: KEY_G, 6: KEY_Z, 7: KEY_X, 8: KEY_C, 9: KEY_V, 10: KEY_SECTION, 11: KEY_B,
	12: KEY_Q, 13: KEY_W, 14: KEY_E, 15: KEY_R, 16: KEY_Y, 17: KEY_T, 18: KEY_1, 19: KEY_2, 20: KEY_3, 21: KEY_4, 22: KEY_6, 23: KEY_5,
	24: KEY_EQUAL, 25: KEY_9, 26: KEY_7, 27: KEY_MINUS, 28: KEY_8, 29: KEY_0, 30: KEY_BRACKETRIGHT, 31: KEY_O, 32: KEY_U,
	33: KEY_BRACKETLEFT, 34: KEY_I, 35: KEY_P, 36: KEY_ENTER, 37: KEY_L, 38: KEY_J, 39: KEY_APOSTROPHE, 40: KEY_K, 41: KEY_SEMICOLON,
	42: KEY_BACKSLASH, 43: KEY_COMMA, 44: KEY_SLASH, 45: KEY_N, 46: KEY_M, 47: KEY_PERIOD, 48: KEY_TAB, 49: KEY_SPACE, 50: KEY_QUOTELEFT,
	51: KEY_BACKSPACE, 53: KEY_ESCAPE, 54: KEY_META, 55: KEY_META, 56: KEY_SHIFT, 57: KEY_CAPSLOCK, 58: KEY_ALT, 59: KEY_CTRL,
	60: KEY_SHIFT, 61: KEY_ALT, 62: KEY_CTRL, 65: KEY_KP_PERIOD, 67: KEY_KP_MULTIPLY, 69: KEY_KP_ADD, 71: KEY_NUMLOCK,
	75: KEY_KP_DIVIDE, 76: KEY_KP_ENTER, 78: KEY_KP_SUBTRACT, 81: KEY_EQUAL, 82: KEY_KP_0, 83: KEY_KP_1, 84: KEY_KP_2, 85: KEY_KP_3,
	86: KEY_KP_4, 87: KEY_KP_5, 88: KEY_KP_6, 89: KEY_KP_7, 91: KEY_KP_8, 92: KEY_KP_9, 96: KEY_F5, 97: KEY_F6, 98: KEY_F7, 99: KEY_F3,
	100: KEY_F8, 101: KEY_F9, 103: KEY_F11, 105: KEY_F13, 106: KEY_F16, 107: KEY_F14, 109: KEY_F10, 111: KEY_F12, 113: KEY_F15,
	114: KEY_INSERT, 115: KEY_HOME, 116: KEY_PAGEUP, 117: KEY_DELETE, 118: KEY_F4, 119: KEY_END, 120: KEY_F2, 121: KEY_PAGEDOWN,
	122: KEY_F1, 123: KEY_LEFT, 124: KEY_RIGHT, 125: KEY_DOWN, 126: KEY_UP}

## engine.gd, which knows how the inspector shows and reads values.
var engine: Node
var config := ConfigFile.new()
var infos := {}

func _init(owner: Node) -> void:
	engine = owner

## `msaa_3d` is MSAA 3D, as Godot's editor writes it.
func _title(part: String) -> String:
	return " ".join(Array(part.capitalize().split(" ")).map(func(word: String) -> String: return SPELLED.get(word.to_lower(), word)))

func _read(payload: Variant) -> String:
	config = ConfigFile.new()
	if not payload is Dictionary or config.parse(str(payload.get("text", ""))) != OK:
		return "Godot ne peut pas lire project.godot. Vérifiez le fichier."
	if infos.is_empty():
		for info in ProjectSettings.get_property_list():
			var name := str(info.name)
			if "/" in name and ProjectSettings.get_order(name) < OWN_ORDER:
				infos[name] = info
	return ""

func _has(name: String) -> bool:
	return config.has_section_key(name.get_slice("/", 0), name.substr(name.find("/") + 1))

func _stored(name: String) -> Variant:
	return config.get_value(name.get_slice("/", 0), name.substr(name.find("/") + 1))

func _keys(section: String) -> PackedStringArray:
	return config.get_section_keys(section) if config.has_section(section) else PackedStringArray()

## A setting of the engine, or one that only the project has. `size.mobile`
## is `size` for some devices, with the same kind of value.
func _info(name: String) -> Dictionary:
	if infos.has(name):
		return infos[name]
	if not _has(name):
		return {}
	var base := name.get_slice(".", 0)
	var info: Dictionary = infos[base].duplicate() if infos.has(base) else \
		{"type": typeof(_stored(name)), "hint": PROPERTY_HINT_NONE, "hint_string": ""}
	info.name = name
	info.usage = PROPERTY_USAGE_DEFAULT
	return info

func _value(name: String, info: Dictionary) -> Variant:
	if not _has(name):
		return ProjectSettings.property_get_revert(name)
	var value: Variant = _stored(name)
	return value if typeof(value) == int(info.type) or int(info.type) == TYPE_NIL else type_convert(value, int(info.type))

func _is_choice(info: Dictionary) -> bool:
	return int(info.type) == TYPE_STRING and int(info.hint) == PROPERTY_HINT_ENUM

func _is_file(info: Dictionary) -> bool:
	return int(info.type) == TYPE_STRING and int(info.hint) in [PROPERTY_HINT_FILE, PROPERTY_HINT_FILE_PATH]

## The words a text setting may take, and the one it has.
func _choices(info: Dictionary, value: Variant) -> PackedStringArray:
	var words := str(info.hint_string).split(",")
	return words if str(value) in words else words + PackedStringArray([str(value)])

func _path(value: String) -> String:
	return ResourceUID.uid_to_path(value) if value.begins_with("uid://") and ResourceUID.has_id(ResourceUID.text_to_id(value)) else value

func list(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	var open: Array = payload.get("open", []) if payload.get("open") is Array else []
	var names := infos.keys()
	names.sort_custom(func(a: String, b: String) -> bool: return ProjectSettings.get_order(a) < ProjectSettings.get_order(b))
	for section in config.get_sections():
		if section.is_empty() or section in NOT_LISTED:
			continue
		for key in _keys(section):
			if not infos.has(section + "/" + key):
				names.append(section + "/" + key)
	var categories := {}
	for name: String in names:
		var info := _info(name)
		if name.get_slice("/", 0) in NOT_LISTED or not int(info.usage) & PROPERTY_USAGE_EDITOR:
			continue
		var parts := name.split("/")
		var category := "/".join(parts.slice(0, 2 if parts.size() > 2 else 1))
		if not categories.has(category):
			categories[category] = {"name": category, "section": _title(parts[0]),
				"title": _title(parts[1]) if parts.size() > 2 else "Général", "properties": []}
		categories[category].properties.append(_entry(name, info, parts, open))
	return {"categories": categories.values(), "actions": _actions(), "autoloads": _autoloads(), "inputs": _inputs()}

func _entry(name: String, info: Dictionary, parts: PackedStringArray, open: Array) -> Dictionary:
	var value: Variant = _value(name, info)
	var entry: Dictionary = engine._inspector_entry(info, value, true, "", "", PREFIX, open)
	var own := not infos.has(name)
	entry.label = _title(parts[-1])
	entry.group = " › ".join(Array(parts).slice(2, -1).map(_title)) if parts.size() > 3 else ""
	entry.advanced = not own and not int(info.usage) & PROPERTY_USAGE_EDITOR_BASIC_SETTING
	entry.removable = own
	var default: Variant = null if own else ProjectSettings.property_get_revert(name)
	var words := PackedStringArray()
	if _is_choice(info):
		words = _choices(info, value)
		entry.kind = "enum"
		entry.options = Array(words).map(func(word: String) -> Dictionary:
			return {"label": word if not word.is_empty() else "Par défaut", "value": words.find(word)})
		entry.value = words.find(str(value))
	elif _is_file(info):
		entry.value = _path(str(value))
		entry.droppable = true
	if not own and not engine._same_value(value, default) and entry.kind != "other":
		entry.revert = {"default": true}
	return entry

## One entry of the file, `key=value`, as Godot writes it.
func _written(name: String, value: Variant) -> String:
	var file := ConfigFile.new()
	file.set_value("section", name.substr(name.find("/") + 1), value)
	return file.encode_to_text().trim_prefix("[section]\n\n").trim_suffix("\n")

## The keys of a section in the order Godot writes them, with a new one.
func _order(name: String) -> Array:
	var section := name.get_slice("/", 0)
	var keys := Array(_keys(section))
	var place := {}
	for index in keys.size():
		place[keys[index]] = index
	var key := name.substr(name.find("/") + 1)
	if not place.has(key):
		place[key] = keys.size()
		keys.append(key)
	var rank := func(each: String) -> int:
		var full := section + "/" + each
		return ProjectSettings.get_order(full) if infos.has(full) else OWN_ORDER + int(place[each])
	keys.sort_custom(func(a: String, b: String) -> bool: return rank.call(a) < rank.call(b))
	return keys

## `value` null takes the entry off: the setting is at its default, or it goes.
func _change(name: String, value: Variant) -> Dictionary:
	if infos.has(name) and value != null and engine._same_value(value, ProjectSettings.property_get_revert(name)):
		value = null
	return {"changes": [{"name": name, "after": null if value == null else _written(name, value)}], "order": _order(name)}

func edit(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	var parts := str(payload.get("property", "")).trim_prefix(PREFIX).split(engine.CHAIN)
	var name := parts[0]
	var info := _info(name)
	var raw: Variant = payload.get("value")
	var invalid := {"error": "Valeur invalide pour ce réglage."}
	if info.is_empty():
		return {"error": "Ce réglage n’existe plus dans project.godot."}
	var type := int(info.type)
	if parts.size() > 1:
		var changed: Variant = engine._edit_collection(_value(name, info), type, Array(parts.slice(1)), raw, null)
		return invalid if changed == null else _change(name, changed)
	if engine._wants_default(raw) or (raw is Dictionary and raw.get("remove") == true and not infos.has(name)):
		return _change(name, null)
	var value: Variant = engine._field_value(type, raw, null)
	if _is_choice(info):
		var words := _choices(info, _value(name, info))
		value = words[int(raw)] if (raw is float or raw is int) and int(raw) >= 0 and int(raw) < words.size() else null
	elif _is_file(info) and value != null:
		value = str(value).strip_edges()
		if not value.is_empty() and not value.begins_with("res://") and not value.begins_with("uid://"):
			return {"error": "Entrez un chemin du projet, par exemple res://game.tscn."}
		# Godot keeps the file's id where it has one, so that the file can move.
		if int(info.hint) == PROPERTY_HINT_FILE and value.begins_with("res://"):
			value = ResourceUID.path_to_uid(value)
	return invalid if value == null else _change(name, value)

# The actions of the game.

func _printable(text: String) -> bool:
	return not Array(text.to_utf32_buffer().to_int32_array()).any(func(code: int) -> bool: return code < 32)

func _event_text(event: InputEvent) -> String:
	if event is InputEventKey:
		var shown := event.duplicate() as InputEventKey
		if shown.physical_keycode != KEY_NONE and shown.keycode == KEY_NONE:
			# What the user's keyboard prints on that key.
			var label := DisplayServer.keyboard_get_label_from_physical(shown.physical_keycode)
			shown.keycode = label if label != KEY_NONE else shown.physical_keycode
			shown.physical_keycode = KEY_NONE
		var name := shown.as_text()
		# A project from Godot 3 may still hold the codes of its keys.
		return name if not name.ends_with("+") and _printable(name) else "Touche inconnue (%d)" % event.keycode
	if event is InputEventMouseButton and event.button_index < MOUSE.size():
		return MOUSE[event.button_index]
	if event is InputEventJoypadButton and event.button_index < JOY_BUTTONS.size():
		return "Manette " + JOY_BUTTONS[event.button_index]
	if event is InputEventJoypadMotion and event.axis < JOY_AXES.size():
		return "Manette " + JOY_AXES[event.axis][1 if event.axis_value > 0.0 else 0]
	return event.as_text()

## What a list can add, for a mouse without that button or a joypad that is not plugged in.
func _inputs() -> Array:
	var inputs := []
	for index in range(1, MOUSE.size()):
		inputs.append({"label": MOUSE[index], "event": {"mouse": index}})
	for index in JOY_BUTTONS.size():
		inputs.append({"label": JOY_BUTTONS[index], "event": {"button": index}})
	for axis in JOY_AXES.size():
		for side in 2:
			if not JOY_AXES[axis][side].is_empty():
				inputs.append({"label": JOY_AXES[axis][side], "event": {"axis": axis, "value": side * 2 - 1}})
	return inputs

func _action(name: String) -> Variant:
	var full := "input/" + name
	var value: Variant = _stored(full) if _has(full) else (ProjectSettings.property_get_revert(full) if infos.has(full) else null)
	return value.duplicate() if value is Dictionary else null

func _actions() -> Array:
	# Those of the game first: the others are Godot's, for its menus and fields.
	var keys := Array(_keys("input"))
	var names := keys.filter(func(name: String) -> bool: return not infos.has("input/" + name))
	names.append_array(keys.filter(func(name: String) -> bool: return infos.has("input/" + name)))
	for name: String in infos:
		if name.begins_with("input/") and not name.trim_prefix("input/") in names:
			names.append(name.trim_prefix("input/"))
	var actions := []
	for name: String in names:
		var action: Variant = _action(name)
		if action == null:
			continue
		var events: Array = action.get("events", []).filter(func(event: Variant) -> bool: return event is InputEvent)
		actions.append({"name": name, "builtin": infos.has("input/" + name), "changed": _has("input/" + name),
			"deadzone": float(action.get("deadzone", DEADZONE)), "events": events.map(_event_text)})
	return actions

func _new_event(wanted: Dictionary) -> InputEvent:
	var event: InputEvent
	if wanted.has("mouse"):
		event = InputEventMouseButton.new()
		event.button_index = int(wanted.mouse)
	elif wanted.has("button"):
		event = InputEventJoypadButton.new()
		event.button_index = int(wanted.button)
	elif wanted.has("axis"):
		event = InputEventJoypadMotion.new()
		event.axis = int(wanted.axis)
		event.axis_value = float(wanted.value)
	else:
		event = InputEventKey.new()
		var key: Key = MAC_KEYS.get(int(wanted.get("code", -1)), KEY_NONE)
		event.physical_keycode = key if key != KEY_NONE else OS.find_keycode_from_string(str(wanted.get("key", "")).capitalize().replace(" ", ""))
		if event.physical_keycode == KEY_NONE:
			return null
	if event is InputEventWithModifiers:
		var alone: Key = event.physical_keycode if event is InputEventKey else KEY_NONE
		event.alt_pressed = wanted.get("alt") == true and alone != KEY_ALT
		event.shift_pressed = wanted.get("shift") == true and alone != KEY_SHIFT
		event.ctrl_pressed = wanted.get("ctrl") == true and alone != KEY_CTRL
		event.meta_pressed = wanted.get("meta") == true and alone != KEY_META
	# Every keyboard, mouse or joypad, as Godot's own dialog starts.
	event.device = -1
	return event

func edit_action(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	var name := str(payload.get("name", ""))
	var full := "input/" + name
	var op := str(payload.get("op", ""))
	if op in ["add", "rename"]:
		var wanted := name if op == "add" else str(payload.get("to", ""))
		if wanted.is_empty() or wanted != wanted.strip_edges() or RegEx.create_from_string("[/:=\\\\\"]").search(wanted):
			return {"error": "Un nom d’action ne peut pas être vide ni contenir / : = \\ \"."}
		if _action(wanted) != null:
			return {"error": "L’action %s existe déjà." % wanted}
		if op == "add":
			return _change(full, {"deadzone": DEADZONE, "events": []})
	var action: Variant = _action(name)
	if action == null:
		return {"error": "L’action %s n’existe plus dans project.godot." % name}
	var events: Array = action.get("events", []).duplicate()
	match op:
		"rename":
			if infos.has(full):
				return {"error": "Godot a besoin de l’action %s : elle garde son nom." % name}
			var to := "input/" + str(payload.to)
			return {"changes": [{"name": full, "to": to.trim_prefix("input/"), "after": _written(to, action)}], "order": []}
		"remove":
			return _change(full, null)
		"deadzone":
			action.deadzone = clampf(snappedf(float(payload.get("value", DEADZONE)), 0.001), 0.0, 1.0)
		"event":
			var event := _new_event(payload.get("event", {}))
			if not event:
				return {"error": "Godot ne connaît pas cette touche."}
			if events.any(func(other: Variant) -> bool: return other is InputEvent and other.is_match(event)):
				return {"error": "%s est déjà dans l’action %s." % [_event_text(event), name]}
			events.append(event)
		"unevent":
			var index := int(payload.get("index", -1))
			if index < 0 or index >= events.size():
				return {"error": "Cette touche n’est plus dans l’action."}
			events.remove_at(index)
	action.events = events
	return _change(full, action)

# The autoloads, in the order the game loads them.

func _autoloads() -> Array:
	return Array(_keys("autoload")).map(func(name: String) -> Dictionary:
		var path := str(_stored("autoload/" + name))
		return {"name": name, "path": _path(path.trim_prefix("*")), "global": path.begins_with("*")})

func _autoload_error(name: String) -> String:
	if not name.is_valid_ascii_identifier():
		return "Un autoload a un nom de variable : des lettres, des chiffres et _."
	var taken := ClassDB.class_exists(name) or Engine.has_singleton(name) or name in ["true", "false", "null", "self", "super"]
	for type in TYPE_MAX:
		taken = taken or type_string(type) == name
	for global in ProjectSettings.get_global_class_list():
		taken = taken or str(global.class) == name
	if taken:
		return "%s est déjà le nom d’une classe ou d’un type." % name
	return "L’autoload %s existe déjà." % name if _has("autoload/" + name) else ""

func edit_autoload(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	var name := str(payload.get("name", ""))
	var full := "autoload/" + name
	if payload.get("op") == "add":
		error = _autoload_error(name)
		return {"error": error} if not error.is_empty() else _change(full, "*" + str(payload.get("path", "")))
	if not _has(full):
		return {"error": "L’autoload %s n’existe plus dans project.godot." % name}
	var path := str(_stored(full))
	match str(payload.get("op")):
		"global":
			return _change(full, path.trim_prefix("*") if path.begins_with("*") else "*" + path)
		"up":
			var index := _keys("autoload").find(name)
			if index < 1:
				return {"error": "%s est déjà le premier." % name}
			return {"changes": [{"name": full, "after": _written(full, path), "before": _keys("autoload")[index - 1]}], "order": []}
	return _change(full, null)
