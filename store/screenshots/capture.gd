@tool
extends EditorPlugin
## Takes the raw Asset Store screenshots, in the order of the listing: the
## editor with everything green, then the Problems dock, formatting before and
## after, the Tests dock with a failure, the code health graph, and the
## first-launch window. Each stage copies its files from STAGES_DIR into the
## project first, like a change of the code would.

const MENU_FORMAT := 0

var _out := OS.get_environment("SHOTS_DIR")
var _stages := OS.get_environment("STAGES_DIR")
var _suite: EditorPlugin


func _enter_tree() -> void:
	if _out == "":
		return
	DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_WINDOWED)
	DisplayServer.window_set_position(Vector2i.ZERO)
	DisplayServer.window_set_size(Vector2i(3200, 1800))
	get_tree().create_timer(10.0).timeout.connect(_run)


func _run() -> void:
	_suite = _gdsuite()
	if _suite == null:
		push_error("capture: GDSuite plugin not found")
		get_tree().quit(1)
		return
	var problems: Control = _suite.get("_dock")
	var tests: Control = _suite.get("_tests")
	_grow_bottom()
	EditorInterface.set_main_screen_editor("Script")

	# 1. Everything green: the tests and Check.
	EditorInterface.edit_script(load("res://player/player.gd"), 1)
	EditorInterface.edit_script(load("res://test/test_player.gd"), 18)
	_suite.call("_check")
	await _wait(20.0)
	_suite.call("_run_tests_and_show", PackedStringArray())
	await _wait(20.0)
	_expand(tests)
	_select(tests, "heal stops")
	await _wait(1.0)
	await _shot("overview.png")

	# 2. Problems: a few slipped into the level and the slime.
	await _stage("problems")
	EditorInterface.edit_script(load("res://levels/level.gd"), 17)
	_suite.call("_show_dock")
	_suite.call("_check")
	await _wait(25.0)
	_select(problems, "else")
	await _wait(1.0)
	await _shot("problems.png")

	# 3. Formatting: a script written in a hurry, then formatted.
	await _stage("format")
	var bottom: Control = _suite.get("_dock_host").get_parent()
	bottom.custom_minimum_size.y = 0
	bottom.hide()
	EditorInterface.edit_script(load("res://pickups/chest.gd"), 1)
	await _wait(2.0)
	await _shot("format_before.png")
	_suite.call("_on_menu", MENU_FORMAT)
	await _wait(5.0)
	await _shot("format_after.png")
	bottom.show()
	_grow_bottom()

	# 4. Tests: heal() lost its limit, and a test says so.
	await _stage("bug")
	EditorInterface.edit_script(load("res://test/test_player.gd"), 18)
	_suite.call("_show_tests")
	_suite.call("_run_tests_and_show", PackedStringArray())
	await _wait(20.0)
	_select(tests, "heal stops")
	await _wait(1.0)
	await _shot("tests.png")

	# 5. Code health: which script uses which.
	_suite.call("_show_dock")
	await _wait(1.0)
	var graph_button: Button = problems.get("_graph_button")
	graph_button.button_pressed = true
	graph_button.pressed.emit()
	await _wait(2.0)
	var graph: Control = problems.get("_graph")
	graph.call("_select", "res://ui/hud.gd")
	await _wait(1.0)
	await _shot("graph.png")

	# 6. The first launch: one click downloads the program.
	var setup: Node = _suite.get("_setup")
	setup.call("_ask")
	await _wait(2.0)
	await _shot("setup.png")
	get_tree().quit()


func _gdsuite() -> EditorPlugin:
	for node in get_parent().get_children():
		var script: Script = node.get_script()
		if script != null and script.resource_path.ends_with("gdsuite/plugin.gd"):
			return node
	return null


func _wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


