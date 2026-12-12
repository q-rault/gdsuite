@tool
extends EditorPlugin
## Takes the screenshots of the editor, on the example project
## (examples/starter), for docs/scripts/editor-screenshots.sh: the docs' and
## the Asset Store's. Each one is a PNG and, for the ones with marks or parts
## to crop, a JSON of where those are, in the PNG's pixels.

var _out := OS.get_environment("SHOTS_DIR")


func _enter_tree() -> void:
	if _out == "":
		return
	DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_WINDOWED)
	DisplayServer.window_set_size(Vector2i(1600, 1000))
	DisplayServer.window_set_position(Vector2i(40, 40))
	get_tree().create_timer(8.0).timeout.connect(_run)


func _run() -> void:
	# The addon's Check icon, large, for the Asset Store's thumbnail.
	var icon := Image.new()
	icon.load_svg_from_string(load("res://addons/gdsuite/ui.gd").CHECK_ICON, 32.0)
	icon.save_png(_out.path_join("icon.png"))

	var suite := _gdsuite()
	if suite == null:
		push_error("capture: GDSuite plugin not found")
		get_tree().quit(1)
		return
	EditorInterface.set_main_screen_editor("Script")
	_grow_bottom(suite.get("_dock_host"))

	# The project as it opens: the check found a problem of each kind, and
	# the tests ran, one failing. coin.gd is open at its error.
	var coin: Script = load("res://pickups/coin.gd")
	EditorInterface.edit_script(coin, 10)
	await _wait(15.0)
	suite.call("_run_tests_and_show", PackedStringArray())
	await _wait(15.0)
	suite.call("_show_dock")
	EditorInterface.edit_script(coin, 10)
	await _wait(1.5)
	await _shot("welcome.png")
	_save_marks("welcome.json", {
		"check": _in_image(suite.get("_check_button")),
		"tests": _in_image(suite.get("_tests_button")),
		"error": _margin(10),
		"problems": _in_image(suite.get("_dock_host")),
	})

	# The Problems dock, the error selected and explained.
	_select(suite.get("_dock"), "add_coin")
	await _wait(1.0)
	await _shot("problems.png", _center(suite))

	# The Tests dock, the failing test selected, its script open beside it.
	suite.call("_show_tests")
	EditorInterface.edit_script(load("res://test/test_player.gd"), 20)
	await _wait(1.0)
	_select(suite.get("_tests"), "heal stops")
	await _wait(1.0)
	await _shot("tests.png", _center(suite))
	await _shot("overview.png")
	_save_marks("overview.json", {
		"check": _in_image(suite.get("_check_button")),
		"tests": _in_image(suite.get("_tests_button")),
		"gutter": _gutter(),
		"tests_dock": _in_image(suite.get("_tests_host")),
	})

	# The script editor: a lint problem underlined and hovered, what nothing
	# uses dotted, and how much is typed in the status bar.
	var bottom_docks: Control = suite.get("_dock_host").get_parent()
	bottom_docks.hide()
	EditorInterface.edit_script(load("res://levels/level.gd"), 18)
	await _wait(12.0)
	var code := _code_edit()
	var hover: Node = suite.get("_hover")
	var lint_line := 20
	var word := code.get_line(lint_line).find("else")
	var at := code.get_rect_at_line_column(lint_line, word + 1)
	var motion := InputEventMouseMotion.new()
	motion.position = Vector2(at.position) + Vector2(2, at.size.y / 2.0)
	code.gui_input.emit(motion)
	await _wait(2.0)
	var name_line := 17
	var name_at := code.get_line(name_line).find("coins" + "_text")
	var typed: Control = null
	for button: Control in suite.get("_code_info").get("_buttons").values():
		if is_instance_valid(button) and button.is_visible_in_tree():
			typed = button
	await _shot("code.png")
	_save_marks("code.json", {
		"underline": _code_span(code, lint_line, word, word + 4),
		"tooltip": _in_image(hover.get("_own")) if is_instance_valid(hover.get("_own")) else Rect2(),
		"unused": _code_span(code, name_line, name_at, name_at + 10),
		"typed": _in_image(typed) if typed != null else Rect2(),
	})
	hover.call("_hide")
	bottom_docks.show()

	# For the Asset Store. Formatting: chest.gd, written in a hurry, then
	# formatted, without the bottom docks.
	var bottom: Control = suite.get("_dock_host").get_parent()
	bottom.hide()
	EditorInterface.edit_script(load("res://pickups/chest.gd"), 1)
	await _wait(2.0)
	await _shot("format_before.png")
	_save_marks("format_before.json", { "code": _text_rect(_code_edit()) })
	suite.call("_on_menu", 0)  # Format script
	await _wait(5.0)
	await _shot("format_after.png")
	_save_marks("format_after.json", { "code": _text_rect(_code_edit()) })
	bottom.show()

	# Code health: which script uses which, hud.gd selected.
	suite.call("_show_dock")
	EditorInterface.edit_script(load("res://game_state.gd"), 1)
	var problems: Control = suite.get("_dock")
	var graph_button: Button = problems.get("_graph_button")
	graph_button.button_pressed = true
	graph_button.pressed.emit()
	await _wait(3.0)
	problems.get("_graph").call("_select", "res://ui/hud.gd")
	await _wait(1.0)
	await _shot("graph.png")
	_save_marks("graph.json", { "dock": _in_image(suite.get("_dock_host")) })

	# The first launch: the window that offers to download the program.
	var setup: Node = suite.get("_setup")
	setup.call("_ask")
	await _wait(2.0)
	await _shot("setup.png")
	_save_marks("setup.json", { "dialog": _window_rect(setup.get("_setup_dialog")) })
	get_tree().quit()


