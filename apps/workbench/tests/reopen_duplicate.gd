extends SceneTree

func _initialize() -> void:
	var packed := ResourceLoader.load("res://stage/stage.tscn", "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
	if not packed:
		quit(1)
		return
	var scene := packed.instantiate() as Node3D
	var first := scene.get_node_or_null("ExtraFloor1") as MeshInstance3D
	var second := scene.get_node_or_null("ExtraFloor2") as MeshInstance3D
	var first_copy := scene.get_node_or_null("ExtraFloor1Copy") as MeshInstance3D
	var second_copy := scene.get_node_or_null("ExtraFloor2Copy") as MeshInstance3D
	var original_child := scene.get_node_or_null("ExtraFloor1/DupProbe") as Node3D
	var copied_child := scene.get_node_or_null("ExtraFloor1Copy/DupProbe") as Node3D
	var original_limb := scene.get_node_or_null("ExtraFloor2/DupInstance/Limb") as Marker3D
	var copied_limb := scene.get_node_or_null("ExtraFloor2Copy/DupInstance/Limb") as Marker3D
	var ok := first != null and second != null and first_copy != null and second_copy != null and original_child != null and copied_child != null and original_limb != null and copied_limb != null
	if ok:
		ok = first.transform == first_copy.transform and second.transform == second_copy.transform \
			and first.mesh == first_copy.mesh and second.mesh == second_copy.mesh \
			and original_child.transform == copied_child.transform \
			and original_child.get_meta("peer") == NodePath("../../ExtraFloor2") \
			and copied_child.get_meta("peer") == NodePath("../../ExtraFloor2Copy") \
			and original_limb.position == Vector3(0, 1, 0) and copied_limb.position == original_limb.position \
			and copied_child.get_meta("instance_peer") == NodePath("../../ExtraFloor2Copy/DupInstance/Unchanged")
	if ok:
		print("GODOT DUPLICATE REOPEN PASS hierarchy, transforms and node references")
	scene.free()
	quit(0 if ok else 1)
