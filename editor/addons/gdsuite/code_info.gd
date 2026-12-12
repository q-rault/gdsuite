@tool
extends Node
## What the script editor shows besides the check's problems: the functions,
## signals and constants nothing in the project names (`gdsuite unused`), and
## how much of each script is typed (`gdsuite typing`), in the script
## editor's status bar. Both are asked again a moment after saves stop.

signal changed

const Problem = preload("problem.gd")
const Settings = preload("settings.gd")
const ScriptEdits = preload("script_edits.gd")

## The Runner.
var runner: RefCounted
## Called with the current CodeEdit to add the types of its script.
var add_all_types: Callable

## "res://path" -> [problem] of what nothing uses.
var _unused := {}
## "res://path" -> {declarations, typed, can_add_type}.
var _typing := {}
var _debounce: Timer
## CodeEdit instance id -> the status bar button added next to it.
var _buttons := {}


func _ready() -> void:
	_debounce = Timer.new()
	_debounce.one_shot = true
	_debounce.wait_time = 1.5
	_debounce.timeout.connect(refresh)
	add_child(_debounce)


func _exit_tree() -> void:
	for id: int in _buttons:
		var button: Variant = _buttons[id]
		if is_instance_valid(button):
			(button as Node).queue_free()
	_buttons.clear()


## Asks again once the saves stop.
func saved() -> void:
	_debounce.start()


func refresh() -> void:
	if runner == null or runner.program == "":
		return
	if Settings.value(Settings.UNUSED):
		runner.run(PackedStringArray(["unused", "--report", "json"]), _on_unused)
	elif not _unused.is_empty():
		_unused.clear()
		changed.emit()
	if Settings.value(Settings.TYPING_STATUS):
		runner.run(PackedStringArray(["typing", "--report", "json"]), _on_typing)
	else:
		_typing.clear()
		_show_status()


## The problems the script editor shows for the script at `path`. Godot marks
## its own errors and warnings in the code already: the compile check's only
## show with "Compile problems in the code" on, and then only the warnings,
## for Godot's own warnings in the code can be turned off and its errors not.
func problems_in_code(store: RefCounted, path: String) -> Array:
	var compile_warnings: bool = Settings.value(Settings.COMPILE_IN_CODE)
	# A script that is not formatted has no line to mark.
	var problems: Array = store.problems_for(path).filter(
		func(p: Dictionary) -> bool:
			if p.source == Problem.SOURCE_FORMAT:
				return false
			if p.source == Problem.SOURCE_TYPES:
				return compile_warnings and p.severity != "error" and p.rule != "gdscript-error"
			return true
	)
	problems.append_array(unused_in(path))
	return problems


## Whether the project may run (F5 and the like): with errors in the
## Problems dock, says so, or says why it doesn't run, as the settings ask.
func may_run(store: RefCounted) -> bool:
	var warn: bool = Settings.value(Settings.WARN_BEFORE_PLAY)
	var block: bool = Settings.value(Settings.BLOCK_PLAY)
	if not (warn or block):
		return true
	var errors: int = store.counts()["errors"]
	if errors == 0:
		return true
	var what := "%d error%s in the Problems dock" % [errors, "" if errors == 1 else "s"]
	if block:
		var why := 'Not running: %s. Fix them, or turn off "Don\'t run with errors".' % what
		ScriptEdits.toast(why, true)
		return false
	ScriptEdits.toast("Running with %s." % what, true)
	return true


## What nothing uses in the script at `path`, as problems of the script editor.
func unused_in(path: String) -> Array:
	return _unused.get(path, []) if Settings.value(Settings.UNUSED) else []


