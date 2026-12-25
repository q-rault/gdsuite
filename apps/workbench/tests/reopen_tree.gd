extends SceneTree
## Reopens the scenes of the `tree` test in Godot, checks what the nodes became,
## and saves both again to compare the files.

func _initialize() -> void:
	var folder := OS.get_cmdline_user_args()[0]
	var street := _open("res://tree/street.tscn", folder + "/street.tscn")
	var branch := _open("res://tree/car.tscn", folder + "/car.tscn")
	if not street or not branch:
		print("TREE GODOT FAIL a scene does not open")
		quit(1)
		return
	var car := street.get_node_or_null("Street/Car") as CharacterBody2D
	var post := street.get_node_or_null("Street/Post") as PointLight2D
	var player := street.get_node_or_null("Street/Player") as AnimationPlayer
	var valid := street.name == &"Yard" and car != null and post != null and player != null and street.has_node("Street/Post2")
	if valid:
		var track := player.get_animation(&"swing").track_get_path(0)
		valid = car.position == Vector2(60, 80) and car.get("speed") == 7.0 and car.get_node(car.get("target")) == post and post.unique_name_in_owner \
			and post.is_in_group(&"lamps") and player.get_node(player.root_node).get_node_and_resource(track)[0] == street.get_node("Bench") \
			and post.visibility_changed.is_connected(street.get_node("Bench").show) and (branch as Node2D).position == Vector2.ZERO
	print("TREE GODOT %s %s" % ["PASS" if valid else "FAIL", street.name])
	street.free()
	branch.free()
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
