extends RefCounted
## Lists and edits the import settings of a file from the text of its
## `.import`, which the host sends. Godot has no list of these options outside
## its own editor: the table below comes from its importers
## (editor/import, modules/gltf, fbx, svg, vorbis, mp3; MIT license), in their
## order. An option it does not know still shows, by the type of its value.

const ImportModel = preload("import_model.gd")
const PREFIX := "import:"
const SUBRESOURCES := "_subresources"
## An animation that repeats by the end of its name, such as walk-loop.
const LOOP := "settings/loop_mode"
const LEVELS := "Automatic,Max Quality,Compressed,Max Compression"
const CHANNELS := "Red,Green,Blue,Alpha,Inverted Red,Inverted Green,Inverted Blue,Inverted Alpha,Unused,Zero,One"
const IMAGES := "Discard All Textures,Extract Textures,Embed as Basis Universal,Embed as Uncompressed"
const NAMING := "Godot 4.0 or 4.1,Godot 4.2 to 4.4,Godot 4.5 or later"
const E := PROPERTY_HINT_ENUM
const R := PROPERTY_HINT_RANGE
const P := PROPERTY_HINT_FILE

## The name of each option with its default value, then its hint.
const COMPRESS := [
	["compress/mode", 0, E, "Lossless,Lossy,VRAM Compressed,VRAM Uncompressed,Basis Universal"],
	["compress/high_quality", false],
	["compress/high_quality_mode", 0, E, LEVELS],
	["compress/lossy_quality", 0.7, R, "0,1,0.01"],
	["compress/uastc_level", 0, E, "Fastest,Faster,Medium,Slower,Slowest"],
	["compress/rdo_quality_loss", 0.0, R, "0,10,0.001,or_greater"],
	["compress/hdr_compression", 1, E, "Disabled,Opaque Only,Always"],
]
const SOUND := [
	["loop", false],
	["loop_offset", 0.0],
	["bpm", 0.0, R, "0,400,0.01,or_greater"],
	["beat_count", 0, R, "0,512,or_greater"],
	["bar_beats", 4, R, "2,32,or_greater"],
]
const LAYERS := [
	["compress/channel_pack", 0, E, "sRGB Friendly,Optimized,Normal Map (RG Channels)"],
	["mipmaps/generate", true],
	["mipmaps/limit", -1, R, "-1,256"],
]
const OPTIONS := {
	"texture": COMPRESS + [
		["compress/normal_map", 0, E, "Detect,Enable,Disabled"],
		["compress/channel_pack", 0, E, "sRGB Friendly,Optimized"],
		["mipmaps/generate", false],
		["mipmaps/limit", -1, R, "-1,256"],
		["mipmaps/preserve_alpha_test_coverage", false],
		["mipmaps/alpha_test_threshold", 0.5, R, "0.01,0.99,0.01"],
		["roughness/mode", 0, E, "Detect,Disabled,Red,Green,Blue,Alpha,Gray"],
		["roughness/src_normal", "", P, "*.bmp,*.dds,*.exr,*.jpeg,*.jpg,*.hdr,*.png,*.svg,*.tga,*.webp"],
		["process/channel_remap/red", 0, E, CHANNELS],
		["process/channel_remap/green", 1, E, CHANNELS],
		["process/channel_remap/blue", 2, E, CHANNELS],
		["process/channel_remap/alpha", 3, E, CHANNELS],
		["process/fix_alpha_border", true],
		["process/premult_alpha", false],
		["process/normal_map_invert_y", false],
		["process/hdr_as_srgb", false],
		["process/hdr_clamp_exposure", false],
		["process/size_limit", 0, R, "0,16383,1"],
		["detect_3d/compress_to", 1, E, "Disabled,VRAM Compressed,Basis Universal"],
	],
	"2d_array_texture": COMPRESS + LAYERS + [
		["slices/horizontal", 8, R, "1,256,1"],
		["slices/vertical", 8, R, "1,256,1"],
	],
	"3d_texture": COMPRESS + LAYERS + [
		["slices/horizontal", 8, R, "1,256,1"],
		["slices/vertical", 8, R, "1,256,1"],
	],
	"cubemap_texture": COMPRESS + LAYERS + [
		["slices/arrangement", 1, E, "1x6,2x3,3x2,6x1"],
	],
	"cubemap_array_texture": COMPRESS + LAYERS + [
		["slices/arrangement", 1, E, "1x6,2x3,3x2,6x1"],
		["slices/layout", 1, E, "Horizontal,Vertical"],
		["slices/amount", 1, R, "1,1024,1,or_greater"],
	],
	"bitmap": [
		["create_from", 0, E, "Black & White,Alpha"],
		["threshold", 0.5, R, "0,1,0.01"],
	],
	"texture_atlas": [
		["atlas_file", ""],
		["import_mode", 0, E, "Region,Mesh2D"],
		["crop_to_region", false],
		["trim_alpha_border_from_region", true],
	],
	"svg": [
		["base_scale", 1.0, R, "0.001,100,0.001"],
		["saturation", 1.0, R, "0.0,1.0,0.01"],
		["color_map", {}],
		["fix_alpha_border", false],
		["premult_alpha", false],
		["compress", true],
	],
	"wav": [
		["force/8_bit", false],
		["force/mono", false],
		["force/max_rate", false],
		["force/max_rate_hz", 44100.0, R, "11025,192000,1,exp"],
		["edit/trim", false],
		["edit/normalize", false],
		["edit/loop_mode", 0, E, "Detect From WAV,Disabled,Forward,Ping-Pong,Backward"],
		["edit/loop_begin", 0],
		["edit/loop_end", -1],
		["compress/mode", 2, E, "PCM (Uncompressed),IMA ADPCM,Quite OK Audio"],
	],
	"oggvorbisstr": SOUND,
	"mp3": SOUND,
	"font_data_dynamic": [
		["antialiasing", 1, E, "None,Grayscale,LCD Subpixel"],
		["generate_mipmaps", false],
		["disable_embedded_bitmaps", true],
		["multichannel_signed_distance_field", false],
		["msdf_pixel_range", 8, R, "1,100,1"],
		["msdf_size", 48, R, "1,250,1"],
		["allow_system_fallback", true],
		["force_autohinter", false],
		["modulate_color_glyphs", false],
		["hinting", 3, E, "None,Light,Normal,Light (Except Pixel Fonts),Normal (Except Pixel Fonts)"],
		["subpixel_positioning", 4, E, "Disabled,Auto,One Half of a Pixel,One Quarter of a Pixel,Auto (Except Pixel Fonts)"],
		["keep_rounding_remainders", true],
		["oversampling", 0.0, R, "0,10,0.1"],
		["fallbacks", []],
		["compress", true],
	],
	"scene": [
		["nodes/root_type", ""],
		["nodes/root_name", ""],
		["nodes/root_script", null, PROPERTY_HINT_RESOURCE_TYPE, "Script"],
		["mesh_library/use_node_names_as_mesh_names", false],
		["mesh_library/create_categories_from_hierarchy", false],
		["array_mesh/deduplicate_surfaces", true],
		["nodes/apply_root_scale", true],
		["nodes/root_scale", 1.0, R, "0.001,1000,0.001"],
		["nodes/import_as_skeleton_bones", false],
		["nodes/use_name_suffixes", true],
		["nodes/use_node_type_suffixes", true],
		["meshes/ensure_tangents", true],
		["meshes/generate_lods", true],
		["meshes/create_shadow_meshes", true],
		["meshes/light_baking", 1, E, "Disabled,Static,Static Lightmaps,Dynamic"],
		["meshes/lightmap_texel_size", 0.2, R, "0.001,100,0.001"],
		["meshes/force_disable_compression", false],
		["skins/use_named_skins", true],
		["animation/import", true],
		["animation/fps", 30.0, R, "1,120,1"],
		["animation/trimming", false],
		["animation/remove_immutable_tracks", true],
		["animation/import_rest_as_RESET", false],
		["import_script/path", "", P, "*.gd"],
		["materials/extract", 0, E, "Keep Internal,Extract Once,Extract and Overwrite"],
		["materials/extract_format", 0, E, "Text (*.tres),Binary (*.res),Material (*.material)"],
		["materials/extract_path", ""],
	],
	"wavefront_obj": [
		["generate_tangents", true],
		["generate_lods", true],
		["generate_shadow_mesh", true],
		["generate_lightmap_uv2", false],
		["generate_lightmap_uv2_texel_size", 0.2, R, "0.001,100,0.001"],
		["scale_mesh", Vector3.ONE],
		["offset_mesh", Vector3.ZERO],
		["force_disable_mesh_compression", false],
	],
	"csv_translation": [
		["compress", 1, E, "Disabled,Auto"],
		["delimiter", 0, E, "Comma,Semicolon,Tab"],
		["unescape_keys", false],
		["unescape_translations", true],
	],
}
## The options that only some files have.
const EXTRA := {
	"texture.svg": [
		["svg/scale", 1.0, R, "0.001,100,0.001"],
		["editor/scale_with_editor_scale", false],
		["editor/convert_colors_with_editor_theme", false],
	],
	"scene.glb": [
		["gltf/naming_version", 2, E, NAMING],
		["gltf/embedded_image_handling", 1, E, IMAGES],
		["gltf/texture_map_mode", 1, E, "Do Not Remap,Remap to StandardMaterial3D"],
	],
	"scene.fbx": [
		["fbx/importer", 0, E, "ufbx,FBX2glTF"],
		["fbx/allow_geometry_helper_nodes", false],
		["fbx/embedded_image_handling", 1, E, IMAGES],
		["fbx/naming_version", 2, E, NAMING],
	],
}
const TITLES := {"texture": "Texture", "2d_array_texture": "Tableau de textures", "3d_texture": "Texture 3D",
	"cubemap_texture": "Cubemap", "cubemap_array_texture": "Tableau de cubemaps", "bitmap": "BitMap",
	"texture_atlas": "Atlas de textures", "svg": "Image SVG redimensionnable", "image": "Image", "wav": "Son WAV", "oggvorbisstr": "Son Ogg Vorbis",
	"mp3": "Son MP3", "font_data_dynamic": "Police", "scene": "Modèle 3D", "animation_library": "Bibliothèque d’animations",
	"wavefront_obj": "Maillage OBJ", "csv_translation": "Traductions CSV", "keep": "Gardé tel quel", "skip": "Ignoré"}
