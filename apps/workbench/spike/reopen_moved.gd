extends SceneTree
## The checks of tests/reopen_reparent.gd, for a floor that has a script.

func _initialize() -> void:
	_verify.call_deferred()

func _verify() -> void:
	var scene := (load("res://stage/stage.tscn") as PackedScene).instantiate() as Node3D
	var floor := scene.get_node_or_null("ExtraFloor2/ExtraFloor1") as MeshInstance3D
	var ok := floor != null and not scene.has_node("ExtraFloor1")
	if ok:
		for node: Node in [scene] + scene.find_children("*", "", true, false):
			node.set_script(null)
		root.add_child(scene)
		ok = floor.global_transform.is_equal_approx(Transform3D(Basis.IDENTITY, Vector3(19, -3, 17))) \
			and floor.get_node_or_null(floor.skeleton) == scene.get_node("GridMap")
	print("REOPEN ", "PASS" if ok else "FAIL")
	quit(0 if ok else 1)
