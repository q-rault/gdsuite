extends SceneTree
## Godot reads the scene of the `scripts` mode again: each path of its script
## leads to the light that was moved.


func _init() -> void:
	var stage: Node = (load("res://stage/stage.tscn") as PackedScene).instantiate()
	var source := (stage.get_script() as GDScript).source_code
	var paths := RegEx.create_from_string("\\$\"([^\"]+)\"").search_all(source)
	assert(paths.size() == 2)
	for found in paths:
		if not stage.get_node_or_null(found.get_string(1)) is DirectionalLight3D:
			printerr("ERROR: %s leads nowhere" % found.get_string(1))
			quit(1)
			return
	print("SCRIPTS GODOT PASS the %d paths of the script lead to the light, under its new parent" % paths.size())
	stage.free()
	quit()
