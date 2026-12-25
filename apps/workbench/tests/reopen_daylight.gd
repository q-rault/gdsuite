extends SceneTree
## Godot finds the light and the sky the panel added, and saves the same scene.

func _init() -> void:
	var path := "res://daylight/dusk.tscn"
	var scene: Node = load(path).instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var sun: DirectionalLight3D = scene.get_node("DirectionalLight3D")
	assert(sun.shadow_enabled and is_equal_approx(sun.rotation_degrees.x, -12.0))
	var environment: Environment = scene.get_node("WorldEnvironment").environment
	assert(environment.background_mode == Environment.BG_SKY and environment.tonemap_mode == Environment.TONE_MAPPER_FILMIC)
	var packed := PackedScene.new()
	packed.pack(scene)
	ResourceSaver.save(packed, "res://daylight/godot.tscn")
	scene.free()
	print("GODOT DAYLIGHT REOPEN PASS")
	quit()
