extends SceneTree
## Reopens the saved enemy and checks the key times and the edited key value of walk.

func _initialize() -> void:
	var expected: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(OS.get_cmdline_user_args()[0]))
	var scene := (ResourceLoader.load("res://enemy/enemy.tscn") as PackedScene).instantiate()
	var player := scene.get_node_or_null("Enemy/AnimationPlayer") as AnimationPlayer
	var walk := player.get_animation("walk") if player else null
	var times: Array = expected.times
	var valid := walk != null and walk.track_get_key_count(0) == times.size()
	for key in times.size() if valid else 0:
		valid = valid and is_equal_approx(walk.track_get_key_time(0, key), times[key])
	var value := Vector3.ZERO
	if valid:
		value = walk.track_get_key_value(0, int(expected.key))
		var wanted := Vector3(expected.value[0], expected.value[1], expected.value[2])
		valid = value.is_equal_approx(wanted) and is_equal_approx(value.y, 0.75)
	scene.free()
	if valid:
		print("GODOT VALUES REOPEN PASS key %d at %.3f s = %s" % [int(expected.key), times[int(expected.key)], value])
	else:
		print("GODOT VALUES REOPEN FAIL %s" % value)
	quit(0 if valid else 1)
