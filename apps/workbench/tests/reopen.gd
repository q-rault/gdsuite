extends SceneTree

func _initialize() -> void:
	var packed := ResourceLoader.load("res://stage/stage.tscn", "PackedScene", ResourceLoader.CACHE_MODE_IGNORE_DEEP) as PackedScene
	if not packed:
		quit(1)
		return
	var scene := packed.instantiate() as Node3D
	var floor_node := scene.get_node_or_null("ExtraFloor1") as MeshInstance3D
	var grid := scene.get_node_or_null("GridMap")
	var expected := Transform3D(Basis.from_euler(Vector3(deg_to_rad(5), 0, 0)).scaled_local(Vector3(1, 1.1, 1)), Vector3(19.25, -3, 17))
	var args := OS.get_cmdline_user_args()
	if not args.is_empty() and FileAccess.file_exists(args[0]):
		var snapshot: Variant = JSON.parse_string(FileAccess.get_file_as_string(args[0]))
		if snapshot is Array:
			var group_ok: bool = grid != null and snapshot.size() == 2
			for member in snapshot:
				var node := scene.get_node_or_null(NodePath(member.path)) as Node3D
				group_ok = group_ok and node != null and node.transform.is_equal_approx(_transform(member))
			if group_ok:
				print("GODOT GROUP REOPEN PASS both independent transforms")
			scene.free()
			quit(0 if group_ok else 1)
			return
		expected = _transform(snapshot)
	var ok := floor_node != null and floor_node.transform.is_equal_approx(expected) and grid != null
	if ok:
		print("GODOT REOPEN PASS ExtraFloor1 ", floor_node.transform)
	scene.free()
	quit(0 if ok else 1)

func _transform(snapshot: Dictionary) -> Transform3D:
	var b: Array = snapshot.basis
	var p: Array = snapshot.position
	return Transform3D(Basis(Vector3(b[0], b[3], b[6]), Vector3(b[1], b[4], b[7]), Vector3(b[2], b[5], b[8])), Vector3(p[0], p[1], p[2]))