func _gdsuite() -> EditorPlugin:
	for node in get_parent().get_children():
		var script: Script = node.get_script()
		if script != null and script.resource_path.ends_with("gdsuite/plugin.gd"):
			return node
	return null


func _wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


func _shot(name: String, region: Rect2i = Rect2i()) -> void:
	await RenderingServer.frame_post_draw
	var image := EditorInterface.get_base_control().get_viewport().get_texture().get_image()
	if region.has_area():
		image = image.get_region(region)
	image.save_png(_out.path_join(name))
	print("capture: saved ", name)


## Where each named control is in the screenshot, for the marks drawn over it.
func _save_marks(name: String, marks: Dictionary) -> void:
	var size := EditorInterface.get_base_control().get_viewport().get_texture().get_size()
	var out := { "width": size.x, "height": size.y, "marks": {} }
	for key: String in marks:
		var rect: Rect2 = marks[key]
		if not rect.has_area():
			print("capture: no mark for ", key)
			continue
		var at := rect.position
		out.marks[key] = { "x": at.x, "y": at.y, "w": rect.size.x, "h": rect.size.y }
	var file := FileAccess.open(_out.path_join(name), FileAccess.WRITE)
	file.store_string(JSON.stringify(out, "  ") + "\n")
	print("capture: saved ", name)


## Where `control` is in the screenshot, in its pixels.
func _in_image(control: Control) -> Rect2:
	return control.get_global_transform_with_canvas() * Rect2(Vector2.ZERO, control.size)


## Where an embedded window is in the screenshot, its title bar included.
func _window_rect(window: Window) -> Rect2:
	var title := window.get_theme_constant("title_height")
	return Rect2(window.position - Vector2i(0, title), window.size + Vector2i(0, title))


## The part of `code` its text takes, with the line numbers.
func _text_rect(code: CodeEdit) -> Rect2:
	var right := 0.0
	var bottom := 0.0
	for line in code.get_line_count():
		var end := code.get_rect_at_line_column(line, code.get_line(line).length())
		right = maxf(right, end.end.x)
		bottom = maxf(bottom, end.end.y)
	var pad := 24 * EditorInterface.get_editor_scale()
	var area := Rect2(Vector2.ZERO, Vector2(right + pad * 2, bottom + pad))
	return code.get_global_transform_with_canvas() * area


## Where columns [from, to) of `line` (0-based) are in the screenshot.
func _code_span(code: CodeEdit, line: int, from: int, to: int) -> Rect2:
	var start := code.get_rect_at_line_column(line, from + 1)
	var end := code.get_rect_at_line_column(line, to)
	var area := Rect2(start.position, Vector2(end.end.x - start.position.x, start.size.y))
	return code.get_global_transform_with_canvas() * area


func _code_edit() -> CodeEdit:
	return EditorInterface.get_script_editor().get_current_editor().get_base_editor()


## The margin of the open script at `line` (1-based): line numbers and marks.
func _margin(line: int) -> Rect2:
	var code_edit := _code_edit()
	var rect := code_edit.get_rect_at_line_column(line - 1, 0)
	var margin := Rect2(Vector2(0, rect.position.y), Vector2(rect.position.x, rect.size.y))
	return code_edit.get_global_transform_with_canvas() * margin


## The margin of the open script along its visible test functions, where
## GDSuite puts each test's ✓ or ✗.
func _gutter() -> Rect2:
	var code_edit := _code_edit()
	var area := Rect2()
	for line in code_edit.get_line_count():
		if not code_edit.get_line(line).begins_with("func test_"):
			continue
		var rect := code_edit.get_rect_at_line_column(line, 0)
		if rect.position.y < 0:
			continue
		var margin := Rect2(Vector2(0, rect.position.y), Vector2(rect.position.x, rect.size.y))
		area = margin if not area.has_area() else area.merge(margin)
	return code_edit.get_global_transform_with_canvas() * area if area.has_area() else Rect2()


## Makes the bottom docks taller, to show more of their lists.
func _grow_bottom(host: Control) -> void:
	var panel: Control = host.get_parent()
	panel.custom_minimum_size.y = 470


## The middle column of the editor: the script and the bottom docks.
func _center(suite: EditorPlugin) -> Rect2i:
	var host: Control = suite.get("_dock_host")
	var column: Control = host.get_parent().get_parent()
	return Rect2i(column.get_global_rect())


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
