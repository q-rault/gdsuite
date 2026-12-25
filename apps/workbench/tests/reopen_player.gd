extends SceneTree
## Reopens the saved stage and checks the player created with its first animation.

func _initialize() -> void:
	var scene := (ResourceLoader.load("res://stage/stage.tscn") as PackedScene).instantiate()
	var player := scene.get_node_or_null("AnimationPlayer") as AnimationPlayer
	var libraries := player.get_animation_library_list() if player else []
	var valid := player != null and libraries == [&""] \
		and player.get_animation_list() == PackedStringArray(["apparition"]) \
		and is_equal_approx(player.get_animation("apparition").length, 1.0)
	scene.free()
	if valid:
		print("GODOT PLAYER REOPEN PASS default library with apparition")
	else:
		print("GODOT PLAYER REOPEN FAIL libraries %s" % [libraries])
	quit(0 if valid else 1)
