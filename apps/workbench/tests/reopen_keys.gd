extends SceneTree
## Reopens the saved enemy and checks the key times Workbench reported for walk.

func _initialize() -> void:
	var expected: Array = JSON.parse_string(FileAccess.get_file_as_string(OS.get_cmdline_user_args()[0]))
	var scene := (ResourceLoader.load("res://enemy/enemy.tscn") as PackedScene).instantiate()
	var player := scene.get_node_or_null("Enemy/AnimationPlayer") as AnimationPlayer
	var walk := player.get_animation("walk") if player else null
	var valid := walk != null and walk.track_get_key_count(0) == expected.size()
	for key in expected.size() if valid else 0:
		valid = valid and is_equal_approx(walk.track_get_key_time(0, key), expected[key])
	scene.free()
	if valid:
		print("GODOT KEYS REOPEN PASS %d keys" % expected.size())
	quit(0 if valid else 1)
