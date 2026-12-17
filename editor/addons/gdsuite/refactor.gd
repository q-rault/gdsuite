@tool
extends Node
## Rename Symbol in the script editor, from the name at the
## caret, by `gdsuite references`, in a dock at the bottom (`symbol_panel.gd`)
## laid out as Godot's own Rename Symbol. A rename changes the places ticked,
## and starts with those the analysis can't tell about unticked. Scripts
## open in the editor change there, in one undo step each; the others on disk.

const ScriptEdits = preload("script_edits.gd")
const SymbolPanel = preload("symbol_panel.gd")
const CodeMenu = preload("code_menu.gd")
## The editor's text, for gdsuite to read.
const SOURCE_FILE := "user://gdsuite_references_source.gd"

## Runs gdsuite and waits: Runner.run_now.
var run_now: Callable
## Told the paths of the scripts a rename wrote, so a check follows.
var written: Callable
## Adds and removes the dock: the plugin's add_dock and remove_dock.
var add_dock: Callable
var remove_dock: Callable

var _panel: SymbolPanel
var _host: EditorDock
## What the dock lists: {script, at}, to list it again.
var _pending := {}


func _ready() -> void:
	_panel = SymbolPanel.new()
	_panel.name_changed.connect(_check_name)
	_panel.rename_confirmed.connect(_apply)
	_panel.refresh_requested.connect(func() -> void: _list(null))


## Takes the dock out of the editor.
func undock() -> void:
	if _host != null:
		remove_dock.call(_host)
		_host.queue_free()
		_host = null
	elif is_instance_valid(_panel):
		_panel.queue_free()


## Lists the places of the name at the caret, to rename those ticked.
func rename(code_edit: CodeEdit) -> void:
	if code_edit.get_word_under_caret() == "":
		return
	# gdsuite reads the other scripts from disk.
	_save_open_scripts()
	_pending = { "script": ScriptEdits.current_path(), "at": _caret(code_edit) }
	_list(code_edit)


## Asks gdsuite for the places of the name `_pending` points at, with the
## editor's text when `code_edit` is given, and shows them in the dock.
func _list(code_edit: CodeEdit) -> void:
	if _pending.is_empty():
		return
	var args := ["references", _pending.script, _pending.at, "--report", "json"]
	var result := _run(code_edit, args, code_edit != null)
	var json: Variant = result.get("json")
	if not json is Dictionary:
		ScriptEdits.toast("Rename Symbol: %s" % _reason(result), true)
		return
	_show_dock()
	_panel.show_places(str(json.name), json.get("places", []), json.get("maybe", []))


func _show_dock() -> void:
	if _host == null:
		_host = EditorDock.new()
		_host.title = "Symbols"
		_host.layout_key = "gdsuite_symbols"
		_host.dock_icon = CodeMenu.mark_icon()
		_host.default_slot = EditorDock.DOCK_SLOT_BOTTOM
		_host.available_layouts = (
			EditorDock.DOCK_LAYOUT_HORIZONTAL | EditorDock.DOCK_LAYOUT_FLOATING
		)
		_host.add_child(_panel)
		add_dock.call(_host)
	_host.make_visible()


## Whether the new name can be given: a dry run, after which the dock says
## why not. A doubt is no reason: the dock lists those places unticked.
func _check_name(new_name: String) -> void:
	if new_name == "" or _pending.is_empty():
		return
	var args := [
		"rename", _pending.script, _pending.at, new_name, "--dry-run", "--report", "json",
	]
	var result: Dictionary = run_now.call(PackedStringArray(args), true)
	if result.get("json") is Dictionary:
		_panel.set_name_check("")
		return
	var reason := _reason(result)
	_panel.set_name_check("" if "may use the name" in reason else reason.get_slice("\n", 0))