## What Godot keeps for its own windows.
const HIDDEN := [SUBRESOURCES, "preload", "language_support", "script_support", "opentype_features"]
## What the presets of Godot's Import dock change from one another.
const PRESETS := {
	"2d": {"compress/mode": 0, "mipmaps/generate": false, "process/fix_alpha_border": true, "detect_3d/compress_to": 0},
	"3d": {"compress/mode": 2, "mipmaps/generate": true, "process/fix_alpha_border": false, "detect_3d/compress_to": 0},
	"auto": {"compress/mode": 0, "mipmaps/generate": false, "process/fix_alpha_border": true, "detect_3d/compress_to": 1},
}

## engine.gd, which knows how the inspector shows and reads values.
var engine: Node
var config := ConfigFile.new()
var importer := ""
## The options of the file by name, in Godot's order.
var infos := {}
## What the file holds of them.
var stored := {}
## The part of a 3D model whose options these are, or nothing for the whole file.
var element := {}
var model := ImportModel.new()
## The file an edit is for, from the project folder.
var _file := ""

func _init(owner: Node) -> void:
	engine = owner

func _read(payload: Variant) -> String:
	config = ConfigFile.new()
	infos = {}
	stored = {}
	element = {}
	if not payload is Dictionary or config.parse(str(payload.get("text", ""))) != OK:
		return "Godot ne peut pas lire les réglages d’import de ce fichier."
	importer = str(config.get_value("remap", "importer", ""))
	var extension := str(payload.get("path", "")).get_extension().to_lower()
	var table: Array = OPTIONS.get("scene" if importer == "animation_library" else importer, [])
	if importer in ["scene", "animation_library", "texture"]:
		table = table + EXTRA.get(("texture." if importer == "texture" else "scene.") + ("glb" if extension == "gltf" else extension), [])
	_describe(table)
	if extension == "fbx" and infos.has("animation/trimming"):
		infos["animation/trimming"].default = true
	# The options of an extension, or of another version of Godot.
	if config.has_section("params"):
		for name in config.get_section_keys("params"):
			stored[name] = config.get_value("params", name)
			if not infos.has(name) and not name in HIDDEN:
				infos[name] = {"name": name, "type": typeof(stored[name]), "hint": PROPERTY_HINT_NONE,
					"hint_string": "", "usage": PROPERTY_USAGE_DEFAULT}
	var key := str(payload.get("item", ""))
	if not key.is_empty():
		for found: Dictionary in _elements(str(payload.path)):
			if found.key == key:
				_read_element(found)
				return ""
		return "Ce modèle n’a plus cet élément."
	return ""

