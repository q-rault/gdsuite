@tool
extends EditorPlugin
## The real editor of Godot does the steps of each test, by its Scene dock. $REJEU names a
## JSON file: {"scene": …, "tests": [{"steps": [{…}, …], "out": "res://….tscn"}, …]}.
## A step has `select`, the nodes to choose, then `replay`, `asks` and `answer`, as
## actions.toml explains them; or `drag` and `onto`.
## Writes $REJEU.done: {"res://….tscn": what Godot answered}, or « rejeu : … » when the
## replay itself could not ask.

## scene_tree_editor.h: the eye at the end of a row.
const BUTTON_VISIBILITY := 1
## editor_resource_picker.h: its name is translated, and its number is not.
const OBJ_MENU_CLEAR := 3
var dock: Node
var menu: PopupMenu

func _enter_tree() -> void:
	_run.call_deferred()

func _run() -> void:
	await _frames(20)
	dock = EditorInterface.get_base_control().find_children("*", "SceneTreeDock", true, false)[0]
	for child in dock.get_children(true):
		if child is PopupMenu and child.id_pressed.get_connections().any(func(link: Dictionary) -> bool: return "_tool_selected" in str(link.callable)):
			menu = child
	var asked: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(OS.get_environment("REJEU")))
	var answers := {}
	for test: Dictionary in asked.tests:
		DirAccess.copy_absolute(ProjectSettings.globalize_path(asked.scene), ProjectSettings.globalize_path(test.out))
		EditorInterface.open_scene_from_path(test.out)
		await _frames(3)
		for step: Dictionary in test.steps:
			var answer: String = await _step(step)
			await _frames(3)
			if not answer.is_empty():
				answers[test.out] = answer
				break
		if EditorInterface.save_scene() != OK:
			answers[test.out] = "rejeu : not saved"
		await _frames(2)
		EditorInterface.close_scene()
		await _frames(2)
	FileAccess.open(OS.get_environment("REJEU") + ".done", FileAccess.WRITE).store_string(JSON.stringify(answers))
	get_tree().quit()

func _step(step: Dictionary) -> String:
	if step.has("drag"):
		return await _drag(step.drag, step.onto)
	if step.has("select"):
		var missing: String = await _select(step.select)
		if not missing.is_empty() or not step.has("replay"):
			return missing
	var way: String = step.replay
	var name := way.get_slice(" ", 1) if way.begins_with("dock ") else way.trim_prefix("button ")
	if way == "eye":
		var list := dock.get_tree_editor().find_children("*", "Tree", true, false)[0] as Tree
		list.button_clicked.emit(list.get_next_selected(null), 0, BUTTON_VISIBILITY, MOUSE_BUTTON_LEFT)
	elif way.begins_with("button "):
		for button: Button in EditorInterface.get_base_control().find_children("*", "Button", true, false):
			if button.tooltip_text.begins_with(name) and button.is_visible_in_tree():
				button.pressed.emit()
				return ""
		return "rejeu : no button " + name
	elif way == "property":
		return await _set_property(step.answer)
	elif way == "picker":
		return await _pick(step.asks, step.answer)
	elif way == "pose":
		return await _place(step.answer)
	elif way.begins_with("dock "):
		menu.id_pressed.emit(int(name))
	else:
		return "rejeu : unknown way, " + way
	await _frames(3)
	return _answer(step.asks, step.answer)

## Fills the dialog that the action opens. Any other one is a refusal: gives its text.
func _answer(asks: String, text: String) -> String:
	match asks:
		"name":
			for line: LineEdit in dock.get_tree_editor().find_children("*", "LineEdit", true, false):
				if line.is_visible_in_tree():
					line.text = text
					line.text_submitted.emit(text)
					return ""
			return "no field"
		"class":
			for dialog: ConfirmationDialog in dock.find_children("*", "CreateDialog", true, false):
				if dialog.visible:
					var search := dialog.find_children("*", "FilterLineEdit", true, false)[0] as LineEdit
					search.text = text
					search.text_changed.emit(text)
					dialog.confirmed.emit()
					return ""
			return "no dialog"
		"file":
			for dialog: Window in dock.find_children("*", "EditorFileDialog", true, false):
				if dialog.visible:
					dialog.hide()
					dialog.emit_signal("file_selected", "res://" + text)
					return ""
			return "no dialog"
	for dialog: AcceptDialog in dock.find_children("*", "AcceptDialog", true, false):
		if dialog.visible and dialog.get_class() == "ConfirmationDialog" and asks == "confirm":
			dialog.confirmed.emit()
			dialog.hide()
		elif dialog.visible:
			dialog.hide()
			return dialog.dialog_text
	return ""

