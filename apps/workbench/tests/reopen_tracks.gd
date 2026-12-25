extends SceneTree
## Reopens the saved enemy and checks the tracks of walk after the track edits.

func _initialize() -> void:
	var expected: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(OS.get_cmdline_user_args()[0]))
	var scene := (ResourceLoader.load("res://enemy/enemy.tscn") as PackedScene).instantiate()
	var player := scene.get_node_or_null("Enemy/AnimationPlayer") as AnimationPlayer
	var walk := player.get_animation("walk") if player else null
	var paths: Array = expected.paths
	var valid := walk != null and walk.get_track_count() == paths.size()
	for track in paths.size() if valid else 0:
		valid = valid and str(walk.track_get_path(track)) == paths[track]
	var added := int(expected.new)
	if valid:
		valid = walk.track_get_type(added) == Animation.TYPE_POSITION_3D \
			and walk.track_get_interpolation_type(added) == int(expected.interp) \
			and walk.track_get_key_count(added) == 1 \
			and walk.track_get_key_value(added, 0).is_equal_approx((scene.get_node("Enemy/Skeleton/RayFloor") as Node3D).position)
	var property := int(expected.property)
	if valid:
		valid = walk.track_get_type(property) == Animation.TYPE_VALUE \
			and str(walk.track_get_path(property)) == "Skeleton/RayFloor:target_position" \
			and walk.track_get_key_count(property) == 1 \
			and walk.track_get_key_value(property, 0) == (scene.get_node("Enemy/Skeleton/RayFloor") as RayCast3D).target_position
	scene.free()
	if valid:
		print("GODOT TRACKS REOPEN PASS %d tracks, new position track at %d, target_position track at %d" % [paths.size(), added, property])
	else:
		var details := []
		if walk:
			for track in walk.get_track_count():
				details.append("%s %d interp %d keys %d" % [walk.track_get_path(track), walk.track_get_type(track), walk.track_get_interpolation_type(track), walk.track_get_key_count(track)])
		print("GODOT TRACKS REOPEN FAIL expected %s\n%s" % [expected, "\n".join(details)])
	quit(0 if valid else 1)
