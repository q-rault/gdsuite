extends SceneTree
## Experiments 1 and 2: can an addon take the .gd extension over from Godot's
## own GDScript, without patching the engine?
##
##   godot --headless --path <project> --script probe_language.gd


class OtherLanguage extends ScriptLanguageExtension:
	var ext := "gd"

	func _get_name() -> String:
		return "GDCompile " + ext

	func _get_type() -> String:
		return "GDCompileScript" + ext.capitalize()

	func _get_extension() -> String:
		return ext


class InterceptingLoader extends ResourceFormatLoader:
	var seen: Array[String] = []

	func _get_recognized_extensions() -> PackedStringArray:
		return PackedStringArray(["gd"])

	func _handles_type(type: StringName) -> bool:
		return type in [&"Script", &"GDScript", &""]

	func _get_resource_type(path: String) -> String:
		return "GDScript" if path.get_extension() == "gd" else ""

	func _load(path: String, _original: String, _threads: bool, _cache_mode: int) -> Variant:
		seen.append(path)
		# Any compiler could look at the source here, but something still
		# has to run the script: that is Godot's GDScript again.
		var script := GDScript.new()
		script.source_code = FileAccess.get_file_as_string(path)
		return script if script.reload() == OK else ERR_PARSE_ERROR


func _init() -> void:
	print("Godot ", Engine.get_version_info().string)
	var names: Array[String] = []
	for i in Engine.get_script_language_count():
		names.append(Engine.get_script_language(i).get_class())
	print("Languages: ", names)

	var same := OtherLanguage.new()
	print("1a. Register a language for .gd: ", error_string(Engine.register_script_language(same)))
	var other := OtherLanguage.new()
	other.ext = "gdc"
	print("1b. Register a language for .gdc: ", error_string(Engine.register_script_language(other)))
	Engine.unregister_script_language(other)

	var loader := InterceptingLoader.new()
	ResourceLoader.add_resource_format_loader(loader, true)
	var script: Script = ResourceLoader.load("res://player/player.gd", "", ResourceLoader.CACHE_MODE_IGNORE)
	print("2. A loader put first for .gd sees ", loader.seen, " and gives a ", script.get_class() if script else "null")
	ResourceLoader.remove_resource_format_loader(loader)
	quit()
