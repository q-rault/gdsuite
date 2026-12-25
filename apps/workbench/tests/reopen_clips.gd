extends SceneTree
## Reopens the saved enemy and checks the animations Workbench created, renamed,
## duplicated and removed.

func _initialize() -> void:
	var expected: Array = JSON.parse_string(FileAccess.get_file_as_string(OS.get_cmdline_user_args()[0]))
	var scene := (ResourceLoader.load("res://enemy/enemy.tscn") as PackedScene).instantiate()
	var player := scene.get_node_or_null("Enemy/AnimationPlayer") as AnimationPlayer
	var names: Array = []
	for name in player.get_animation_list() if player else []:
		names.append(str(name))
	var valid := names == expected and not player.has_animation("idle")
	if valid:
		var bond := player.get_animation("bond")
		var copy := player.get_animation("marche")
		var walk := player.get_animation("walk")
		valid = is_equal_approx(bond.length, 0.5) and bond.loop_mode == Animation.LOOP_LINEAR \
			and bond.get_track_count() == 0 and bond.resource_name == "bond" \
			and copy.get_track_count() == walk.get_track_count() and is_equal_approx(copy.length, walk.length) \
			and copy.track_get_key_count(0) == walk.track_get_key_count(0) and player.autoplay == &"walk"
	scene.free()
	if valid:
		print("GODOT CLIPS REOPEN PASS %s" % [names])
	else:
		print("GODOT CLIPS REOPEN FAIL %s expected %s" % [names, expected])
	quit(0 if valid else 1)
