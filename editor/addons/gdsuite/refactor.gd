@tool
extends Node
## Rename Symbol and Find Usages in the script editor, from the name at the
## caret, by `gdsuite rename` and `gdsuite references`. A rename lists the
## places first, and writes nothing when the analysis has a doubt. Scripts
## open in the editor change there, in one undo step each; the others on disk.

const ScriptEdits = preload("script_edits.gd")
const PlacesDialog = preload("places_dialog.gd")
## The editor's text, for gdsuite to read.
const SOURCE_FILE := "user://gdsuite_references_source.gd"

## Runs gdsuite and waits: Runner.run_now.
var run_now: Callable
## Told the paths of the scripts a rename wrote, so a check follows.
var written: Callable

var _places: PlacesDialog
var _rename: ConfirmationDialog
var _name_edit: LineEdit
var _rename_list: Tree
var _rename_note: Label
## Waits for the typing to pause before listing the places.
var _preview_timer: Timer
## What the rename dialog is about: {script, line, column, old_name, edits}.
var _pending := {}


func _ready() -> void:
	_places = PlacesDialog.new()
	EditorInterface.get_base_control().add_child(_places)
	_rename = ConfirmationDialog.new()
	_rename.title = "Rename Symbol"
	_rename.ok_button_text = "Rename"
	_rename.min_size = Vector2i(640, 380) * EditorInterface.get_editor_scale()
	var box := VBoxContainer.new()
	_rename.add_child(box)
	_name_edit = LineEdit.new()
	_preview_timer = Timer.new()
	_preview_timer.one_shot = true
	_preview_timer.wait_time = 0.35
	_preview_timer.timeout.connect(_preview)
	add_child(_preview_timer)
	_name_edit.text_changed.connect(func(_text: String) -> void:
		_rename.get_ok_button().disabled = true
		_preview_timer.start())
	_name_edit.text_submitted.connect(func(_text: String) -> void: _confirm())
	box.add_child(_name_edit)
	_rename_note = Label.new()
	_rename_note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_rename_note)
	_rename_list = Tree.new()
	_rename_list.columns = 2
	_rename_list.hide_root = true
	_rename_list.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_rename_list.set_column_expand(0, false)
	_rename_list.set_column_custom_minimum_width(0, 240 * EditorInterface.get_editor_scale())
	box.add_child(_rename_list)
	_rename.confirmed.connect(_apply)
	EditorInterface.get_base_control().add_child(_rename)


func _exit_tree() -> void:
	for dialog: Node in [_places, _rename]:
		if is_instance_valid(dialog):
			dialog.queue_free()


## The places of the name at the caret, listed.
func find_usages(code_edit: CodeEdit) -> void:
	var script := ScriptEdits.current_path()
	var at := _caret(code_edit)
	var result := _run(code_edit, ["references", script, at, "--report", "json"], true)
	var json: Variant = result.get("json")
	if not json is Dictionary:
		ScriptEdits.toast("Find Usages: " + _reason(result), true)
		return
	var places: Array = []
	for place: Dictionary in json.get("places", []):
		places.append({
			"file": place.file, "line": place.line, "column": place.column, "text": place.code,
		})
	for maybe: Dictionary in json.get("maybe", []):
		places.append({
			"file": maybe.file, "line": maybe.line, "maybe": true,
			"text": "maybe: " + str(maybe.reason),
		})
	var count: int = json.get("places", []).size()
	var summary := '"%s": %d place%s.' % [json.name, count, "" if count == 1 else "s"]
	if not json.get("maybe", []).is_empty():
		summary += " Greyed: places that may use it, where the analysis can't tell."
	_places.show_places("Usages of %s" % json.name, summary, places)


## Asks for the new name of the name at the caret.
func rename(code_edit: CodeEdit) -> void:
	var script := ScriptEdits.current_path()
	var name := code_edit.get_word_under_caret()
	if name == "":
		return
	_pending = { "script": script, "at": _caret(code_edit), "old_name": name, "edits": [] }
	_name_edit.text = name
	_name_edit.select_all()
	_rename_note.text = ""
	_rename_list.clear()
	_rename.get_ok_button().disabled = true
	_rename.popup_centered()
	_name_edit.grab_focus.call_deferred()


## Lists the places the new name would go: a dry run, after saving the open
## scripts (gdsuite reads them from disk).
func _preview() -> void:
	var new_name := _name_edit.text.strip_edges()
	_rename_list.clear()
	_pending.edits = []
	_rename.get_ok_button().disabled = true
	if new_name == "" or new_name == _pending.old_name:
		_rename_note.text = ""
		return
	_save_open_scripts()
	var args := ["rename", _pending.script, _pending.at, new_name, "--dry-run", "--report", "json"]
	var result: Dictionary = run_now.call(PackedStringArray(args), true)
	var json: Variant = result.get("json")
	if not json is Dictionary:
		_rename_note.text = _reason(result)
		return
	_pending.edits = json.get("edits", [])
	var scripts := {}
	var root := _rename_list.create_item()
	for edit: Dictionary in _pending.edits:
		scripts[edit.file] = true
		var item := _rename_list.create_item(root)
		item.set_text(0, "%s:%d" % [edit.file, int(edit.line)])
		item.set_text(1, _line_of("res://" + str(edit.file), int(edit.line)).strip_edges())
	_rename_note.text = (
		"%d place%s in %d script%s. Scripts open in the editor change there (Ctrl+Z undoes"
		+ " it); the others on disk."
	) % [
		_pending.edits.size(), "" if _pending.edits.size() == 1 else "s",
		scripts.size(), "" if scripts.size() == 1 else "s",
	]
	_rename.get_ok_button().disabled = _pending.edits.is_empty()


func _confirm() -> void:
	if not _preview_timer.is_stopped():
		_preview_timer.stop()
		_preview()
	if not _rename.get_ok_button().disabled:
		_apply()
		_rename.hide()


## Writes the new name at each place listed.
func _apply() -> void:
	var new_name := _name_edit.text.strip_edges()
	var by_file := {}
	for edit: Dictionary in _pending.get("edits", []):
		var file := "res://" + str(edit.file)
		if not by_file.has(file):
			by_file[file] = []
		by_file[file].append(edit)
	var old_name: String = _pending.old_name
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


static func _line_of(file: String, line: int) -> String:
	var code_edit := ScriptEdits.code_edit_for(file)
	if code_edit != null and line - 1 < code_edit.get_line_count():
		return code_edit.get_line(line - 1)
	var lines := FileAccess.get_file_as_string(file).split("\n")
	return lines[line - 1] if line - 1 < lines.size() else ""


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
