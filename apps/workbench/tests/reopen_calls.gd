extends SceneTree
## Plays the animation of the `calls` test in Godot: the method is called with
## its arguments, and the sounds play. Then saves the scene again to compare.

func _initialize() -> void:
	var folder := OS.get_cmdline_user_args()[0]
	var file := load("res://calls/level.tscn") as PackedScene
	var saved := file.instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var packed := PackedScene.new()
	packed.pack(saved)
	ResourceSaver.save(packed, folder + "/level.tscn")
	saved.free()
	var level := file.instantiate()
	root.add_child(level)
	await process_frame
	var player := level.get_node("Anim") as AnimationPlayer
	player.callback_mode_process = AnimationMixer.ANIMATION_CALLBACK_MODE_PROCESS_MANUAL
	player.callback_mode_method = AnimationMixer.ANIMATION_CALLBACK_MODE_METHOD_IMMEDIATE
	player.play("intro")
	player.advance(0.4)
	var before: Array = level.get_node("Hero").calls.duplicate()
	player.advance(0.2)
	var voice := level.get_node("Voix") as AudioStreamPlayer
	var valid: bool = before.is_empty() and level.get_node("Hero").calls == [[1.5, "grand saut"]] and voice.playing \
		and player.get_animation("bis").get_track_count() == 4 and not player.get_animation("bis").audio_track_is_use_blend(3)
	print("CALLS GODOT %s %s, voice playing: %s" % ["PASS" if valid else "FAIL", level.get_node("Hero").calls, voice.playing])
	level.free()
	quit(0 if valid else 1)
