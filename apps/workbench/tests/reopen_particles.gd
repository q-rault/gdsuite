extends SceneTree
## Reopens the scene of the `particles` test in Godot, checks its particles, and
## saves it again with its material to compare the files.

func _initialize() -> void:
	var folder := OS.get_cmdline_user_args()[0]
	var scene := _open("res://particles/night.tscn", folder + "/night.tscn")
	var coal := load("res://particles/coal.tres") as ParticleProcessMaterial
	if not scene or not coal or ResourceSaver.save(coal, folder + "/coal.tres") != OK:
		print("PARTICLES GODOT FAIL a file does not open")
		quit(1)
		return
	var fire := scene.get_node("Fire") as CPUParticles2D
	var smoke := scene.get_node("Smoke") as GPUParticles2D
	var made := smoke.process_material as ParticleProcessMaterial if smoke else null
	var valid := fire != null and made != null and fire.emission_points.size() > 100 and fire.emission_normals.size() == fire.emission_points.size() \
		and fire.emission_colors.size() == fire.emission_points.size() and fire.amount == 160 and smoke.amount == 12 and smoke.has_node("Under") \
		and made.gravity.y == -40.0 and made.emission_point_count > 1000 and coal.emission_point_count == made.emission_point_count \
		and coal.gravity.y == 98.0 and coal.emission_point_texture.get_image().get_pixel(0, 0).r < 0.0
	if not valid:
		print("fire ", fire.emission_points.size(), " ", fire.emission_normals.size(), " ", fire.emission_colors.size(), " ", fire.amount)
		print("smoke ", smoke.amount, " ", made.gravity, " ", made.emission_point_count, " coal ", coal.gravity)
	print("PARTICLES GODOT %s %d points" % ["PASS" if valid else "FAIL", coal.emission_point_count])
	scene.free()
	quit(0 if valid else 1)

func _open(path: String, copy: String) -> Node:
	var file := load(path) as PackedScene
	if not file:
		return null
	var scene := file.instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var packed := PackedScene.new()
	packed.pack(scene)
	ResourceSaver.save(packed, copy)
	return scene
