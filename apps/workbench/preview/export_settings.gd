extends RefCounted
## Lists and edits the export presets of the project from the text of its
## `export_presets.cfg`, which the host sends. Only Godot's editor knows the
## options of a platform: `export_options.json` comes from it, by
## tests/export_options.sh, and `useful` holds the rules of its exporters
## (platform/*/export, MIT license). An option it does not know still shows,
## by the type of its value.

const PREFIX := "export:"
const PRESET := "preset."
const RUNNABLE := "runnable_presets"
## The last field of an option in export_options.json.
const SECRET := 1
const ADVANCED := 2
## Godot writes it, and never shows it on this system.
const UNSEEN := 4

const FILTERS := ["all_resources", "scenes", "resources", "exclude", "customized"]
const SELECTIONS := ["scenes", "resources", "exclude"]
## The keys of a preset in Godot's order: default value, label, group, whether it is an advanced one.
const KEYS := {
	"name": ["", "Nom", "Préréglage", false],
	"platform": ["", "", "", false],
	"dedicated_server": [false, "", "", false],
	"custom_features": ["", "Fonctionnalités", "Préréglage", false],
	"export_filter": ["all_resources", "Contenu", "Fichiers du jeu", false],
	"customized_files": [{}, "Par fichier", "Fichiers du jeu", false],
	"export_files": [null, "Liste", "Fichiers du jeu", false],
	"include_filter": ["", "Ajouter aussi", "Fichiers du jeu", false],
	"exclude_filter": ["", "Laisser de côté", "Fichiers du jeu", false],
	"export_path": ["", "Fichier exporté", "Préréglage", false],
	"patches": [null, "Packs de base", "Correctifs", true],
	"patch_delta_encoding": [false, "Différences seules", "Correctifs", true],
	"patch_delta_compression_level_zstd": [19, "Compression", "Correctifs", true],
	"patch_delta_min_reduction": [0.1, "Gain minimal", "Correctifs", true],
	"patch_delta_include_filters": ["*", "Fichiers comparés", "Correctifs", true],
	"patch_delta_exclude_filters": ["", "Fichiers laissés entiers", "Correctifs", true],
	"encryption_include_filters": ["", "Fichiers chiffrés", "Chiffrement", true],
	"encryption_exclude_filters": ["", "Fichiers en clair", "Chiffrement", true],
	"seed": [0, "Graine", "Chiffrement", true],
	"encrypt_pck": [false, "Chiffrer le pack", "Chiffrement", true],
	"encrypt_directory": [false, "Chiffrer l’index", "Chiffrement", true],
	"script_export_mode": [2, "Scripts", "Fichiers du jeu", false],
}
## The rows of a preset, in the order of the panel.
const ROWS := ["name", "export_path", "runnable", "custom_features", "export_filter", "export_files", "customized_files",
	"include_filter", "exclude_filter", "script_export_mode", "encrypt_pck", "encrypt_directory", "encryption_include_filters",
	"encryption_exclude_filters", "seed", "patches", "patch_delta_encoding", "patch_delta_compression_level_zstd",
	"patch_delta_min_reduction", "patch_delta_include_filters", "patch_delta_exclude_filters"]
const CHOICES := {
	"export_filter": "Tout le projet,Des scènes et ce qu’elles utilisent,Des ressources et ce qu’elles utilisent,Tout sauf une liste,Serveur dédié",
	"script_export_mode": "Texte,Jetons binaires,Jetons binaires compressés",
}

## engine.gd, which knows how the inspector shows and reads values.
var engine: Node
var config := ConfigFile.new()
## The options of each platform, by name and in Godot's order.
var platforms := {}

func _init(owner: Node) -> void:
	engine = owner
	var file: String = (get_script() as Script).resource_path.get_base_dir().path_join("export_options.json")
	var table: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(file))
	for platform: String in table:
		var options := {}
		for row: Array in table[platform]:
			options[row[0]] = {"name": row[0], "type": int(row[1]), "hint": int(row[2]), "hint_string": row[3],
				"default": str_to_var(row[4]), "flags": int(row[5]), "usage": PROPERTY_USAGE_DEFAULT}
		platforms[platform] = options

func _read(payload: Variant) -> String:
	config = ConfigFile.new()
	if not payload is Dictionary or config.parse(str(payload.get("text", ""))) != OK:
		return "Godot ne peut pas lire export_presets.cfg."
	return ""

