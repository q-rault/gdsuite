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

	# Rename Symbol on Player's signal health_changed, as typed, in the
	# Symbols dock: each place by file, ticked, and the last one unticked to
	# leave it. Names are written in two, or this script would be one of
	# their places.
	bottom_docks.show()
	var refactor: Node = suite.get("_refactor")
	EditorInterface.edit_script(load("res://player/player.gd"), 5)
	await _wait(1.5)
	code = _code_edit()
	code.set_caret_line(4)
	code.set_caret_column(code.get_line(4).find("health" + "_changed") + 2)
	refactor.call("rename", code)
	await _wait(1.0)
	var panel: Control = refactor.get("_panel")
	var new_name: LineEdit = panel.get("_new_name")
	new_name.text = "health" + "_updated"
	new_name.text_changed.emit(new_name.text)
	await _wait(1.5)
	var places: Dictionary = panel.get("_places")
	var last: TreeItem = places.keys().back()
	last.set_checked(0, false)
	last.get_parent().set_indeterminate(0, true)
	panel.call("_update_apply")
	var symbols: Rect2 = _in_image(refactor.get("_host"))
	await _wait(0.5)
	await _shot("rename.png")
	_save_marks("rename.json", { "dock": symbols })
	await _shot("rename_dock.png", Rect2i(symbols))
	panel.call("clear")
	bottom_docks.hide()

	# The right-click menu on a declaration without a type: chest.gd, as
	# written in a hurry.
	var chest: Script = load("res://pickups/chest.gd")
	EditorInterface.edit_script(chest, 7)
	await _wait(1.5)
	code = _code_edit()
	code.set_caret_line(6)
	var health_at := code.get_rect_at_line_column(6, 6)
	var right := InputEventMouseButton.new()
	right.button_index = MOUSE_BUTTON_RIGHT
	right.position = Vector2(health_at.position) + Vector2(4, health_at.size.y / 2.0)
	# Godot places the caret and the menu from the global position.
	right.global_position = code.get_global_transform() * right.position
	right.pressed = true
	code.gui_input.emit(right)
	right = right.duplicate()
	right.pressed = false
	code.gui_input.emit(right)
	await _wait(1.5)
	var menu := _open_menu()
	if menu.has_area():
		# From the code's left edge, a few lines above the declaration, to
		# the menu's bottom right corner.
		var line_top := code.get_global_transform_with_canvas() * Vector2(0, health_at.position.y)
		var top_left := Vector2(_in_image(code).position.x, line_top.y - 120)
		var corner := menu.end + Vector2(24, 24)
		await _shot("types.png", Rect2i(Rect2(top_left, corner - top_left)))
	else:
		print("capture: no menu for the types")
	_close_menus()
	bottom_docks.show()

	# For the Asset Store. Formatting: chest.gd, written in a hurry, then
	# formatted, without the bottom docks.
	var bottom: Control = suite.get("_dock_host").get_parent()
	bottom.hide()
	EditorInterface.edit_script(chest, 1)
	await _wait(2.0)
	await _shot("format_before.png")
	_save_marks("format_before.json", { "code": _text_rect(_code_edit()) })
	suite.call("_on_menu", 0)  # Format script
	await _wait(5.0)
	await _shot("format_after.png")
	_save_marks("format_after.json", { "code": _text_rect(_code_edit()) })
	bottom.show()

	# Code health: the map of the project, hud.gd selected, with its links
	# and its cycle; then the legend of the map, open.
	suite.call("_show_dock")
	EditorInterface.edit_script(load("res://game_state.gd"), 1)
	var problems: Control = suite.get("_dock")
	var graph_button: Button = problems.get("_graph_button")
	graph_button.button_pressed = true
	graph_button.pressed.emit()
	# Taller, for the map and its legend.
	_grow_bottom(suite.get("_dock_host"), 720)
	await _wait(3.0)
	var graph: Control = problems.get("_graph")
	graph.call("_select", "res://ui/hud.gd")
	await _wait(1.5)
	# The example is small: closer, so that its names read.
	graph.call("_zoom_at", graph.size / 2, 1.6)
	await _wait(0.5)
	var dock: Rect2 = _in_image(suite.get("_dock_host"))
	await _shot("graph.png")
	_save_marks("graph.json", { "dock": dock })
	await _shot("graph_dock.png", Rect2i(dock))
	graph.call("_select", "")
	var legend: Button = graph.get("_legend").get("_button")
	legend.button_pressed = true
	legend.pressed.emit()
	await _wait(1.0)
	await _shot("graph_legend.png", Rect2i(dock))
	legend.button_pressed = false
	legend.pressed.emit()
	_grow_bottom(suite.get("_dock_host"))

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
	# The editor draws only when something changes: ask for a frame.
	EditorInterface.get_base_control().queue_redraw()
	await RenderingServer.frame_post_draw
	var image := EditorInterface.get_base_control().get_viewport().get_texture().get_image()
	if region.has_area():
		image = image.get_region(region.intersection(Rect2i(Vector2i.ZERO, image.get_size())))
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
func _grow_bottom(host: Control, height: float = 470) -> void:
	var panel: Control = host.get_parent()
	panel.custom_minimum_size.y = height


## Where the popup menu open in the editor is, or nothing.
func _open_menu() -> Rect2:
	var base := EditorInterface.get_base_control()
	for menu: Node in base.find_children("*", "PopupMenu", true, false):
		var popup := menu as PopupMenu
		if popup.visible:
			return Rect2(popup.position, popup.size)
	return Rect2()


func _close_menus() -> void:
	var base := EditorInterface.get_base_control()
	for menu: Node in base.find_children("*", "PopupMenu", true, false):
		(menu as PopupMenu).hide()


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
