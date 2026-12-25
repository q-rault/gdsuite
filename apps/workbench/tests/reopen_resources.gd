extends SceneTree
## Reopens the saved stage, checks the material created on ExtraFloor1, and
## checks that Godot writes the node and the material exactly as the file has
## them. Godot numbers resources again when it saves, so ids are left out.

func _section(text: String, header: String) -> String:
	var start := text.find(header)
	if start < 0:
		return ""
	var end := text.find("\n[", start + 1)
	var section := text.substr(start, (end if end >= 0 else text.length()) - start).strip_edges()
	var ids := RegEx.create_from_string('(ExtResource|SubResource)\\("[^"]*"\\)| id="[^"]*"')
	return ids.sub(section, "$1(id)", true)

func _initialize() -> void:
	var packed := ResourceLoader.load("res://stage/stage.tscn") as PackedScene
	var scene := packed.instantiate()
	var floor := scene.get_node("ExtraFloor1") as MeshInstance3D
	var material := floor.material_override as StandardMaterial3D
	var valid := material != null and material.albedo_color.is_equal_approx(Color(1, 0, 0, 1)) \
		and is_equal_approx(material.metallic, 0.5)
	var file := FileAccess.get_file_as_string("res://stage/stage.tscn")
	var repacked := PackedScene.new()
	repacked.pack(scene)
	ResourceSaver.save(repacked, "user://resaved.tscn")
	var resaved := FileAccess.get_file_as_string("user://resaved.tscn")
	scene.free()
	var report := ""
	for header in ['[node name="ExtraFloor1"', '[sub_resource type="StandardMaterial3D"']:
		var saved := _section(file, header)
		var godot := _section(resaved, header)
		if saved.is_empty() or saved != godot:
			valid = false
			report += "\n--- file\n%s\n--- Godot\n%s" % [saved, godot]
	if valid:
		print("GODOT RESOURCES REOPEN PASS red metallic material, and Godot writes it and ExtraFloor1 the same way")
	else:
		print("GODOT RESOURCES REOPEN FAIL", report)
	quit(0 if valid else 1)
