extends SceneTree
## Reopens the saved stage, checks the node paths, arrays and dictionaries of ExtraFloor1,
## and checks that Godot writes the node section exactly as the file has it.
## Godot numbers external resources again when it saves, so their ids are
## left out of the comparison.

func _section(text: String, header: String) -> String:
	var start := text.find(header)
	if start < 0:
		return ""
	var end := text.find("\n[", start + 1)
	var section := text.substr(start, (end if end >= 0 else text.length()) - start).strip_edges()
	var ids := RegEx.create_from_string('ExtResource\\("[^"]*"\\)')
	return ids.sub(section, "ExtResource(id)", true)

func _initialize() -> void:
	var packed := ResourceLoader.load("res://stage/stage.tscn") as PackedScene
	var scene := packed.instantiate()
	var floor := scene.get_node("ExtraFloor1") as MeshInstance3D
	var waypoints: Variant = floor.get("waypoints")
	# A typed array never equals an untyped one: compare the elements.
	var gardes: Variant = floor.get("gardes")
	var valid: bool = floor.skeleton == NodePath("../Reflection2") and floor.get("target") == NodePath("../Reflection1") \
		and waypoints is Array and (waypoints as Array).is_typed() and (waypoints as Array).get_typed_builtin() == TYPE_VECTOR3 \
		and waypoints == [Vector3(0, 3, 0)] and floor.get("tags") == PackedStringArray(["pont"]) \
		and floor.get_node(floor.skeleton) == scene.get_node("Reflection2") \
		and floor.get("cible") == scene.get_node("GridMap") and floor.get("stats") == {"vie": 3} \
		and gardes is Array and (gardes as Array).get_typed_class_name() == &"Node3D" and (gardes as Array).size() == 2 \
		and gardes[0] == null and gardes[1] == scene.get_node("GridMap") and floor.get("grille") == [[1, 5]] \
		and floor.get("points") == {Vector2i(1, 2): ""}
	var header := '[node name="ExtraFloor1"'
	var saved := _section(FileAccess.get_file_as_string("res://stage/stage.tscn"), header)
	var repacked := PackedScene.new()
	repacked.pack(scene)
	ResourceSaver.save(repacked, "user://resaved.tscn")
	var resaved := _section(FileAccess.get_file_as_string("user://resaved.tscn"), header)
	scene.free()
	valid = valid and not saved.is_empty() and saved == resaved
	if valid:
		print("GODOT COLLECTIONS REOPEN PASS node paths, the node variable and the array of nodes resolve, arrays and dictionaries reload, and Godot writes ExtraFloor1 the same way")
	else:
		print("GODOT COLLECTIONS REOPEN FAIL\n--- file\n%s\n--- Godot\n%s" % [saved, resaved])
	quit(0 if valid else 1)