func _count() -> int:
	var count := 0
	while config.has_section(PRESET + str(count)):
		count += 1
	return count

func _platform(index: int) -> String:
	var platform := str(config.get_value(PRESET + str(index), "platform", ""))
	# Its name before Godot 4.3.
	return "Linux" if platform == "Linux/X11" else platform

func _default(key: String) -> Variant:
	return PackedStringArray() if KEYS[key][0] == null else KEYS[key][0]

func _name(index: int) -> String:
	return str(config.get_value(PRESET + str(index), "name", ""))

## The preset that a click on Godot's remote deploy runs. Before Godot 4.8, a key of the preset said it.
func _runnable(index: int) -> bool:
	return config.get_value(RUNNABLE, _platform(index), "") == _name(index) or config.get_value(PRESET + str(index), "runnable", false) == true

## The options of a preset by name, with those of an extension or of another version of Godot.
func _options(index: int) -> Dictionary:
	var options: Dictionary = platforms.get(_platform(index), {}).duplicate()
	var section := PRESET + str(index) + ".options"
	if config.has_section(section):
		for name in config.get_section_keys(section):
			if not options.has(name):
				options[name] = {"name": name, "type": typeof(config.get_value(section, name)), "hint": PROPERTY_HINT_NONE,
					"hint_string": "", "flags": 0, "usage": PROPERTY_USAGE_DEFAULT}
	return options

func _value(index: int, info: Dictionary) -> Variant:
	var value: Variant = config.get_value(PRESET + str(index) + ".options", info.name, info.get("default"))
	return value if value == null or typeof(value) == int(info.type) else type_convert(value, int(info.type))

## Whether an option has an effect with the others as they are. `at` gives the value of another option.
static func useful(platform: String, name: String, at: Callable) -> bool:
	match platform:
		"Windows Desktop":
			if name.begins_with("codesign/") and name != "codesign/enable":
				return at.call("codesign/enable")
			if name.begins_with("application/") and not name in ["application/modify_resources", "application/export_angle",
					"application/export_d3d12", "application/d3d12_agility_sdk_multiarch"]:
				return at.call("application/modify_resources")
		"Web":
			if name in ["threads/godot_pool_size", "threads/emscripten_pool_size"]:
				return at.call("variant/thread_support")
		"Android":
			if name in ["gradle_build/gradle_build_directory", "gradle_build/android_source_template"]:
				return at.call("gradle_build/use_gradle_build")
			if name.begins_with("custom_template/"):
				return not at.call("gradle_build/use_gradle_build")
		"macOS":
			return _useful_on_mac(name, at)
	if name.begins_with("ssh_remote_deploy/") and name != "ssh_remote_deploy/enabled":
		return at.call("ssh_remote_deploy/enabled")
	return true

static func _useful_on_mac(name: String, at: Callable) -> bool:
	var signing := int(at.call("codesign/codesign"))
	var store := int(at.call("export/distribution_type")) == 2
	var notary := int(at.call("notarization/notarization"))
	if name.begins_with("codesign/entitlements/"):
		if signing == 0:
			return false
		if name != "codesign/entitlements/custom_file" and not str(at.call("codesign/entitlements/custom_file")).is_empty():
			return false
		var sandbox := "codesign/entitlements/app_sandbox/"
		return not name.begins_with(sandbox) or name == sandbox + "enabled" or at.call(sandbox + "enabled")
	match name:
		"codesign/identity":
			return signing == 3
		"codesign/certificate_file", "codesign/certificate_password":
			return signing == 2
		"codesign/custom_options", "codesign/team_id":
			return signing >= 2
		"codesign/installer_identity", "codesign/provisioning_profile":
			return store
		"notarization/apple_id_name", "notarization/apple_id_password":
			return not store and notary == 2
		"notarization/api_uuid", "notarization/api_key", "notarization/api_key_id":
			return not store and notary > 0
	if name.begins_with("notarization/"):
		return not store
	if name.begins_with("ssh_remote_deploy/") and name != "ssh_remote_deploy/enabled":
		return at.call("ssh_remote_deploy/enabled")
	return true