func _describe(table: Array) -> void:
	for option: Array in table:
		var default: Variant = option[1]
		infos[option[0]] = {"name": option[0], "type": TYPE_OBJECT if default == null else typeof(default), "default": default,
			"hint": option[2] if option.size() > 2 else PROPERTY_HINT_NONE, "hint_string": option[3] if option.size() > 3 else "",
			"usage": PROPERTY_USAGE_DEFAULT}

## The parts of the model.
func _elements(path: String) -> Array:
	return model.elements(path, importer, _whole)

## What the file holds of a part of the model.
func _settings_of(key: String) -> Dictionary:
	var parts := key.split("/", true, 1)
	var kinds: Variant = config.get_value("params", SUBRESOURCES, {})
	var kind: Variant = kinds.get(parts[0], {}) if kinds is Dictionary else {}
	var settings: Variant = kind.get(parts[1], {}) if kind is Dictionary else {}
	return (settings as Dictionary).duplicate() if settings is Dictionary else {}

func _read_element(found: Dictionary) -> void:
	element = found
	stored = _settings_of(found.key)
	# Godot takes a loop from the name only while the file says nothing of the animation.
	if int(found.get("loop", 0)) != 0 and not stored.has(LOOP):
		stored[LOOP] = found.loop
	infos = {}
	_describe(ImportModel.options(found.category, stored))

