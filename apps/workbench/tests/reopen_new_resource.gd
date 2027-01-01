extends SceneTree
## Reopens the scene of the `new-resource` test in Godot, checks the resources
## the inspector made, and saves it again to compare the files.

func _initialize() -> void:
	var packed := ResourceLoader.load("res://resources/demo.tscn") as PackedScene
	var scene := packed.instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var box := (scene.get_node("Box") as MeshInstance3D).mesh as BoxMesh
	var texture := (scene.get_node("Camera") as Camera3D).environment.adjustment_color_correction as NoiseTexture3D
	var held := scene.get_node("Holder").get("anything") as BoxMesh
	var valid := held != null and held.size == Vector3(2, 1, 1) and box != null and box.size == Vector3.ONE and texture != null
	print("NEW RESOURCE GODOT %s the two BoxMesh and the NoiseTexture3D" % ("PASS" if valid else "FAIL"))
	var repacked := PackedScene.new()
	repacked.pack(scene)
	ResourceSaver.save(repacked, OS.get_cmdline_user_args()[0])
	scene.free()
	quit(0 if valid else 1)
