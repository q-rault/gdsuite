@tool
extends EditorContextMenuPlugin
## The FileSystem dock's context menu, on folders and files: Run Tests,
## Run Affected Tests, Check, and Who Uses This.

## Called with the selected "res://" paths.
var run_paths: Callable
## Runs the tests the selected files can affect.
var run_affected: Callable
## Checks the selected files and folders.
var check_paths: Callable
## Lists what uses the selected files.
var show_dependents: Callable


func _popup_menu(paths: PackedStringArray) -> void:
	var theme := EditorInterface.get_editor_theme()
	var runnable := Array(paths).filter(
		func(p: String) -> bool: return p.ends_with("/") or p.ends_with(".gd")
	)
	var files := Array(paths).filter(func(p: String) -> bool: return not p.ends_with("/"))
	if not runnable.is_empty() and run_paths.is_valid():
		add_context_menu_item("Run Tests", _on_run, theme.get_icon("Play", "EditorIcons"))
	if not files.is_empty() and run_affected.is_valid():
		add_context_menu_item(
			"Run Affected Tests", _on_affected, theme.get_icon("PlayStart", "EditorIcons")
		)
	if not runnable.is_empty() and check_paths.is_valid():
		add_context_menu_item("Check", _on_check, theme.get_icon("StatusSuccess", "EditorIcons"))
	if files.size() == 1 and show_dependents.is_valid():
		add_context_menu_item(
			"Who Uses This?", _on_dependents, theme.get_icon("Search", "EditorIcons")
		)


func _on_run(paths: Array) -> void:
	var targets := PackedStringArray()
	for path: String in paths:
		if path.ends_with("/") or path.ends_with(".gd"):
			targets.append(path)
	if not targets.is_empty():
		run_paths.call(targets)


func _on_affected(paths: Array) -> void:
	var files := paths.filter(func(p: String) -> bool: return not p.ends_with("/"))
	run_affected.call(PackedStringArray(files))


func _on_check(paths: Array) -> void:
	check_paths.call(PackedStringArray(paths.filter(
		func(p: String) -> bool: return p.ends_with("/") or p.ends_with(".gd")
	)))


func _on_dependents(paths: Array) -> void:
	show_dependents.call(str(paths[0]))
