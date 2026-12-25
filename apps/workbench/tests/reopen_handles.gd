extends SceneTree
## Godot reads what the handles wrote, and saves the same values.

func _init() -> void:
	for file: String in ["space", "flat"]:
		var path := "res://handles/%s.tscn" % file
		var scene: Node = load(path).instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
		if file == "space":
			var curve: Curve3D = scene.get_node("Rail").curve
			assert(curve.point_count == 4 and curve.closed)
			assert(scene.get_node("Body/Wall").polygon.size() == 3)
		else:
			assert(scene.get_node("Body/Hull").polygon.size() == 4)
			assert(scene.get_node("Shade").occluder.polygon.size() == 3)
		var packed := PackedScene.new()
		packed.pack(scene)
		ResourceSaver.save(packed, "res://handles/%s-godot.tscn" % file)
		scene.free()
	print("GODOT HANDLES REOPEN PASS")
	quit()