## Copies the files of a stage into the project and lets the editor see them.
func _stage(name: String) -> void:
	var from := _stages.path_join(name)
	for path in _files(from):
		var relative := path.trim_prefix(from + "/")
		var text := FileAccess.get_file_as_string(path)
		var file := FileAccess.open("res://" + relative, FileAccess.WRITE)
		file.store_string(text)
		file.close()
	EditorInterface.get_resource_filesystem().scan()
	await _wait(4.0)
	print("capture: stage ", name)


func _files(folder: String) -> PackedStringArray:
	var found := PackedStringArray()
	for sub in DirAccess.get_directories_at(folder):
		found.append_array(_files(folder.path_join(sub)))
	for file in DirAccess.get_files_at(folder):
		found.append(folder.path_join(file))
	return found


## Saves the whole window, and the rectangles of the parts compose.py crops
## to, in <name>.json.
func _shot(name: String) -> void:
	await RenderingServer.frame_post_draw
	var image := EditorInterface.get_base_control().get_viewport().get_texture().get_image()
	image.save_png(_out.path_join(name))
	var parts := {}
	var host: Control = _suite.get("_dock_host")
	var code := _code_edit()
	parts["bottom"] = _rect(host.get_parent())
	parts["center"] = _rect(host.get_parent().get_parent())
	if code != null:
		parts["code"] = _rect(code)
		parts["code_text"] = _text_rect(code)
	var base := EditorInterface.get_base_control()
	for dialog in base.find_children("*", "ConfirmationDialog", true, false):
		if dialog.visible and dialog.title == "Set up GDSuite":
			# The window with its title bar.
			var title: float = dialog.get_theme_constant("title_height")
			var rect := Rect2(dialog.position - Vector2i(0, int(title)), dialog.size)
			rect.size.y += title
			parts["dialog"] = [rect.position.x, rect.position.y, rect.size.x, rect.size.y]
	var file := FileAccess.open(_out.path_join(name.get_basename() + ".json"), FileAccess.WRITE)
	file.store_string(JSON.stringify(parts))
	file.close()
	print("capture: saved ", name)


func _rect(control: Control) -> Array:
	var rect := control.get_global_rect()
	return [rect.position.x, rect.position.y, rect.size.x, rect.size.y]


## The part of `code` its text takes, with the line numbers.
func _text_rect(code: CodeEdit) -> Array:
	var origin := code.get_global_rect().position
	var right := 0.0
	var bottom := 0.0
	for line in code.get_line_count():
		var end := code.get_rect_at_line_column(line, code.get_line(line).length())
		right = maxf(right, end.end.x)
		bottom = maxf(bottom, end.end.y)
	var pad := 24 * EditorInterface.get_editor_scale()
	return [origin.x, origin.y, right + pad * 2, bottom + pad]


func _code_edit() -> CodeEdit:
	var editor := EditorInterface.get_script_editor().get_current_editor()
	if editor == null:
		return null
	return editor.get_base_editor() as CodeEdit


## Makes the bottom docks taller, to show more of their lists.
func _grow_bottom() -> void:
	var host: Control = _suite.get("_dock_host")
	host.get_parent().custom_minimum_size.y = 420 * EditorInterface.get_editor_scale()


## Unfolds every row of the list in `dock`.
func _expand(dock: Control) -> void:
	var tree: Tree = dock.find_children("*", "Tree", true, false)[0]
	var item := tree.get_root()
	while item != null:
		item.collapsed = false
		item = item.get_next_in_tree()


## Selects the first row of the list in `dock` whose text contains `text`.
func _select(dock: Control, text: String) -> void:
	var trees := dock.find_children("*", "Tree", true, false)
	if trees.is_empty():
		print("capture: no Tree in ", dock)
		return
	var tree: Tree = trees[0]
	var item := tree.get_root()
	while item != null:
		for column in tree.columns:
			if text in item.get_text(column):
				item.select(column)
				tree.scroll_to_item(item)
				if tree.select_mode == Tree.SELECT_MULTI:
					tree.multi_selected.emit(item, column, true)
				print("capture: selected ", item.get_text(column))
				return
		item = item.get_next_in_tree()
	print("capture: no row with ", text)