## The line of the inspector says its new value, as when a person types it. `answer` is its name, then the value.
## `mesh›size` is a line of the resource that the first property holds.
func _set_property(answer: String) -> String:
	var name := answer.get_slice(" ", 0)
	var value := answer.trim_prefix(name + " ")
	var line := await _line(name)
	if not line:
		return "rejeu : no property " + name
	line.emit_changed(line.get_edited_property(), str_to_var("Vector3(%s)" % value if value.count(",") == 2 and not "(" in value else value))
	return ""

func _line(name: String) -> EditorProperty:
	var object: Object = EditorInterface.get_selection().get_selected_nodes()[0]
	var parts := name.split("›")
	for part in parts.slice(0, -1):
		object = object.get(part)
	EditorInterface.inspect_object(object)
	await _frames(3)
	for line: EditorProperty in EditorInterface.get_inspector().find_children("*", "EditorProperty", true, false):
		if line.get_edited_property() == parts[-1]:
			return line
	return null

## The menu of a resource slot: a new one of a class, or nothing. A file comes as the dialog gives it.
func _pick(asks: String, answer: String) -> String:
	var name := answer.get_slice(" ", 0)
	var line := await _line(name)
	var pickers := line.find_children("*", "EditorResourcePicker", true, false) if line else []
	if pickers.is_empty():
		return "rejeu : no slot " + name
	var picker := pickers[0] as EditorResourcePicker
	if asks == "resource":
		picker.edited_resource = load("res://" + answer.get_slice(" ", 1))
		picker.resource_changed.emit(picker.edited_resource)
		return ""
	var arrow := picker.find_children("*", "Button", true, false).filter(func(button: Button) -> bool: return button.toggle_mode and button.is_visible_in_tree()).back() as Button
	arrow.pressed.emit()
	await _frames(1)
	var wanted := answer.get_slice(" ", 1)
	for list: PopupMenu in picker.find_children("*", "PopupMenu", true, false):
		for index in list.item_count:
			if list.get_item_text(index) == wanted or asks == "slot" and list.get_item_id(index) == OBJ_MENU_CLEAR:
				list.id_pressed.emit(list.get_item_id(index))
				list.hide()
				return ""
	return "the menu has no such line: " + answer

## Three numbers in 3D, two in 2D, and an angle in degrees: the inspector shows it so, and holds radians.
func _place(answer: String) -> String:
	var name := answer.get_slice(" ", 0)
	var numbers := Array(answer.get_slice(" ", 1).split_floats(","))
	if name == "rotation":
		numbers = numbers.map(func(number: float) -> float: return deg_to_rad(number))
	var value: Variant = numbers[0]
	if numbers.size() == 2:
		value = Vector2(numbers[0], numbers[1])
	elif numbers.size() == 3:
		value = Vector3(numbers[0], numbers[1], numbers[2])
	return await _set_property(name + " " + var_to_str(value))

func _drag(what: String, onto: String) -> String:
	var tree: Node = dock.get_tree_editor()
	if not _node(onto):
		return "rejeu : no node " + onto
	if what.ends_with(".tscn"):
		tree.emit_signal("files_dropped", PackedStringArray(["res://" + what]), _node(onto), 0)
		return ""
	var missing: String = await _select([what])
	if missing.is_empty():
		tree.emit_signal("nodes_rearranged", [_node(what)], _node(onto), 0)
	return missing

func _select(paths: Array) -> String:
	EditorInterface.get_selection().clear()
	for path: String in paths:
		if not _node(path):
			return "rejeu : no node " + path
		EditorInterface.get_selection().add_node(_node(path))
	await _frames(3)
	return ""

func _node(path: String) -> Node:
	return EditorInterface.get_edited_scene_root().get_node_or_null(NodePath(path))

func _frames(count: int) -> void:
	for frame in count:
		await get_tree().process_frame
