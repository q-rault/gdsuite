extends SceneTree
## Reopens the scene of the `cells-edit` test in Godot, checks its layers, and
## saves it again to compare the file.

func _initialize() -> void:
	var scene := _open("res://cells/layers.tscn", OS.get_cmdline_user_args()[0] + "/layers.tscn")
	if not scene:
		print("CELLS-EDIT GODOT FAIL the scene does not open")
		quit(1)
		return
	var ground := scene.get_node("Ground") as TileMapLayer
	var deco := scene.get_node("Deco") as TileMapLayer
	var valid := ground.get_used_cells().size() == 9 and ground.get_used_cells_by_id(0, Vector2i(1, 0)).size() == 9 \
		and ground.get_cell_source_id(Vector2i(4, 4)) == 0 and deco.get_used_cells().size() == 3
	print("CELLS-EDIT GODOT %s %d and %d tiles" % ["PASS" if valid else "FAIL", ground.get_used_cells().size(), deco.get_used_cells().size()])
	scene.free()
	quit(0 if valid else 1)

func _open(path: String, copy: String) -> Node:
	var file := load(path) as PackedScene
	if not file:
		return null
	var scene := file.instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var packed := PackedScene.new()
	packed.pack(scene)
	ResourceSaver.save(packed, copy)
	return scene
