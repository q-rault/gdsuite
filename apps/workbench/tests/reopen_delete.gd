extends SceneTree

func _initialize() -> void:
	var packed := ResourceLoader.load("res://stage/stage.tscn", "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
	if not packed:
		quit(1)
		return
	var scene := packed.instantiate() as Node3D
	var ok: bool = scene != null and not scene.has_node("ExtraFloor1") \
		and not scene.has_node("ExtraFloor2") \
		and scene.has_node("GridMap") and scene.has_node("Label3D") \
		and scene.get_meta("first_floor") == NodePath()
	if ok:
		print("GODOT DELETE REOPEN PASS surviving scene and cleared node reference")
	if scene:
		scene.free()
	quit(0 if ok else 1)
