extends SceneTree

func _initialize() -> void:
	var packed := ResourceLoader.load("res://stage/stage.tscn", "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
	if not packed:
		quit(1)
		return
	var scene := packed.instantiate() as Node3D
	var child := scene.get_node_or_null("Plancher Nord/DupProbe") as Node3D
	var ok: bool = child != null and not scene.has_node("ExtraFloor1") \
		and scene.get_node_or_null(scene.get_meta("first_floor")) == child \
		and child.get_meta("peer") == NodePath("../../ExtraFloor2")
	if ok:
		print("GODOT RENAME REOPEN PASS hierarchy and relative references")
	scene.free()
	quit(0 if ok else 1)
