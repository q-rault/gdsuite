@tool
extends EditorPlugin
## Proof of concept: gdcompile's findings in Godot's own script editor, next to
## the GDScript compiler's, instead of in a dock of their own.
##
## Godot keeps the script editor's error line, error count and error list to
## the script's language (ScriptLanguage.validate), and an addon cannot be the
## language of .gd files. So this waits for Godot to validate the script, then
## adds to what it shows: through nodes of the editor that are not an API, and
## can change in any Godot version.

const InProcess = preload("in_process_check.gd")

## Errors in other scripts, found when a script was last saved: {path: [...]}.
var _elsewhere := {}
var _watched: Array[Object] = []


func _enter_tree() -> void:
	var script_editor := EditorInterface.get_script_editor()
	script_editor.editor_script_changed.connect(_watch_current.unbind(1))
	resource_saved.connect(_on_saved)
	_on_saved(null)
	_watch_current()


func _exit_tree() -> void:
	for editor in _watched:
		if is_instance_valid(editor):
			editor.edited_script_changed.disconnect(_decorate)
	_watched.clear()


func _watch_current() -> void:
	var editor := EditorInterface.get_script_editor().get_current_editor()
	if editor == null or editor in _watched:
		return
	_watched.append(editor)
	# Sent by Godot right after it validated the script and filled its panels.
	editor.edited_script_changed.connect(_decorate.bind(editor))
	_decorate(editor)


func _on_saved(resource: Resource) -> void:
	if resource != null and not resource is Script:
		return
	var start := Time.get_ticks_usec()
	_elsewhere.clear()
	for found in InProcess.check(InProcess.scripts_in()):
		if not _elsewhere.has(found.path):
			_elsewhere[found.path] = []
		_elsewhere[found.path].append(found)
	print("gdcompile live: project compiled in %.0f ms" % ((Time.get_ticks_usec() - start) / 1000.0))
	var current := EditorInterface.get_script_editor().get_current_editor()
	if current != null:
		_decorate(current)


func _decorate(editor: ScriptEditorBase) -> void:
	var script := EditorInterface.get_script_editor().get_current_script()
	var code_edit := editor.get_base_editor() as CodeEdit
	if script == null or code_edit == null:
		return
	var panels := _native_panels(editor)
	if panels.is_empty():
		return

	var own := InProcess.missing_resources(code_edit.text)
	var others: Array = []
	for path: String in _elsewhere:
		if path != script.resource_path:
			others.append_array(_elsewhere[path])
	if own.is_empty() and others.is_empty():
		return

	var error_color := code_edit.get_theme_color(&"error_color", &"Editor")
	if error_color == Color.BLACK:
		error_color = Color(1, 0.47, 0.42)
	var errors_panel: RichTextLabel = panels.errors_panel
	for found in own:
		errors_panel.push_color(error_color)
		errors_panel.add_text("Line %d (gdcompile): %s\n" % [found.line, found.message])
		errors_panel.pop()
		var line: int = found.line - 1
		code_edit.set_line_background_color(line, Color(error_color, 0.3))
	for found in others:
		errors_panel.push_color(error_color)
		errors_panel.add_text("%s:%d (gdcompile, other script): %s\n" % [
				found.path.trim_prefix("res://"), found.line, found.message])
		errors_panel.pop()

	var count_button: Button = panels.error_count
	count_button.text = str(int(count_button.text) + own.size() + others.size())
	count_button.show()
	var error_line: RichTextLabel = panels.error_line
	if error_line.get_parsed_text().is_empty():
		var first: Dictionary = own[0] if not own.is_empty() else others[0]
		var where := "%d" % first.line if not own.is_empty() else "%s:%d" % [first.path.trim_prefix("res://"), first.line]
		error_line.text = "gdcompile at (%s): %s" % [where, first.message]
		error_line.add_theme_color_override(&"default_color", error_color)
		error_line.show()


## Godot's own panels, found by their place among the script editor's nodes:
## {error_line, error_count, errors_panel}, or {} when this Godot lays them out
## otherwise.
func _native_panels(editor: ScriptEditorBase) -> Dictionary:
	var split: Node = null
	for child in editor.get_children(true):
		if child is VSplitContainer:
			split = child
	if split == null:
		return {}
	var code_text_editor: Node = null
	var lists: Array[RichTextLabel] = []
	for child in split.get_children(true):
		if child.get_class() == "CodeTextEditor":
			code_text_editor = child
		elif child is RichTextLabel:
			lists.append(child)
	if code_text_editor == null or lists.size() < 2:
		return {}
	var status_bar: Node = null
	for child in code_text_editor.get_children(true):
		if child is HBoxContainer:
			status_bar = child
	if status_bar == null:
		return {}
	var error_line: RichTextLabel = null
	var counts: Array[Button] = []
	for child in status_bar.get_children(true):
		if child is RichTextLabel:
			error_line = child
		elif child is Button and not child is MenuButton and error_line != null:
			counts.append(child)
	if error_line == null or counts.size() < 2:
		return {}
	# Godot 4.6: the error count, then the warning count; the warnings list,
	# then the errors list.
	return {"error_line": error_line, "error_count": counts[0], "errors_panel": lists[1]}