func _value(name: String) -> Variant:
	var info: Dictionary = infos[name]
	if not stored.has(name):
		# A file from before this option keeps what Godot did then.
		return 0 if name == "gltf/texture_map_mode" else info.get("default")
	var value: Variant = stored[name]
	return value if int(info.type) in [typeof(value), TYPE_NIL, TYPE_OBJECT] else type_convert(value, int(info.type))

## Whether an option has an effect with the others as they are.
func _useful(name: String) -> bool:
	if not element.is_empty():
		return ImportModel.useful(element.category, name, _value)
	if infos.has("compress/high_quality_mode"):
		var mode := int(_value("compress/mode"))
		match name:
			"compress/high_quality_mode":
				return mode == 2 and _value("compress/high_quality")
			"compress/high_quality", "compress/hdr_compression":
				return mode == 2
			"compress/lossy_quality":
				return mode == 1
			"compress/normal_map":
				return mode != 0
			"compress/uastc_level", "compress/rdo_quality_loss":
				return mode == 4
	match name:
		"mipmaps/limit", "mipmaps/preserve_alpha_test_coverage":
			return importer != "texture" or _value("mipmaps/generate")
		"mipmaps/alpha_test_threshold":
			return _value("mipmaps/generate") and _value("mipmaps/preserve_alpha_test_coverage")
		"force/max_rate_hz":
			return _value("force/max_rate")
		"edit/loop_begin", "edit/loop_end":
			return int(_value("edit/loop_mode")) >= 2
		"msdf_pixel_range", "msdf_size":
			return _value("multichannel_signed_distance_field")
		"antialiasing", "oversampling", "subpixel_positioning", "keep_rounding_remainders":
			return importer != "font_data_dynamic" or not _value("multichannel_signed_distance_field")
		"generate_lightmap_uv2_texel_size":
			return _value("generate_lightmap_uv2")
		"crop_to_region", "trim_alpha_border_from_region":
			return int(_value("import_mode")) == 0
	return true

