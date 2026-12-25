extends SceneTree
## Reopens the files of the `tileset` test in Godot, checks them, and saves
## them again to compare.

func _initialize() -> void:
	var folder := OS.get_cmdline_user_args()[0]
	var first := _open("res://tileset/first.tscn", folder + "/first.tscn")
	var level := _open("res://tileset/level.tscn", folder + "/level.tscn")
	var set := load("res://tileset/sol.tres") as TileSet
	if not first or not level or not set or ResourceSaver.save(set, folder + "/sol.tres") != OK:
		print("TILESET GODOT FAIL a file does not open")
		quit(1)
		return
	var made := (first.get_node("Ground") as TileMapLayer).tile_set
	var atlas := made.get_source(0) as TileSetAtlasSource
	var slope := atlas.get_tile_data(Vector2i(0, 1), 0)
	var valid: bool = atlas.get_tiles_count() == 19 and atlas.get_tile_size_in_atlas(Vector2i(4, 0)) == Vector2i(2, 2) \
		and made.get_physics_layer_collision_layer(0) == 5 and slope.get_collision_polygon_points(0, 0).size() == 3 \
		and slope.is_collision_polygon_one_way(0, 0) and atlas.get_tile_data(Vector2i(3, 1), 0).get_custom_data("dureté") == 7 \
		and atlas.get_tile_data(Vector2i(3, 1), 1).flip_h and atlas.get_tile_data(Vector2i(1, 0), 0).terrain == 0 \
		and set.get_terrain_name(0, 0) == "Prairie" and (level.get_node("Ground") as TileMapLayer).get_used_cells().size() == 13
	print("TILESET GODOT %s %d tiles, %d cells" % ["PASS" if valid else "FAIL", atlas.get_tiles_count(), (level.get_node("Ground") as TileMapLayer).get_used_cells().size()])
	first.free()
	level.free()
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
