@tool
extends EditorContextMenuPlugin
## "Add the type" in the script editor's context menu: the types gdanalyzer
## infers for the declarations of the caret's line, written on a click.
## `gdsuite types` does the work, on the editor's text, saved or not: on a
## thread once the script is shown or the typing stops, so that the menu
## opens without waiting for it.

const ScriptEdits = preload("script_edits.gd")
const CodeMenu = preload("code_menu.gd")
## The editor's text, for gdsuite to read.
const SOURCE_FILE := "user://gdsuite_types_source.gd"
## The same, for gdsuite on a thread.
const AHEAD_FILE := "user://gdsuite_types_ahead.gd"
## How long the typing stops before the types are found again, in seconds.
const TYPING_PAUSE := 0.6

## Runs gdsuite and waits: Runner.run_now.
var run_now: Callable
## Runs gdsuite on a thread, then calls back: Runner.run.
var run: Callable

## The declarations last found: {script, text (its hash), declarations}.
var _found := {}
## Whether gdsuite runs on a thread, and whether to run it again after.
var _running := false
var _again := false
## Each edit's number: only the typing's last pause finds the types.
var _edits := 0

var _add_all_shortcut: Shortcut


## Add Every Type in This Script from its shortcut, which the user binds
## (Editor Settings > Shortcuts) and the menu shows beside it.
func bind_shortcut(add_all: Shortcut) -> void:
	_add_all_shortcut = add_all
	CodeMenu.bind(self, add_all, func(target: Variant) -> void:
		_on_add_all(CodeMenu.code_edit_of(target), ScriptEdits.current_path()))


func _popup_menu(paths: PackedStringArray) -> void:
	if paths.is_empty() or not run_now.is_valid():
		return
	var code_edit := Engine.get_main_loop().root.get_node_or_null(NodePath(paths[0])) as CodeEdit
	var script := ScriptEdits.current_path()
	if code_edit == null or not script.ends_with(".gd"):
		return
	var found := _declarations(code_edit, script)
	var line := code_edit.get_caret_line() + 1
	var can_add_all := false
	for declaration: Dictionary in found:
		var type: Variant = declaration.get("type")
		if type == null:
			continue
		var colon_equal := bool(declaration.get("colon_equal", false))
		var kind := str(declaration.get("kind", ""))
		if not colon_equal and (kind == "var" or kind == "parameter"):
			can_add_all = true
		if int(declaration.get("line", 0)) != line:
			continue
		var name := str(declaration.get("name", ""))
		var label := "%s: %s" % [name, type]
		label = ("Write the Type: " if colon_equal else "Add the Type: ") + label
		CodeMenu.start_section(self, code_edit)
		add_context_menu_item(label, _on_add.bind(script, line, name))
	if can_add_all:
		CodeMenu.start_section(self, code_edit)
		add_context_menu_item_from_shortcut("Add Every Type in This Script", _add_all_shortcut)


## The script in `code_edit` is shown, or was edited (`typing`): finds its
## declarations on a thread, once the typing stops.
func find_ahead(code_edit: CodeEdit, script: String, typing: bool) -> void:
	if not run.is_valid() or code_edit == null or not script.ends_with(".gd"):
		return
	_edits += 1
	if not typing:
		# Shown again: what the other scripts say may have changed.
		_find_ahead(code_edit, script, _edits, true)
		return
	var edit := _edits
	Engine.get_main_loop().create_timer(TYPING_PAUSE).timeout.connect(
		func() -> void: _find_ahead(code_edit, script, edit)
	)


func _find_ahead(code_edit: CodeEdit, script: String, edit: int, again := false) -> void:
	if edit != _edits or not is_instance_valid(code_edit):
		return
	if not again and _is_found(code_edit, script):
		return
	if _running:
		_again = true
		return
	var file := FileAccess.open(AHEAD_FILE, FileAccess.WRITE)
	if file == null:
		return
	var text := code_edit.text
	file.store_string(text)
	file.close()
	_running = true
	var source := ProjectSettings.globalize_path(AHEAD_FILE)
	var args := PackedStringArray(["types", script, "--report", "json", "--source", source])
	run.call(args, func(result: Dictionary) -> void:
		_running = false
		_remember(script, text, result)
		if _again:
			_again = false
			_find_ahead(code_edit, script, _edits))


## The script's untyped declarations, from `gdsuite types`: found ahead
## when the text hasn't changed since, else now. Empty when gdsuite can't
## tell (not found, too old, or the script can't be read).
func _declarations(code_edit: CodeEdit, script: String) -> Array:
	if not _is_found(code_edit, script):
		_remember(script, code_edit.text, _run(code_edit, script, PackedStringArray()))
	return _found.get("declarations", [])


func _is_found(code_edit: CodeEdit, script: String) -> bool:
	return _found.get("script") == script and _found.get("text") == code_edit.text.hash()


func _remember(script: String, text: String, result: Dictionary) -> void:
	var json: Variant = result.get("json")
	var declarations: Array = []
	if json is Dictionary and json.get("declarations") is Array:
		declarations = json["declarations"]
	_found = { "script": script, "text": text.hash(), "declarations": declarations }


func _on_add(code_edit: Variant, script: String, line: int, name: String) -> void:
	_apply(code_edit as CodeEdit, script, PackedStringArray(["--add", str(line), "--name", name]))


func _on_add_all(code_edit: Variant, script: String) -> void:
	_apply(code_edit as CodeEdit, script, PackedStringArray(["--all"]))


## Runs `gdsuite types` with `args` on the editor's text, and puts the
## result in the editor in one undo step, unsaved.
func _apply(code_edit: CodeEdit, script: String, args: PackedStringArray) -> void:
	if code_edit == null:
		return
	var result := _run(code_edit, script, args)
	var json: Variant = result.get("json")
	if not json is Dictionary:
		var output := str(result.get("output", "")).strip_edges()
		ScriptEdits.toast("couldn't add the type: " + output, true)
		return
	var added: Array = json.get("added", [])
	var skipped: Array = json.get("skipped", [])
	if not added.is_empty() and json.get("source") is String:
		ScriptEdits.replace_text(code_edit, json["source"], false)
	if added.is_empty():
		var reason := "no type to add"
		if not skipped.is_empty():
			reason = str(skipped[0].get("reason", reason))
		ScriptEdits.toast("no type written: " + reason, true)
	elif args.has("--all"):
		var message := "added %d type%s" % [added.size(), "" if added.size() == 1 else "s"]
		if not skipped.is_empty():
			message += ", %d left out (they would add an error)" % skipped.size()
		ScriptEdits.toast(message)


func _run(code_edit: CodeEdit, script: String, args: PackedStringArray) -> Dictionary:
	var file := FileAccess.open(SOURCE_FILE, FileAccess.WRITE)
	if file == null:
		return {}
	file.store_string(code_edit.text)
	file.close()
	var source := ProjectSettings.globalize_path(SOURCE_FILE)
	var full := PackedStringArray(["types", script, "--report", "json", "--source", source])
	full.append_array(args)
	return run_now.call(full)
