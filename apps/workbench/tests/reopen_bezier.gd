extends SceneTree
## Reopens the saved enemy and checks the Bézier curve added to walk.

func _initialize() -> void:
	var track := int(JSON.parse_string(FileAccess.get_file_as_string(OS.get_cmdline_user_args()[0])))
	var scene := (ResourceLoader.load("res://enemy/enemy.tscn") as PackedScene).instantiate()
	var player := scene.get_node_or_null("Enemy/AnimationPlayer") as AnimationPlayer
	var walk := player.get_animation("walk") if player else null
	var valid := walk != null and track == walk.get_track_count() - 1 \
		and walk.track_get_type(track) == Animation.TYPE_BEZIER \
		and str(walk.track_get_path(track)) == "Skeleton/RayFloor:target_position:y" \
		and walk.track_get_key_count(track) == 1
	if valid:
		var ray := scene.get_node("Enemy/Skeleton/RayFloor") as RayCast3D
		valid = is_equal_approx(walk.bezier_track_get_key_value(track, 0), ray.target_position.y) \
			and walk.bezier_track_get_key_out_handle(track, 0).is_equal_approx(Vector2(0.5, 0.2)) \
			and walk.bezier_track_get_key_in_handle(track, 0).is_equal_approx(Vector2(-0.5, -0.2)) \
			and (walk.get("tracks/%d/keys" % track) as Dictionary).handle_modes == PackedInt32Array([3])
	scene.free()
	if valid:
		print("GODOT BEZIER REOPEN PASS mirrored handles on track %d" % track)
	else:
		print("GODOT BEZIER REOPEN FAIL track %d" % track)
	quit(0 if valid else 1)
