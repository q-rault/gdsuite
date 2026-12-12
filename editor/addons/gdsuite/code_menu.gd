@tool
extends EditorContextMenuPlugin
## The script editor's right-click menu: Rename Symbol and Find Usages for
## the name at the caret, and Fix, Ignore and Turn off for the problems of
## its line.

signal rename_requested(code_edit: CodeEdit)
signal usages_requested(code_edit: CodeEdit)
## An action of the Problems dock, on a problem: "fix", "ignore_here"...
signal problem_action(action: String, problem: Dictionary)

const Problem = preload("problem.gd")
const ScriptEdits = preload("script_edits.gd")
const Settings = preload("settings.gd")

## The problems of a script, as the dock has them: Callable(path) -> Array.
var problems_for: Callable


## "Rename Symbol…", or, where Godot has its own (4.8 and later, marked
## experimental), a name that tells them apart.
static func rename_label() -> String:
	return "Rename Symbol Safely…" if has_godot_rename() else "Rename Symbol…"


static func has_godot_rename() -> bool:
	var version := Engine.get_version_info()
	return int(version.major) > 4 or (int(version.major) == 4 and int(version.minor) >= 8)


func _popup_menu(paths: PackedStringArray) -> void:
	if paths.is_empty():
		return
	var code_edit := Engine.get_main_loop().root.get_node_or_null(NodePath(paths[0])) as CodeEdit
	var script := ScriptEdits.current_path()
	if code_edit == null or not script.ends_with(".gd"):
		return
	var theme := EditorInterface.get_editor_theme()
	var on_name := code_edit.get_word_under_caret() != ""
	if on_name and Settings.value(Settings.RENAME):
		var rename := func(_target: Variant) -> void: rename_requested.emit(code_edit)
		add_context_menu_item(rename_label(), rename, theme.get_icon("Edit", "EditorIcons"))
	if on_name and Settings.value(Settings.FIND_USAGES):
		var usages := func(_target: Variant) -> void: usages_requested.emit(code_edit)
		add_context_menu_item("Find Usages", usages, theme.get_icon("Search", "EditorIcons"))
	if Settings.value(Settings.QUICK_FIXES) and problems_for.is_valid():
		_add_fixes(code_edit, script)


func _add_fixes(code_edit: CodeEdit, script: String) -> void:
	var line := code_edit.get_caret_line() + 1
	var theme := EditorInterface.get_editor_theme()
	var seen := {}
	for problem: Dictionary in problems_for.call(script):
		if int(problem.line) != line or problem.source != Problem.SOURCE_LINT:
			continue
		if seen.has(problem.rule):
			continue
		seen[problem.rule] = true
		var act := func(_target: Variant, action: String) -> void:
			problem_action.emit(action, problem)
		if problem.get("fixable", false):
			add_context_menu_item(
				'Fix "%s"' % problem.rule, act.bind("fix"), theme.get_icon("Tools", "EditorIcons")
			)
		add_context_menu_item(
			'Ignore "%s" on This Line' % problem.rule,
			act.bind("ignore_here"),
			theme.get_icon("GuiVisibilityHidden", "EditorIcons"),
		)
		add_context_menu_item(
			'Turn Off "%s"' % problem.rule,
			act.bind("disable_rule"),
			theme.get_icon("Close", "EditorIcons"),
		)
