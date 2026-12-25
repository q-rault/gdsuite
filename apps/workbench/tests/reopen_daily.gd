extends SceneTree
## The official Godot opens what the `daily` mode pasted and saved.

func _init() -> void:
	var coin: Node = load("res://coin/coin.tscn").instantiate()
	var floor_node := coin.get_node("ExtraFloor1") as MeshInstance3D
	assert(floor_node and floor_node.mesh and floor_node.mesh.resource_path == "res://stage/meshes/floor.res", "the pasted node has its mesh")
	var copy: Node = load("res://stage/copie.tscn").instantiate()
	if coin.get_child(coin.get_child_count() - 1) != floor_node or copy.get_node_or_null("ExtraFloor1") == null:
		printerr("ERROR: the nodes are not in place")
		quit(1)
		return
	print("DAILY GODOT PASS the engine reads the pasted node and the saved copy")
	coin.free()
	copy.free()
	quit()
