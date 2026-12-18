@tool
extends RefCounted
## Godot's marks in the code, replaced by GDSuite's underlines when "Compile
## problems in the code" is on: Godot's red line and its error under the
## code are hidden, and each error it finds, as you type, is underlined
## instead; Godot's tint of its warnings is hidden too (godot_warnings.gd),
## as the check's compile warnings are underlined. The × and ⚠ buttons under
## the code still list them. Godot finds them as before; only how they are
## shown changes. Turned off, Godot's own marks come back.
##
## Godot gives a plugin no list of its errors: they are read from its
## script editor, the list of the × button and the error under the code. If
## a Godot version lays them out otherwise, nothing is hidden.

const Problem = preload("problem.gd")
const GodotWarnings = preload("godot_warnings.gd")

## What Godot's script editor sends when it marks the errors again: after
## checking the script, and after Editor Settings change its colours.
const REMARKED := ["validate_script", "load_theme_settings"]
## The colour Godot gives a line with an error.
const MARK_COLOR := "text_editor/theme/highlighting/mark_color"
## Godot's error under the code: "Error at (10, 9): …", in the editor's
## language. Only the numbers are read.
static var _at_line_column := _regex("\\((\\d+),\\s*(\\d+)\\)")
## The name an error is about, quoted in its message: "add_coin()".
static var _quoted_name := _regex('"([A-Za-z_][A-Za-z_0-9]*)(\\(\\))?"')
## A row of the × button's list: "Line 10: …", in the editor's language.
static var _row := _regex("^\\D*(\\d+)[^:：]*[:：]\\s*(.*)$")

## Whether Godot's errors and warnings are shown as underlines: only with
## GDSuite's own, or nothing would show them.
var enabled := false
## Called with a CodeEdit when Godot has checked it again.
var changed := Callable()
## CodeEdit instance id -> [the CodeTextEditor, the Callable on its
## REMARKED signals].
var _watched := {}
## CodeEdit instance ids whose errors are shown as underlines.
var _hidden := {}


static func _regex(pattern: String) -> RegEx:
	var regex := RegEx.new()
	regex.compile(pattern)
	return regex


## Follows Godot's checks of the script in `code_edit`.
func watch(code_edit: CodeEdit) -> void:
	var id := code_edit.get_instance_id()
	if _watched.has(id):
		return
	var editor := code_edit.get_parent()
	if editor == null or not editor.has_signal("validate_script"):
		return
	# Deferred: Godot marks the errors when it gets the same signal.
	var on_validate := func() -> void: _validated.call_deferred(code_edit)
	for name: String in REMARKED:
		if editor.has_signal(name):
			editor.connect(name, on_validate)
	_watched[id] = [editor, on_validate]


## Godot's errors in `code_edit`, as problems to underline: none when the
## setting is off. Hides Godot's own marks of them, or shows them again.
func problems(code_edit: CodeEdit, path: String) -> Array:
	GodotWarnings.follow(enabled)
	if not is_instance_valid(code_edit):
		return []
	var parts := _parts(code_edit)
	if parts.is_empty():
		return []
	if not enabled:
		_show_godots(code_edit, parts)
		return []
	var found := _read(parts, path)
	_hide_godots(code_edit, parts, found)
	return found


## Shows Godot's marks again everywhere, when the addon is turned off.
func release() -> void:
	for id: int in _watched:
		var code_edit := instance_from_id(id) as CodeEdit
		var editor: Object = _watched[id][0]
		for name: String in REMARKED:
			if is_instance_valid(editor) and editor.is_connected(name, _watched[id][1]):
				editor.disconnect(name, _watched[id][1])
		if is_instance_valid(code_edit):
			var parts := _parts(code_edit)
			if not parts.is_empty():
				_show_godots(code_edit, parts)
	_watched.clear()
	_hidden.clear()
	GodotWarnings.follow(false)


func _validated(code_edit: CodeEdit) -> void:
	if is_instance_valid(code_edit) and changed.is_valid():
		changed.call(code_edit)


## Godot's error under the code and the list of the × button, or {} when
## the script editor isn't laid out as expected.
static func _parts(code_edit: CodeEdit) -> Dictionary:
	var editor := code_edit.get_parent()
	if editor == null or not editor.has_signal("validate_script"):
		return {}
	var status: RichTextLabel = null
	for child in editor.get_children():
		if child is HBoxContainer:
			for item in child.get_children():
				if item is RichTextLabel:
					status = item
					break
	# The list of the × button comes after the warnings' list, under the code.
	var panels := []
	var split := editor.get_parent()
	if split != null:
		for child in split.get_children():
			if child is RichTextLabel:
				panels.append(child)
	if status == null or panels.size() < 2:
		return {}
	return { "status": status, "list": panels[panels.size() - 1] }


## The errors in Godot's list, the first one at its column.
static func _read(parts: Dictionary, path: String) -> Array:
	var found := []
	var first := Vector2i(-1, -1)
	var at := _at_line_column.search((parts.status as RichTextLabel).get_parsed_text())
	if at != null:
		first = Vector2i(int(at.get_string(1)), int(at.get_string(2)))
	for row: String in (parts.list as RichTextLabel).get_parsed_text().split("\n", false):
		var found_row := _row.search(row.strip_edges())
		if found_row == null:
			continue
		var line := int(found_row.get_string(1))
		var problem := {
			"file": path,
			"line": line,
			"severity": "error",
			"message": found_row.get_string(2).strip_edges(),
			"source": Problem.SOURCE_TYPES,
			"rule": "gdscript-error",
		}
		# Underlined under the name the message quotes, when the line has it.
		var quoted := _quoted_name.search(problem.message)
		if quoted != null:
			problem.name = quoted.get_string(1)
		if line == first.x:
			problem.column = first.y
			first = Vector2i(-1, -1)
		found.append(problem)
	return found


## Hides Godot's error under the code and the colour of the lines `errors`
## are on.
func _hide_godots(code_edit: CodeEdit, parts: Dictionary, errors: Array) -> void:
	(parts.status as Control).visible = false
	for problem: Dictionary in errors:
		var line := int(problem.line) - 1
		if line >= 0 and line < code_edit.get_line_count():
			code_edit.set_line_background_color(line, Color(0, 0, 0, 0))
	_hidden[code_edit.get_instance_id()] = true


## Shows Godot's marks again, as Godot draws them.
func _show_godots(code_edit: CodeEdit, parts: Dictionary) -> void:
	if not _hidden.has(code_edit.get_instance_id()):
		return
	_hidden.erase(code_edit.get_instance_id())
	(parts.status as Control).visible = true
	var mark := _mark_color()
	for problem: Dictionary in _read(parts, ""):
		var line := int(problem.line) - 1
		if line >= 0 and line < code_edit.get_line_count():
			code_edit.set_line_background_color(line, mark)


static func _mark_color() -> Color:
	var settings := EditorInterface.get_editor_settings()
	if not settings.has_setting(MARK_COLOR):
		return Color.TRANSPARENT
	return settings.get_setting(MARK_COLOR)
