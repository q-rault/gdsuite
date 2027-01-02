extends Node
## Says which events it gets, and stops the one the world asks it to.


func told(kind: String, event: InputEvent) -> void:
	var world := get_node("/root/World")
	print(name, kind, " ", event, " ", event.is_action("ui_accept"))
	if world.stop == name + kind:
		get_viewport().set_input_as_handled()
		print("handled ", get_viewport().is_input_handled())


func _input(event: InputEvent) -> void:
	told("_input", event)


func _shortcut_input(event: InputEvent) -> void:
	told("_shortcut_input", event)


func _unhandled_key_input(event: InputEvent) -> void:
	told("_unhandled_key_input", event)


func _unhandled_input(event: InputEvent) -> void:
	told("_unhandled_input", event)
