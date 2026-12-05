@tool
extends PopupMenu
## The Tests dock's right-click menu on a script or a test: run it, run the
## selected ones, or open it.

signal run_requested(targets: PackedStringArray)
## `name` empty opens the script.
signal open_requested(file: String, name: String)

const MENU_RUN := 0
const MENU_OPEN := 1
const MENU_RUN_SELECTED := 2

## "file" or "file::test": the row clicked.
var _target := ""
var _selected := PackedStringArray()


func _ready() -> void:
	id_pressed.connect(_on_id_pressed)


## Opens at `at`, on screen, for `target`, the row clicked, with `selected`
## the targets of the selected rows.
func open(target: String, selected: PackedStringArray, at: Vector2i) -> void:
	_target = target
	_selected = selected
	clear()
	if selected.size() > 1:
		add_item("Run the %d selected" % selected.size(), MENU_RUN_SELECTED)
	else:
		add_item("Run", MENU_RUN)
	add_item("Open", MENU_OPEN)
	position = at
	reset_size()
	popup()


func _on_id_pressed(id: int) -> void:
	match id:
		MENU_RUN:
			run_requested.emit(PackedStringArray([_target]))
		MENU_RUN_SELECTED:
			run_requested.emit(_selected)
		MENU_OPEN:
			var test_name := _target.get_slice("::", 1) if "::" in _target else ""
			open_requested.emit(_target.get_slice("::", 0), test_name)