func list(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	var count := _count()
	var index := clampi(int(payload.get("index", 0)), 0, maxi(count - 1, 0))
	var reply := {"presets": range(count).map(_describe), "index": index, "platforms": platforms.keys(), "properties": []}
	if count > 0:
		var open: Array = payload.get("open", []) if payload.get("open") is Array else []
		reply.properties = _preset_rows(index, open) + _option_rows(index, open)
	return reply

func _describe(index: int) -> Dictionary:
	var section := PRESET + str(index)
	var platform := _platform(index)
	var options := _options(index)
	var at := func(name: String) -> Variant: return _value(index, options[name]) if options.has(name) else null
	return {"name": _name(index), "platform": platform, "runnable": _runnable(index), "path": str(config.get_value(section, "export_path", "")),
		"extension": _extension(platform, at), "known": platforms.has(platform)}.merged(_templates(platform, at))

static func _extension(platform: String, at: Callable) -> String:
	match platform:
		"Windows Desktop":
			return "exe"
		"macOS":
			return "pkg" if at.call("export/distribution_type") == 2 else "dmg"
		"Linux":
			return str(at.call("binary_format/architecture"))
		"Web":
			return "html"
		"Android":
			return ["apk", "aab", "aar"][clampi(int(at.call("gradle_build/export_format")), 0, 2)]
		"iOS", "visionOS":
			return "xcodeproj" if at.call("application/export_project_only") else "ipa"
	return ""

## Where the user's own Godot, which exports, keeps its data: next to it with a `_sc_` file.
static func _user_data() -> String:
	var program := OS.get_environment("WORKBENCH_GODOT")
	for mark in ["_sc_", "._sc_"]:
		if not program.is_empty() and FileAccess.file_exists(program.get_base_dir().path_join(mark)):
			return program.get_base_dir().path_join("../../../editor_data").simplify_path()
	# Godot writes its folder in lowercase on Linux only.
	return OS.get_data_dir().path_join("godot" if OS.get_name() == "Linux" else "Godot")

## The version of Godot in the name of its folder of templates, and the files that miss there.
func _templates(platform: String, at: Callable) -> Dictionary:
	var info := Engine.get_version_info()
	var version := "%d.%d%s.%s%s" % [info.major, info.minor, ".%d" % info.patch if info.patch else "", info.status,
		".mono" if ClassDB.class_exists(&"CSharpScript") else ""]
	var folder := _user_data().path_join("export_templates").path_join(version)
	var missing := []
	for mode: String in ["release", "debug"]:
		if not str(at.call("custom_template/" + mode)) in ["", "<null>"]:
			continue
		var file := ""
		match platform:
			"Windows Desktop":
				file = "windows_%s_%s.exe" % [mode, at.call("binary_format/architecture")]
			"Linux":
				file = "linux_%s.%s" % [mode, at.call("binary_format/architecture")]
			"macOS", "iOS", "visionOS":
				file = platform.to_lower() + ".zip"
			"Web":
				file = "web%s%s_%s.zip" % ["_dlink" if at.call("variant/extensions_support") else "",
					"" if at.call("variant/thread_support") else "_nothreads", mode]
			"Android":
				file = "android_source.zip" if at.call("gradle_build/use_gradle_build") else "android_%s.apk" % mode
		if not file.is_empty() and not FileAccess.file_exists(folder.path_join(file)):
			missing.append(mode)
	return {"version": version, "folder": folder, "missing": missing}

func _preset_rows(index: int, open: Array) -> Array:
	var section := PRESET + str(index)
	var filter := str(config.get_value(section, "export_filter", "all_resources"))
	var rows := []
	for key: String in ROWS:
		if (key == "export_files" and not filter in SELECTIONS) or (key == "customized_files" and filter != "customized"):
			continue
		var about: Array = KEYS.get(key, [false, "Lancer depuis Godot", "Préréglage", false])
		var default: Variant = _default(key) if KEYS.has(key) else false
		var value: Variant = config.get_value(section, key, default) if KEYS.has(key) else _runnable(index)
		var info := {"name": key, "type": typeof(default), "hint": PROPERTY_HINT_NONE, "hint_string": "", "usage": PROPERTY_USAGE_DEFAULT}
		if CHOICES.has(key):
			info.merge({"type": TYPE_INT, "hint": PROPERTY_HINT_ENUM, "hint_string": CHOICES[key]}, true)
		if key == "export_filter":
			value = FILTERS.find(value)
		var entry: Dictionary = engine._inspector_entry(info, value, key != "customized_files", "", "", PREFIX, open)
		entry.merge({"label": about[1], "group": about[2], "advanced": about[3]}, true)
		if not key in ["name", "runnable", "export_path", "export_filter", "export_files", "customized_files"] and not engine._same_value(value, default):
			entry.revert = {"default": true}
		rows.append(entry)
	return rows

func _option_rows(index: int, open: Array) -> Array:
	var platform := _platform(index)
	var options := _options(index)
	var at := func(name: String) -> Variant: return _value(index, options[name]) if options.has(name) else null
	var rows := []
	for name: String in options:
		var info: Dictionary = options[name]
		if int(info.flags) & UNSEEN or not useful(platform, name, at):
			continue
		var value: Variant = _value(index, info)
		var entry: Dictionary = engine._inspector_entry(info, value, true, "", "", PREFIX + "options/", open)
		var parts := name.split("/")
		entry.label = engine.project_settings._title(parts[-1])
		entry.group = " › ".join(Array(parts).slice(0, -1).map(engine.project_settings._title))
		entry.advanced = int(info.flags) & ADVANCED != 0
		if int(info.flags) & SECRET:
			# It stays in .godot/export_credentials.cfg, out of the shared files: Workbench never reads it.
			entry.merge({"kind": "other", "value": null, "text": "Secret : se règle dans Godot", "editable": false}, true)
		elif value is String and (int(info.hint) == PROPERTY_HINT_MULTILINE_TEXT or "\n" in value):
			entry.merge({"kind": "other", "value": null, "text": value.replace("\n", " ⏎ ").left(80), "editable": false}, true)
		elif int(info.hint) == PROPERTY_HINT_FILE:
			entry.droppable = true
		if info.has("default") and not int(info.flags) & SECRET and not engine._same_value(value, info.default):
			entry.revert = {"default": true}
		rows.append(entry)
	return rows

## One entry of the file, `key=value`, as Godot writes it.
func _written(key: String, value: Variant) -> String:
	var file := ConfigFile.new()
	file.set_value("section", key, value)
	return file.encode_to_text().trim_prefix("[section]\n\n").trim_suffix("\n")

func _change(section: String, key: String, value: Variant) -> Dictionary:
	return {"name": section + "/" + key, "after": null if value == null else _written(key, value)}

## `runnable` is the preset of its platform that runs, and no other.
func _runs(index: int, runs: bool) -> Array:
	var platform := _platform(index)
	var changes := []
	for other in _count():
		if _platform(other) == platform and config.has_section_key(PRESET + str(other), "runnable"):
			changes.append(_change(PRESET + str(other), "runnable", null))
	changes.append(_change(RUNNABLE, platform, _name(index) if runs else null))
	return changes

func edit(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	var index := int(payload.get("index", -1))
	if index < 0 or index >= _count():
		return {"error": "Ce préréglage n’existe plus dans export_presets.cfg."}
	var section := PRESET + str(index)
	var parts := str(payload.get("property", "")).trim_prefix(PREFIX).split(engine.CHAIN)
	var raw: Variant = payload.get("value")
	var slots := Array(parts.slice(1))
	if parts[0].begins_with("options/"):
		return _edit_option(index, parts[0].trim_prefix("options/"), slots, raw)
	var key := parts[0]
	var invalid := {"error": "Valeur invalide pour ce réglage."}
	var order := KEYS.keys()
	if key == "runnable":
		return {"changes": _runs(index, raw), "order": order} if raw is bool else invalid
	if not KEYS.has(key):
		return {"error": "Ce préréglage n’a plus ce réglage."}
	var default: Variant = _default(key)
	var old: Variant = config.get_value(section, key, default)
	var value: Variant
	if not slots.is_empty():
		value = engine._edit_collection(old, typeof(default), slots, raw, null)
	elif engine._wants_default(raw):
		value = default
	elif key == "export_filter":
		return _edit_filter(section, int(raw), order) if (raw is float or raw is int) and int(raw) in range(FILTERS.size()) else invalid
	else:
		value = engine._field_value(typeof(default), raw, null)
	if value == null:
		return invalid
	if key == "export_files":
		for file: String in value:
			if not file.is_empty() and not FileAccess.file_exists(file):
				return {"error": "%s n’est pas un fichier du projet, par exemple res://game.tscn." % file}
	if key == "name":
		return _rename(index, str(value).strip_edges(), order)
	if key == "export_path":
		value = str(value).strip_edges().trim_prefix("res://")
	return {"changes": [_change(section, key, value)], "order": order}

func _rename(index: int, name: String, order: Array) -> Dictionary:
	if name.is_empty():
		return {"error": "Donnez un nom au préréglage."}
	for other in _count():
		if other != index and _name(other) == name:
			return {"error": "Un autre préréglage s’appelle déjà %s." % name}
	var changes := [_change(PRESET + str(index), "name", name)]
	if config.get_value(RUNNABLE, _platform(index), "") == _name(index):
		changes.append(_change(RUNNABLE, _platform(index), name))
	return {"changes": changes, "order": order}

## Godot keeps the list of files only for a filter that uses it.
func _edit_filter(section: String, filter: int, order: Array) -> Dictionary:
	var name: String = FILTERS[filter]
	var changes := [_change(section, "dedicated_server", name == "customized"), _change(section, "export_filter", name)]
	if not name in SELECTIONS:
		changes.append(_change(section, "export_files", null))
	elif not config.has_section_key(section, "export_files"):
		changes.append(_change(section, "export_files", PackedStringArray()))
	if name != "customized":
		changes.append(_change(section, "customized_files", null))
	elif not config.has_section_key(section, "customized_files"):
		changes.append(_change(section, "customized_files", {"res://": "strip"}))
	return {"changes": changes, "order": order}

func _edit_option(index: int, name: String, slots: Array, raw: Variant) -> Dictionary:
	var options := _options(index)
	if not options.has(name) or int(options[name].flags) & SECRET:
		return {"error": "Ce préréglage n’a plus ce réglage."}
	var info: Dictionary = options[name]
	var value: Variant
	if not slots.is_empty():
		value = engine._edit_collection(_value(index, info), int(info.type), slots, raw, null)
	elif engine._wants_default(raw):
		value = info.get("default")
	else:
		value = engine._field_value(int(info.type), raw, null)
	if value == null:
		return {"error": "Valeur invalide pour ce réglage."}
	return {"changes": [_change(PRESET + str(index) + ".options", name, value)], "order": options.keys()}

func _free_name(wanted: String, next: Callable) -> String:
	var names := range(_count()).map(_name)
	var name := wanted
	var attempt := 1
	while name in names:
		attempt += 1
		name = next.call(name, attempt)
	return name

## The text of a new preset, at the end of the file: with every default for a platform, or as another preset.
func add(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	var count := _count()
	var section := PRESET + str(count)
	var preset := ConfigFile.new()
	var platform := str(payload.get("platform", ""))
	var name := ""
	if payload.has("copy"):
		var from := int(payload.copy)
		if from < 0 or from >= count:
			return {"error": "Ce préréglage n’existe plus dans export_presets.cfg."}
		platform = _platform(from)
		name = _free_name(_name(from) + " (copie)", func(last: String, _attempt: int) -> String: return last + " (copie)")
		for suffix in ["", ".options"]:
			if config.has_section(PRESET + str(from) + suffix):
				for key in config.get_section_keys(PRESET + str(from) + suffix):
					if key != "runnable":
						preset.set_value(section + suffix, key, config.get_value(PRESET + str(from) + suffix, key))
		preset.set_value(section, "name", name)
	elif platforms.has(platform):
		name = _free_name(platform, func(_last: String, attempt: int) -> String: return "%s %d" % [platform, attempt])
		for key: String in KEYS:
			if not key in ["export_files", "customized_files"]:
				preset.set_value(section, key, {"name": name, "platform": platform}.get(key, _default(key)))
		for option: Dictionary in platforms[platform].values():
			if not int(option.flags) & SECRET:
				preset.set_value(section + ".options", option.name, option.default)
	else:
		return {"error": "Godot n’exporte pas vers cette plateforme."}
	var runs := range(count).any(func(other: int) -> bool: return _platform(other) == platform and _runnable(other))
	return {"changes": [] if runs else [_change(RUNNABLE, platform, name)], "order": [], "preset": preset.encode_to_text()}

## What goes with a preset. The host takes its sections off and numbers the next ones again.
func remove(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	var index := int(payload.get("index", -1))
	if index < 0 or index >= _count():
		return {"error": "Ce préréglage n’existe plus dans export_presets.cfg."}
	var runs: bool = config.get_value(RUNNABLE, _platform(index), "") == _name(index)
	return {"changes": [_change(RUNNABLE, _platform(index), null)] if runs else [], "order": [], "remove": index}
