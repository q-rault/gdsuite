extends SceneTree
## Sample the saved scene in standalone Godot, with no preview bridge.

func _initialize() -> void:
	call_deferred("_sample")

func _sample() -> void:
	var scene := (load("res://shader/demo.tscn") as PackedScene).instantiate()
	var camera := Camera3D.new()
	camera.position.z = 3.0
	scene.add_child(camera)
	# Draw independently of the standalone window's visibility and scheduling.
	root.mode = Window.MODE_MINIMIZED
	var view := SubViewport.new()
	view.own_world_3d = true
	view.size = Vector2i(256, 256)
	view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	root.add_child(view)
	view.add_child(scene)
	camera.make_current()
	await process_frame
	RenderingServer.force_draw(false)
	var image := view.get_texture().get_image()
	var rgb := PackedStringArray()
	for height: float in [0.46, 0.5]:
		var pixel := image.get_pixel(int(image.get_width() * 0.5), int(image.get_height() * height))
		rgb.append("%d %d %d" % [roundi(pixel.r * 255), roundi(pixel.g * 255), roundi(pixel.b * 255)])
	print("GAME PIXEL %s %s" % [RenderingServer.get_current_rendering_method(), " / ".join(rgb)])
	quit()