## Writes the new name at each place ticked.
func _apply(new_name: String, places: Array) -> void:
	var by_file := {}
	for edit: Dictionary in places:
		var file := "res://" + str(edit.file)
		if not by_file.has(file):
			by_file[file] = []
		by_file[file].append(edit)
	var old_name := _panel.old_name()
	var changed := PackedStringArray()
	for file: String in by_file:
		# Last first, so the columns of the others stay right.
		var edits: Array = by_file[file]
		edits.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
			return [int(a.line), int(a.column)] > [int(b.line), int(b.column)])
		var code_edit := ScriptEdits.code_edit_for(file)
		if code_edit != null:
			code_edit.begin_complex_operation()
			for edit: Dictionary in edits:
				var line := int(edit.line) - 1
				var column := int(edit.column) - 1
				var text := code_edit.get_line(line)
				if text.substr(column, old_name.length()) == old_name:
					code_edit.set_line(line, _replaced(text, column, old_name, new_name))
			code_edit.end_complex_operation()
			code_edit.text_changed.emit()
			_save(file, code_edit)
		else:
			var lines := FileAccess.get_file_as_string(file).split("\n")
			for edit: Dictionary in edits:
				var line := int(edit.line) - 1
				var column := int(edit.column) - 1
				var at_name := line < lines.size()
				if at_name and lines[line].substr(column, old_name.length()) == old_name:
					lines[line] = _replaced(lines[line], column, old_name, new_name)
			var out := FileAccess.open(file, FileAccess.WRITE)
			if out == null:
				ScriptEdits.toast("could not write " + file, true)
				continue
			out.store_string("\n".join(lines))
			out.close()
			ScriptEdits.reload_file(file)
			EditorInterface.get_resource_filesystem().update_file(file)
		changed.append(file)
	if written.is_valid():
		written.call(changed)
	ScriptEdits.toast("renamed %s to %s in %d script%s" % [
		old_name, new_name, changed.size(), "" if changed.size() == 1 else "s",
	])
	_panel.clear()


## `text` with `old_name`, at `column`, replaced by `new_name`.
static func _replaced(text: String, column: int, old_name: String, new_name: String) -> String:
	return text.left(column) + new_name + text.substr(column + old_name.length())


## Saves the scripts open in the editor with unsaved changes.
func _save_open_scripts() -> void:
	var script_editor := EditorInterface.get_script_editor()
	for script: Script in script_editor.get_open_scripts():
		var code_edit := ScriptEdits.code_edit_for(script.resource_path)
		if code_edit != null and code_edit.get_version() != code_edit.get_saved_version():
			_save(script.resource_path, code_edit)


static func _save(path: String, code_edit: CodeEdit) -> void:
	var script := load(path) as Script
	if script == null:
		return
	script.source_code = code_edit.text
	ResourceSaver.save(script)
	code_edit.tag_saved_version()


## LINE:COLUMN of the caret's name, from 1, at its first character.
static func _caret(code_edit: CodeEdit) -> String:
	var line := code_edit.get_caret_line()
	var column := code_edit.get_caret_column()
	var text := code_edit.get_line(line)
	while column > 0 and _is_name_char(text.unicode_at(column - 1)):
		column -= 1
	return "%d:%d" % [line + 1, column + 1]


static func _is_name_char(c: int) -> bool:
	return (
		(c >= 48 and c <= 57) or (c >= 65 and c <= 90) or (c >= 97 and c <= 122) or c == 95
		or c > 127
	)


## Runs gdsuite on the editor's text, unsaved or not, with `--source`.
func _run(code_edit: CodeEdit, args: Array, with_source: bool) -> Dictionary:
	var full := PackedStringArray(args)
	if with_source:
		var file := FileAccess.open(SOURCE_FILE, FileAccess.WRITE)
		if file != null:
			file.store_string(code_edit.text)
			file.close()
			full.append_array(["--source", ProjectSettings.globalize_path(SOURCE_FILE)])
	return run_now.call(full, true)


static func _reason(result: Dictionary) -> String:
	var output := str(result.get("output", "")).strip_edges()
	return output.trim_prefix("error: ") if output != "" else "gdsuite gave no answer"
