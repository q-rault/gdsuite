@tool
extends EditorPlugin
## The real editor of Godot does the steps of each test, by its Scene dock. $REJEU names a
## JSON file: {"scene": …, "tests": [{"steps": [[verb, …], …], "out": "res://….tscn"}, …]}.
## Writes $REJEU.done: {"res://….tscn": what went wrong, or what Godot answered}.

## Our commands, and the tools of the dock as editor/docks/scene_tree_dock.h numbers them.
const TOOLS := {"AddNode": 0, "CutNodes": 3, "CopyNodes": 4, "PasteNodes": 5, "PasteBeside": 6, "Rename": 8,
	"ChangeType": 10, "MoveNodeUp": 14, "MoveNodeDown": 15, "Duplicate": 16, "MakeRoot": 19, "SaveBranch": 20,
	"Delete": 22, "UniqueName": 34}
## Our commands, and the first words of the buttons above the 3D view.
const BUTTONS := {"LockNodes": "Lock selected", "UnlockNodes": "Unlock selected", "GroupNodes": "Groups the", "UngroupNodes": "Ungroups the"}
## scene_tree_editor.h: the eye at the end of a row.
const BUTTON_VISIBILITY := 1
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
		for step: Array in test.steps:
			var answer: String = await _step(step)
			await _frames(3)
			if not answer.is_empty():
				answers[test.out] = "%s: %s" % [" ".join(PackedStringArray(step)), answer]
				break
		if EditorInterface.save_scene() != OK:
			answers[test.out] = "not saved"
		await _frames(2)
		EditorInterface.close_scene()
		await _frames(2)
	FileAccess.open(OS.get_environment("REJEU") + ".done", FileAccess.WRITE).store_string(JSON.stringify(answers))
	get_tree().quit()

func _step(step: Array) -> String:
	var tree: Node = dock.get_tree_editor()
	match step[0]:
		"select":
			return await _select(step.slice(1))
		"menu":
			await _select([step[1]])
			return await _command(step[2])
		"run":
			return await _command(step[1])
		"rename":
			menu.id_pressed.emit(TOOLS.Rename)
			await _frames(3)
			for line: LineEdit in tree.find_children("*", "LineEdit", true, false):
				if line.is_visible_in_tree():
					line.text = step[1]
					line.text_submitted.emit(step[1])
					return ""
			return "no field"
		"drag":
			if step[1].ends_with(".tscn"):
				tree.emit_signal("files_dropped", PackedStringArray(["res://" + step[1]]), _node(step[2]), 0)
				return ""
			await _select([step[1]])
			tree.emit_signal("nodes_rearranged", [_node(step[1])], _node(step[2]), 0)
		"create", "change_type":
			menu.id_pressed.emit(TOOLS.AddNode if step[0] == "create" else TOOLS.ChangeType)
			await _frames(3)
			for dialog: ConfirmationDialog in dock.find_children("*", "CreateDialog", true, false):
				if dialog.visible:
					var search := dialog.find_children("*", "FilterLineEdit", true, false)[0] as LineEdit
					search.text = step[1]
					search.text_changed.emit(step[1])
					dialog.confirmed.emit()
					return ""
			return "no dialog"
		"save_branch":
			menu.id_pressed.emit(TOOLS.SaveBranch)
			await _frames(3)
			for dialog: Window in dock.find_children("*", "EditorFileDialog", true, false):
				if dialog.visible:
					dialog.hide()
					dialog.emit_signal("file_selected", "res://" + step[1])
					return ""
			return "no dialog"
		_:
			return "no such step"
	return ""

func _command(command: String) -> String:
	if command == "ToggleVisibility":
		var list := dock.get_tree_editor().find_children("*", "Tree", true, false)[0] as Tree
		list.button_clicked.emit(list.get_next_selected(null), 0, BUTTON_VISIBILITY, MOUSE_BUTTON_LEFT)
		return ""
	if command in BUTTONS:
		for button: Button in EditorInterface.get_base_control().find_children("*", "Button", true, false):
			if button.tooltip_text.begins_with(BUTTONS[command]) and button.is_visible_in_tree():
				button.pressed.emit()
				return ""
		return "no button"
	if not command in TOOLS:
		return "no such command in the replay"
	menu.id_pressed.emit(TOOLS[command])
	await _frames(3)
	for dialog: AcceptDialog in dock.find_children("*", "AcceptDialog", true, false):
		if dialog.visible and dialog.get_class() == "ConfirmationDialog" and command == "Delete":
			dialog.confirmed.emit()
			dialog.hide()
		elif dialog.visible:
			dialog.hide()
			return dialog.dialog_text
	return ""

func _select(paths: Array) -> String:
	EditorInterface.get_selection().clear()
	for path: String in paths:
		if not _node(path):
			return "no node " + path
		EditorInterface.get_selection().add_node(_node(path))
	await _frames(3)
	return ""

func _node(path: String) -> Node:
	return EditorInterface.get_edited_scene_root().get_node_or_null(NodePath(path))

func _frames(count: int) -> void:
	for frame in count:
		await get_tree().process_frame