## An option that holds a file of the project, such as a script or a BoneMap.
func _is_resource(info: Dictionary) -> bool:
	return int(info.hint) == PROPERTY_HINT_RESOURCE_TYPE

## Godot writes the uid of a file it knows. Its path says more.
func _path(name: String) -> String:
	var path := str(_value(name))
	if not path.begins_with("uid://"):
		return path
	var id := ResourceUID.text_to_id(path)
	return ResourceUID.get_id_path(id) if ResourceUID.has_id(id) else str(stored.get(_fallback(name), path))

func _fallback(name: String) -> String:
	return name.get_base_dir().path_join("fallback_path")

func _is_part_path(name: String) -> bool:
	return not element.is_empty() and name.ends_with("/path")

## The animations a skeleton may take its rest pose from.
func _poses(path: String) -> Array:
	if int(_value("rest_pose/load_pose")) == 2:
		var library := _value("rest_pose/external_animation_library") as AnimationLibrary
		return Array(library.get_animation_list()).map(func(name: StringName) -> String: return str(name)) if library else []
	var names := []
	for found: Dictionary in _elements(path):
		if found.category == "animation":
			names.append(found.name)
	return names

## An option of the whole model, whichever ones are read.
func _whole(name: String) -> Variant:
	if config.has_section_key("params", name):
		return config.get_value("params", name)
	for option: Array in OPTIONS.scene + EXTRA["scene.glb"] + EXTRA["scene.fbx"]:
		if option[0] == name:
			return option[1]
	return null

## Whether the file changes something of a part. Godot writes the defaults too.
func _is_changed(found: Dictionary) -> bool:
	var settings := _settings_of(found.key)
	if settings.is_empty():
		return false
	for option: Array in ImportModel.options(found.category, settings):
		if settings.has(option[0]) and not engine._same_value(settings[option[0]], option[1]):
			return true
	return false

## The parts of the model as the panel lists them.
func _content(path: String) -> Array:
	var list := []
	var off := -1
	for found: Dictionary in _elements(path):
		var node: bool = found.key.begins_with("nodes/")
		if off >= 0 and found.depth <= off:
			off = -1
		var above := off >= 0
		if not above and node and _settings_of(found.key).get(ImportModel.SKIP[0], false):
			off = found.depth
		list.append({"key": found.key, "name": found.name, "icon": found.icon, "depth": found.depth, "editable": found.editable,
			"changed": found.editable and _is_changed(found), "skipped": above or off >= 0})
	return list

