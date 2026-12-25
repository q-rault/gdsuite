extends SceneTree
## Resaves a scene the way Godot's editor would: the scene, then the output
## path, after --. With a --check flag, also checks what the test built.

func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	var packed := ResourceLoader.load(args[0]) as PackedScene
	# The edit state lets pack() keep instances as instances, with their overrides only.
	var scene := packed.instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var valid := true
	if "--check-assets" in args:
		var floor := scene.get_node_or_null("ExtraFloor1") as MeshInstance3D
		var material := floor.material_override as StandardMaterial3D if floor else null
		var other := scene.get_node_or_null("ExtraFloor2") as MeshInstance3D
		var own := floor.material_overlay as StandardMaterial3D if floor else null
		var shared := other.material_overlay as StandardMaterial3D if other else null
		valid = material != null and material.resource_path == "res://stage/floor_material.tres" and material.albedo_texture != null \
			and material.albedo_texture.resource_path == "res://stage/tiles_albedo.webp" and material.albedo_color == Color(1, 0, 0, 1) \
			and material.roughness_texture != null and material.roughness_texture.resource_path == "res://stage/tiles_rough.webp" \
			and material.next_pass is StandardMaterial3D and material.next_pass.resource_path.begins_with("res://stage/floor_material.tres::") \
			and own != null and shared != null and own != shared and own.albedo_color == Color(0, 1, 0, 1) and shared.albedo_color == own.albedo_color
		print("GODOT ASSETS %s ExtraFloor1 uses the red floor_material.tres with its textures and next pass, and its own copy of the shared green material" % ("PASS" if valid else "FAIL"))
		# The material file is what Godot itself writes for it.
		if material:
			var written := FileAccess.get_file_as_string(material.resource_path)
			ResourceSaver.save(material, "user://floor_material_resaved.tres")
			var resaved := FileAccess.get_file_as_string("user://floor_material_resaved.tres")
			# Saved elsewhere, Godot names the file's external resources again and gives it no uid.
			# Run as a game, it also knows no uid for imported textures: the editor writes them, as we do.
			var ids := RegEx.create_from_string("(id=|ExtResource\\()\"[^\"]+\"")
			var uids := RegEx.create_from_string(" uid=\"uid://[^\"]+\"")
			var body := func(text: String) -> String: return ids.sub(uids.sub(text.substr(text.find("\n")), "", true), "$1\"#\"", true)
			var same: bool = written.get_slice("\n", 0).begins_with(resaved.get_slice("\n", 0).trim_suffix("]")) \
				and body.call(written) == body.call(resaved)
			if not same:
				printerr("written:\n%s\nresaved:\n%s" % [written, resaved])
			valid = valid and same
			print("GODOT ASSETS FILE %s floor_material.tres is line for line what Godot writes" % ("PASS" if same else "FAIL"))
	if "--check-editable" in args:
		var coin := scene.get_node_or_null("Coin")
		var circle := coin.get_node_or_null("Circle") as MeshInstance3D if coin else null
		valid = circle != null and scene.is_editable_instance(coin) and not circle.visible and circle.extra_cull_margin == 0.0
		print("GODOT EDITABLE %s the coin's children are editable and Circle is hidden in the stage" % ("PASS" if valid else "FAIL"))
	if "--check-level" in args:
		var cube := scene.get_node_or_null("Cube") as MeshInstance3D
		var material := cube.material_override as StandardMaterial3D if cube else null
		var coin := scene.get_node_or_null("Coin") as Area3D
		valid = cube != null and cube.mesh is BoxMesh and material != null \
			and material.albedo_color.is_equal_approx(Color(1, 0, 0, 1)) \
			and coin != null and coin.scene_file_path == "res://coin/coin.tscn" and coin.input_ray_pickable \
			and is_equal_approx(coin.position.x, 24.0)
		print("GODOT LEVEL %s red cube, coin instance overridden and moved" % ("PASS" if valid else "FAIL"))
	if "--check-instances" in args:
		var parent := scene.get_node("ExtraFloor1")
		var coin := scene.get_node_or_null("Coin") as Area3D
		var nested := parent.get_node_or_null("Coin2") as Area3D
		var source := load("res://coin/coin.tscn") as PackedScene
		var expected := source.instantiate(PackedScene.GEN_EDIT_STATE_INSTANCE) as Area3D
		valid = coin != null and nested != null and coin.scene_file_path == expected.scene_file_path \
			and nested.scene_file_path == expected.scene_file_path and nested.owner == scene \
			and not coin.input_ray_pickable and not nested.input_ray_pickable \
			and coin.has_node("Circle") and nested.has_node("Circle") and nested.transform == expected.transform
		if valid:
			# Independently add the same child as Godot's editor. Keep the saved
			# scene intact so the order/fidelity check can compare its sections.
			var probe := packed.instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
			var probe_parent := probe.get_node("ExtraFloor1")
			probe_parent.get_node("Coin2").free()
			probe_parent.add_child(expected, true)
			expected.owner = probe
			valid = expected.name == nested.name and expected.get_index() == nested.get_index()
			probe_parent.remove_child(expected)
			probe.free()
		expected.free()
		print("GODOT INSTANCES REOPEN %s both coins reopen, with Godot’s name and default transform under ExtraFloor1" % ("PASS" if valid else "FAIL"))
	var repacked := PackedScene.new()
	repacked.pack(scene)
	ResourceSaver.save(repacked, args[1])
	scene.free()
	quit(0 if valid else 1)
