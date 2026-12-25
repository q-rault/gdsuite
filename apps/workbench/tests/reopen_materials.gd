extends SceneTree
## Reopens the scene of the `materials` test in Godot, checks what the
## inspector wrote, and saves it again to compare the files.

func _initialize() -> void:
	var packed := ResourceLoader.load("res://materials/demo.tscn") as PackedScene
	var scene := packed.instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var tint := (scene.get_node("Box") as MeshInstance3D).material_override as ShaderMaterial
	var plain := (scene.get_node("Plain") as MeshInstance3D).material_override as ShaderMaterial
	var ramp := (scene.get_node("Ramp") as MeshInstance3D).material_override as StandardMaterial3D
	var gradient := (ramp.albedo_texture as GradientTexture1D).gradient
	var curve := (ramp.roughness_texture as CurveTexture).curve
	var valid: bool = tint.get_shader_parameter("tint") == Color.BLUE and tint.get_shader_parameter("extra") == 0.75 \
		and tint.get_shader_parameter("weights") == Vector4(1, 1, 1, 0.5) \
		and plain.shader.resource_path == "res://materials/plain.gdshader" and plain.shader.code.begins_with("shader_type spatial;\n\nvoid vertex()") \
		and gradient.sample(0.25).is_equal_approx(Color.RED) and is_equal_approx(gradient.sample(0.625).g, 0.5) \
		and curve.point_count == 3 and curve.max_value == 2.0 and is_equal_approx(curve.sample(0.5), 0.75)
	print("MATERIALS GODOT %s the parameters, the new shader, the gradient and the curve" % ("PASS" if valid else "FAIL"))
	var repacked := PackedScene.new()
	repacked.pack(scene)
	ResourceSaver.save(repacked, OS.get_cmdline_user_args()[0])
	scene.free()
	quit(0 if valid else 1)
