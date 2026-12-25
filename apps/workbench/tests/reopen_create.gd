extends SceneTree

func _initialize() -> void:
	var packed := ResourceLoader.load("res://stage/stage.tscn", "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
	if not packed:
		quit(1)
		return
	var scene := packed.instantiate() as Node3D
	var cube := scene.get_node_or_null("Cube") as MeshInstance3D
	var expected: Array = JSON.parse_string(FileAccess.get_file_as_string(OS.get_cmdline_user_args()[0]))
	var position := Vector3(expected[0], expected[1], expected[2])
	var ok: bool = cube != null and cube.mesh is BoxMesh and cube.get_parent() == scene \
		and cube.position.is_equal_approx(position) and scene.has_node("ExtraFloor1") \
		and scene.has_node("ExtraFloor2")
	if ok:
		print("GODOT CREATE REOPEN PASS cube, mesh and placement")
	scene.free()
	quit(0 if ok else 1)
