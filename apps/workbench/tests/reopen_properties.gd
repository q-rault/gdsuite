extends SceneTree
## Reopens the saved stage, checks the edited properties of ExtraFloor1, and
## checks that Godot writes the node section exactly as the file has it.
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
	var valid := is_equal_approx(floor.extra_cull_margin, 2.5) and floor.cast_shadow == GeometryInstance3D.SHADOW_CASTING_SETTING_ON \
		and is_equal_approx(float(floor.get("speed")), 3.5) and int(floor.get("mood")) == 0
	var header := '[node name="ExtraFloor1"'
	var saved := _section(FileAccess.get_file_as_string("res://stage/stage.tscn"), header)
	var repacked := PackedScene.new()
	repacked.pack(scene)
	ResourceSaver.save(repacked, "user://resaved.tscn")
	var resaved := _section(FileAccess.get_file_as_string("user://resaved.tscn"), header)
	scene.free()
	valid = valid and not saved.is_empty() and saved == resaved
	if valid:
		print("GODOT PROPERTIES REOPEN PASS extra_cull_margin 2.5, speed 3.5, and Godot writes ExtraFloor1 the same way")
	else:
		print("GODOT PROPERTIES REOPEN FAIL\n--- file\n%s\n--- Godot\n%s" % [saved, resaved])
	quit(0 if valid else 1)
