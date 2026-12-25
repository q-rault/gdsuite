extends SceneTree

func _initialize() -> void:
	var packed := ResourceLoader.load("res://stage/stage.tscn") as PackedScene
	var scene := packed.instantiate() if packed else null
	var light := scene.get_node_or_null("OpticsLight") as OmniLight3D if scene else null
	var camera := scene.get_node_or_null("OpticsCamera") as Camera3D if scene else null
	var valid := light and camera
	if valid:
		valid = is_equal_approx(light.light_energy, 2.5) and light.shadow_enabled
		valid = valid and light.light_color.is_equal_approx(Color(1.0, 0.0, 128.0 / 255.0, 0.5))
		valid = valid and camera.projection == Camera3D.PROJECTION_ORTHOGONAL
		valid = valid and is_equal_approx(camera.size, 14.0) and is_equal_approx(camera.fov, 60.0)
		valid = valid and is_equal_approx(camera.near, 0.25) and is_equal_approx(camera.far, 125.0)
	if scene:
		scene.free()
	if valid:
		print("GODOT OPTICS REOPEN PASS")
	quit(0 if valid else 1)
