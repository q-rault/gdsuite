extends SceneTree

const SCENE := "res://stage/stage.tscn"

func _initialize() -> void:
	call_deferred("_verify")

func _verify() -> void:
	var packed := ResourceLoader.load(SCENE, "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
	if not packed:
		quit(1)
		return
	var scene := packed.instantiate() as Node3D
	var floor := scene.get_node_or_null("ExtraFloor2/ExtraFloor1") as MeshInstance3D
	var ok := floor != null and not scene.has_node("ExtraFloor1")
	if ok:
		# Suppress gameplay before entering the tree to read the global transform.
		_detach_scripts(scene)
		root.add_child(scene)
		var expected := Transform3D(Basis.IDENTITY, Vector3(19, -3, 17))
		ok = floor.global_transform.is_equal_approx(expected) \
			and floor.get_node_or_null(floor.skeleton) == scene.get_node("GridMap")
	if ok:
		# Save at the same path in the disposable test project so Godot retains
		# the scene's external resource IDs as it would during a normal resave.
		var original := _floor_section(FileAccess.get_file_as_string(SCENE))
		var resaved := PackedScene.new()
		ok = "--resave-test-copy" in OS.get_cmdline_user_args() \
			and resaved.pack(scene) == OK and ResourceSaver.save(resaved, SCENE) == OK
		if ok:
			var regenerated := _floor_section(FileAccess.get_file_as_string(SCENE))
			ok = not original.is_empty() and original == regenerated
			if not ok:
				printerr("Moved section changed on Godot resave:\n", original, "\n", regenerated)
	if ok:
		print("GODOT REPARENT REOPEN PASS parent, global transform, skeleton path and resaved section")
	scene.free()
	quit(0 if ok else 1)

func _floor_section(text: String) -> String:
	var start := text.find('[node name="ExtraFloor1" ')
	if start < 0:
		return ""
	var end := text.find("\n[", start)
	return text.substr(start, end - start if end >= 0 else -1).strip_edges()

func _detach_scripts(node: Node) -> void:
	node.set_script(null)
	for child in node.get_children():
		_detach_scripts(child)
