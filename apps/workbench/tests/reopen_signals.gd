extends SceneTree

func _initialize() -> void:
	var scene := load("res://stage/stage.tscn") as PackedScene
	var root := scene.instantiate() if scene else null
	if not root:
		quit(1)
		return
	var node := root.get_node("ExtraFloor1")
	var signal_name := &"changed_value"
	var callback := Callable(node, &"_on_extra_floor_1_changed_value")
	var connections := node.get_signal_connection_list(signal_name)
	var valid := callback.is_valid() and connections.size() == 1 and node.is_connected(signal_name, callback)
	if valid:
		valid = node.emit_signal(signal_name, 42) == OK
	root.free()
	if valid:
		print("SIGNALS GODOT PASS Godot reopened the scene and emitted the connected signal")
	quit(0 if valid else 1)
