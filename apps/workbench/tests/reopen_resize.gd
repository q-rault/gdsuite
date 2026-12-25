extends SceneTree
## Reopens the scene of the `resize` test in Godot, checks the sprite whose
## region changed, and saves it again to compare the file.

func _initialize() -> void:
	var scene := _open("res://resize/room.tscn", OS.get_cmdline_user_args()[0] + "/room.tscn")
	if not scene:
		print("RESIZE GODOT FAIL the scene does not open")
		quit(1)
		return
	var strip := scene.get_node("Strip") as Sprite2D
	# The right side never moved, and the top neither.
	var area := strip.get_transform() * strip.get_rect()
	var valid := strip.region_rect == Rect2(0, 0, 32, 32) and area.is_equal_approx(Rect2(276, 204, 32, 48)) and (scene.get_node("Hero") as Sprite2D).scale == Vector2(2, 2)
	print("RESIZE GODOT %s %s" % ["PASS" if valid else "FAIL", area])
	scene.free()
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