func list(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	var path := str(payload.get("path", ""))
	var properties := []
	for name: String in infos:
		if not _useful(name):
			continue
		var info: Dictionary = infos[name]
		var value: Variant = _value(name)
		var parts := name.split("/")
		var entry: Dictionary
		if _is_resource(info):
			var file := value as Resource
			entry = {"name": PREFIX + name, "kind": "string", "value": file.resource_path if file else "", "editable": true, "droppable": true}
			if file and file.resource_path.is_empty():
				entry.merge({"kind": "other", "value": null, "text": "%s intégré" % file.get_class(), "editable": false, "droppable": false}, true)
		elif name == "rest_pose/selected_animation":
			var poses := _poses(path)
			entry = {"name": PREFIX + name, "kind": "enum", "value": poses.find(value), "editable": true,
				"options": range(poses.size()).map(func(index: int) -> Dictionary: return {"label": poses[index], "value": index})}
		else:
			entry = engine._inspector_entry(info, _path(name) if _is_part_path(name) else value, true, "", "", PREFIX, [])
			if entry.kind in ["array", "dictionary", "resource"]:
				entry.merge({"kind": "other", "text": entry.text, "editable": false}, true)
			elif int(info.hint) == PROPERTY_HINT_FILE:
				entry.droppable = true
		entry.label = engine.project_settings._title(parts[-1])
		entry.group = " › ".join(Array(parts).slice(0, -1).map(engine.project_settings._title))
		if info.has("default") and entry.kind != "other" and not engine._same_value(value, info.default):
			entry.revert = {"default": true}
		properties.append(entry)
	var reply := {"importer": importer, "title": TITLES.get(importer, importer), "properties": properties}
	if payload.get("content", false):
		reply.elements = _content(path)
	return reply

## One entry of the file, `key=value`, as Godot writes it.
func _written(name: String, value: Variant) -> String:
	var file := ConfigFile.new()
	file.set_value("params", name, value)
	return file.encode_to_text().trim_prefix("[params]\n\n").trim_suffix("\n")

func _changes(values: Dictionary) -> Dictionary:
	if not element.is_empty():
		return _part_changes({element.key: values})
	var changes := []
	for name: String in values:
		# A ConfigFile holds no null: without its entry, an option is at its default.
		changes.append({"name": "params/" + name, "after": null if values[name] == null else _written(name, values[name])})
	return {"changes": changes, "order": infos.keys()}

## The entry that holds the settings of the parts, with new values for some of
## them. Everything else it holds stays, the parts the model lost included.
func _part_changes(parts: Dictionary) -> Dictionary:
	var kinds: Dictionary = config.get_value("params", SUBRESOURCES, {}).duplicate(true)
	var changes := []
	for key: String in parts:
		var names := key.split("/", true, 1)
		var kind: Dictionary = kinds.get_or_add(names[0], {})
		var settings: Dictionary = kind.get(names[1], {})
		var loop := 0
		for found: Dictionary in _elements(_file):
			if found.key == key:
				loop = int(found.get("loop", 0))
		if loop != 0 and not settings.has(LOOP):
			settings[LOOP] = loop
		for name: String in parts[key]:
			var value: Variant = parts[key][name]
			if value == null or (infos.has(name) and engine._same_value(value, infos[name].default) and not (name == LOOP and loop != 0)):
				settings.erase(name)
			else:
				settings[name] = value
			# Godot extracts a material again as long as the model asks it to.
			if name.begins_with("use_external/") and int(_whole("materials/extract")) != 0 and changes.is_empty():
				changes.append({"name": "params/materials/extract", "after": _written("materials/extract", 0)})
		if settings.is_empty():
			kind.erase(names[1])
		else:
			kind[names[1]] = settings
		if kind.is_empty():
			kinds.erase(names[0])
	changes.append({"name": "params/" + SUBRESOURCES, "after": _written(SUBRESOURCES, kinds)})
	return {"changes": changes, "order": []}

## Where a part goes, as Godot notes it: the uid of a file it knows, and its path.
func _place(name: String, path: String) -> Dictionary:
	var id := ResourceLoader.get_resource_uid(path) if ResourceLoader.exists(path) else ResourceUID.INVALID_ID
	return {name: ResourceUID.id_to_text(id) if id != ResourceUID.INVALID_ID else path, _fallback(name): null if path.is_empty() else path}

## Every mesh or animation without a file of its own gets one next to the model.
func _save_all(kind: String) -> Dictionary:
	var parts := {}
	var taken := []
	for found: Dictionary in _elements(_file):
		if not found.key.begins_with(kind + "/") or not found.editable or parts.has(found.key) or _settings_of(found.key).get("save_to_file/enabled", false):
			continue
		var file := "res://" + _file.get_base_dir().path_join(str(found.name).validate_filename() + ".res")
		if file in taken or FileAccess.file_exists(file):
			return {"error": "%s existe déjà : choisissez un autre fichier pour « %s »." % [file, found.name]}
		taken.append(file)
		parts[found.key] = {"save_to_file/enabled": true}.merged(_place("save_to_file/path", file))
	return {"error": "Chacun a déjà son fichier."} if parts.is_empty() else _part_changes(parts)

func edit(payload: Variant) -> Dictionary:
	var error := _read(payload)
	if not error.is_empty():
		return {"error": error}
	_file = str(payload.path)
	if payload.has("save_all"):
		return _save_all(payload.save_all)
	if payload.has("preset"):
		return _changes(PRESETS[payload.preset])
	var name := str(payload.get("property", "")).trim_prefix(PREFIX)
	if not infos.has(name):
		return {"error": "Ce fichier n’a plus ce réglage."}
	var info: Dictionary = infos[name]
	var raw: Variant = payload.get("value")
	if engine._wants_default(raw):
		return _changes({name: info.default})
	if name == "rest_pose/selected_animation":
		var poses := _poses(_file)
		return _changes({name: poses[int(raw)]}) if (raw is float or raw is int) and int(raw) in range(poses.size()) else {"error": "Cette animation n’existe plus."}
	if name == "node/node_type":
		var type := str(raw).strip_edges()
		if not type.is_empty() and not _is_node_type(type):
			return {"error": "%s n’est pas un type de nœud." % type}
		return _changes({name: type})
	if int(info.hint) == PROPERTY_HINT_SAVE_FILE:
		var path := str(raw).strip_edges()
		if not path.is_empty() and not path.begins_with("res://"):
			path = "res://" + path
		if not path.is_empty() and (not ("*." + path.get_extension()) in str(info.hint_string).split(",") or not DirAccess.dir_exists_absolute(path.get_base_dir())):
			return {"error": "Entrez un fichier d’un dossier du projet, qui finit par %s." % str(info.hint_string).replace("*", "").replace(",", ", ")}
		if path != _path(name) and FileAccess.file_exists(path):
			return {"error": "%s existe déjà : la réimportation l’écraserait." % path}
		return _changes(_place(name, path))
	if _is_resource(info) or int(info.hint) == PROPERTY_HINT_FILE:
		var path := str(raw).strip_edges()
		if not path.is_empty() and not (path.begins_with("res://") and ResourceLoader.exists(path)):
			return {"error": "Entrez le chemin d’un fichier du projet, par exemple res://import.gd."}
		if _is_part_path(name):
			if not path.is_empty() and not load(path) is Material:
				return {"error": "%s n’est pas un matériau." % path}
			return _changes(_place(name, path))
		if not _is_resource(info):
			return _changes({name: path})
		var file := load(path) if not path.is_empty() else null
		if file and not Array(str(info.hint_string).split(",")).any(func(type: String) -> bool: return file.is_class(type)):
			return {"error": "%s n’est pas un script." % path if info.hint_string == "Script" else "%s n’est pas de ce type : %s." % [path, info.hint_string]}
		return _changes({name: file})
	var value: Variant = engine._field_value(int(info.type), raw, null)
	return {"error": "Valeur invalide pour ce réglage."} if value == null else _changes({name: value})

func _is_node_type(type: String) -> bool:
	if ClassDB.class_exists(type):
		return ClassDB.is_parent_class(type, "Node") and ClassDB.can_instantiate(type)
	return ProjectSettings.get_global_class_list().any(func(found: Dictionary) -> bool: return found["class"] == type and _is_node_type(found.base))
