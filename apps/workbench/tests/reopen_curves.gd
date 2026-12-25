extends SceneTree
## Reopens the saved enemy and checks the Bézier curve shaped in the curve view.

func _initialize() -> void:
	var expected: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(OS.get_cmdline_user_args()[0]))
	var track := int(expected.track)
	var scene := (ResourceLoader.load("res://enemy/enemy.tscn") as PackedScene).instantiate()
	var player := scene.get_node_or_null("Enemy/AnimationPlayer") as AnimationPlayer
	var walk := player.get_animation("walk") if player else null
	var valid: bool = walk != null and track == walk.get_track_count() - 1 \
		and walk.track_get_type(track) == Animation.TYPE_BEZIER \
		and str(walk.track_get_path(track)) == "Skeleton/RayFloor:target_position:y" \
		and walk.track_get_key_count(track) == 2 and expected.times.size() == 2
	if valid:
		var ray := scene.get_node("Enemy/Skeleton/RayFloor") as RayCast3D
		# The first key holds the node's value. The second was dragged up and its in handle moved.
		valid = is_equal_approx(walk.bezier_track_get_key_value(track, 0), ray.target_position.y) \
			and not is_equal_approx(walk.bezier_track_get_key_value(track, 1), ray.target_position.y)
		for key in 2:
			var fields: Array = expected.keys[key]
			valid = valid and absf(walk.track_get_key_time(track, key) - float(expected.times[key])) < 1e-4 \
				and absf(walk.bezier_track_get_key_value(track, key) - float(fields[0])) < 1e-4 \
				and walk.bezier_track_get_key_in_handle(track, key).distance_to(Vector2(fields[1], fields[2])) < 1e-4 \
				and walk.bezier_track_get_key_out_handle(track, key).distance_to(Vector2(fields[3], fields[4])) < 1e-4
		# The key is mirrored: its out handle followed the dragged in handle.
		valid = valid and not walk.bezier_track_get_key_in_handle(track, 1).is_equal_approx(Vector2(-0.25, 0.0)) \
			and walk.bezier_track_get_key_out_handle(track, 1).is_equal_approx(-walk.bezier_track_get_key_in_handle(track, 1)) \
			and (walk.get("tracks/%d/keys" % track) as Dictionary).handle_modes == PackedInt32Array([0, 3])
	scene.free()
	if valid:
		print("GODOT CURVES REOPEN PASS times %s, keys %s on track %d" % [expected.times, expected.keys, track])
	else:
		print("GODOT CURVES REOPEN FAIL track %d, expected %s" % [track, expected])
	quit(0 if valid else 1)
