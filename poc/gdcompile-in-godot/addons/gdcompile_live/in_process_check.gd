extends RefCounted
## Experiment 3: what gdcompile does, inside the Godot that is already running
## (the editor), instead of in a headless Godot started for each check.
##
## Each script is compiled again from its source into a new GDScript that is
## not put in the resource cache, so the scripts the editor and the game use
## are left alone, and its errors are taken from a Logger, as gdcompile does.


class Collector extends Logger:
	var _mutex := Mutex.new()
	var entries: Array[Dictionary] = []

	func _log_error(_function: String, file: String, line: int, code: String, rationale: String,
			_editor_notify: bool, error_type: int, _backtrace: Array[ScriptBacktrace]) -> void:
		if error_type != ERROR_TYPE_SCRIPT:
			return
		_mutex.lock()
		entries.append({"file": file, "line": line, "message": rationale if rationale != "" else code})
		_mutex.unlock()


## Compiles each of `paths` ("res://" .gd files) and returns what is wrong:
## [{path, line, message}].
static func check(paths: PackedStringArray) -> Array[Dictionary]:
	var collector := Collector.new()
	var found: Array[Dictionary] = []
	var seen := {}
	OS.add_logger(collector)
	for path in paths:
		collector.entries.clear()
		var script := GDScript.new()
		script.source_code = FileAccess.get_file_as_string(path)
		# Its own path, without taking the cached script's place: a class_name
		# is then not taken for a second class with that name.
		script.set_path_cache(path)
		if script.reload() == OK:
			continue
		for entry in collector.entries:
			var message: String = entry.message
			if message.begins_with("Parse Error: "):
				message = message.substr(13)
			if message.ends_with("Failed to compile depended scripts."):
				continue
			# An error in a script this one uses is that script's error.
			var file: String = entry.file if entry.file.begins_with("res://") else path
			var key := "%s:%d:%s" % [file, entry.line, message]
			if seen.has(key):
				continue
			seen[key] = true
			found.append({"path": file, "line": entry.line, "message": message})
	OS.remove_logger(collector)
	return found


## Every .gd file under `dir`, skipping addons/ and hidden folders.
static func scripts_in(dir := "res://") -> PackedStringArray:
	var found := PackedStringArray()
	for file in DirAccess.get_files_at(dir):
		if file.get_extension() == "gd":
			found.append(dir.path_join(file))
	for sub in DirAccess.get_directories_at(dir):
		if sub.begins_with(".") or (dir == "res://" and sub == "addons"):
			continue
		found.append_array(scripts_in(dir.path_join(sub)))
	return found


const LOAD_PATTERN := "(?:load|ResourceLoader\\.load|change_scene_to_file)\\(\\s*\"(res://[^\"]+)\""


## gdcompile's missing-resource rule for one script's text: a load() of a
## literal path that does not exist. Godot's validator only checks preload().
## [{line, message}]
static func missing_resources(source: String) -> Array[Dictionary]:
	var found: Array[Dictionary] = []
	var regex := RegEx.create_from_string(LOAD_PATTERN)
	var lines := source.split("\n")
	for i in lines.size():
		var line := lines[i]
		if line.strip_edges().begins_with("#"):
			continue
		for m in regex.search_all(line):
			var path := m.get_string(1)
			if not ResourceLoader.exists(path) and not FileAccess.file_exists(path):
				found.append({"line": i + 1, "message": "\"%s\" does not exist" % path})
	return found
