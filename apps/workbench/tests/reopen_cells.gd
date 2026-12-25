extends SceneTree
## Reopens the scenes of the `cells` test in Godot, checks their cells, and
## saves them again to compare the files.

func _initialize() -> void:
	var folder := OS.get_cmdline_user_args()[0]
	var level := _open("res://cells/level.tscn", folder + "/level.tscn")
	var blocks := _open("res://cells/blocks.tscn", folder + "/blocks.tscn")
	if not level or not blocks:
		print("CELLS GODOT FAIL a scene does not open")
		quit(1)
		return
	var ground := level.get_node("Ground") as TileMapLayer
	var map := blocks.get_node("Blocks") as GridMap
	var valid: bool = ground.get_used_cells().size() == 19 and ground.get_cell_atlas_coords(Vector2i(4, 5)) == Vector2i(0, 1) \
		and ground.get_cell_source_id(Vector2i(1, 2)) == -1 and map.get_used_cells_by_item(7).size() > 3
	print("CELLS GODOT %s %d tiles, %d meshes" % ["PASS" if valid else "FAIL", ground.get_used_cells().size(), map.get_used_cells().size()])
	level.free()
	blocks.free()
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