func _on_unused(result: Dictionary) -> void:
	var text := str(result.get("output", "")).strip_edges()
	var list: Variant = JSON.parse_string(text) if text.begins_with("[") else null
	if not list is Array:
		return
	_unused.clear()
	for entry: Dictionary in list:
		var path := "res://" + str(entry.file)
		if not _unused.has(path):
			_unused[path] = []
		var kind := str(entry.get("kind", ""))
		var kinds := { "func": "function", "signal": "signal", "const": "constant" }
		var what: String = kinds.get(kind, kind)
		_unused[path].append({
			"file": path,
			"line": int(entry.line),
			"name": str(entry.name),
			"severity": "info",
			"source": Problem.SOURCE_UNUSED,
			"rule": "",
			"message": 'Nothing in the project uses the %s "%s".' % [what, entry.name],
			"fixable": false,
		})
	changed.emit()


func _on_typing(result: Dictionary) -> void:
	var json: Variant = result.get("json")
	if not json is Dictionary:
		return
	_typing.clear()
	for file: Dictionary in json.get("files", []):
		_typing["res://" + str(file.file)] = file
	_show_status()


## The share of typed declarations of the script being edited, next to the
## line and column in the script editor's status bar.
func _show_status() -> void:
	var code_edit := ScriptEdits.current_code_edit()
	for id: int in _buttons.keys():
		var button: Variant = _buttons[id]
		if not is_instance_valid(button):
			_buttons.erase(id)
		elif id != (code_edit.get_instance_id() if code_edit != null else 0):
			(button as Control).visible = false
	if code_edit == null:
		return
	var info: Variant = _typing.get(ScriptEdits.current_path())
	var button := _button_for(code_edit)
	if button == null:
		return
	var off: bool = not Settings.value(Settings.TYPING_STATUS)
	if off or not info is Dictionary or int(info.declarations) == 0:
		button.visible = false
		return
	var percent := 100.0 * int(info.typed) / int(info.declarations)
	button.text = "%d %% typed" % floori(percent)
	var can_add := int(info.get("can_add_type", 0))
	var typed := int(info.typed)
	button.tooltip_text = "%d of %d declarations have a type." % [typed, int(info.declarations)]
	if can_add > 0:
		button.tooltip_text += "\nClick to add the %d type%s gdanalyzer can infer." % [
			can_add, "" if can_add == 1 else "s",
		]
	button.disabled = can_add == 0
	button.visible = true


func script_changed() -> void:
	_show_status()


## The button in the status bar under `code_edit`, made the first time:
## none when the script editor isn't laid out as expected.
func _button_for(code_edit: CodeEdit) -> Button:
	var id := code_edit.get_instance_id()
	if _buttons.has(id) and is_instance_valid(_buttons[id]):
		return _buttons[id]
	var bar := _status_bar(code_edit)
	if bar == null:
		return null
	var button := Button.new()
	button.flat = true
	button.focus_mode = Control.FOCUS_NONE
	button.add_theme_font_size_override("font_size", bar.get_theme_font_size("font_size", "Label"))
	button.pressed.connect(func() -> void:
		if add_all_types.is_valid():
			add_all_types.call(code_edit))
	var place := _place_in(bar)
	bar.add_child(button)
	bar.move_child(button, place)
	_buttons[id] = button
	return button


## The script editor's status bar: the HBoxContainer of the code editor
## holding `code_edit` that has separators (the error and warning counts,
## zoom, line and column).
static func _status_bar(code_edit: CodeEdit) -> HBoxContainer:
	var holder := code_edit.get_parent()
	while holder != null and not holder.get_class().begins_with("CodeTextEditor"):
		holder = holder.get_parent()
	if holder == null:
		return null
	for child in holder.get_children(true):
		if child is HBoxContainer and child.get_children(true).any(
			func(c: Node) -> bool: return c is VSeparator
		):
			return child
	return null


## Where the button goes: after Godot's error and warning counts, before
## the first separator.
static func _place_in(bar: HBoxContainer) -> int:
	for child in bar.get_children(true):
		if child is VSeparator:
			return child.get_index(true)
	return bar.get_child_count(true)
