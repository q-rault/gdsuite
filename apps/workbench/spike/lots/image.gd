extends SceneTree
## image.gd -- SCENE OUT.png NODE [DX,DY,DZ [DISTANCE]]: a picture of NODE, seen from that side of it.
func _initialize() -> void:
	var words := OS.get_cmdline_user_args()
	root.size = Vector2i(1280, 800)
	var scene := (load(words[0]) as PackedScene).instantiate()
	root.add_child(scene)
	await process_frame
	var node := scene.get_node_or_null(NodePath(words[2])) as Node3D
	if not node:
		printerr("no 3D node ", words[2])
		quit(1)
		return
	var bounds := AABB(node.global_position, Vector3.ZERO)
	for shape: Node in [node] + node.find_children("*", "VisualInstance3D", true, false):
		if shape is GeometryInstance3D:
			bounds = bounds.merge(shape.global_transform * shape.get_aabb())
	var from := Vector3(1, 0.8, 1)
	if words.size() > 3:
		var part := words[3].split_floats(",")
		from = Vector3(part[0], part[1], part[2])
	var far := float(words[4]) if words.size() > 4 else maxf(bounds.size.length(), 1.0) * 0.9
	var camera := Camera3D.new()
	root.add_child(camera)
	var up := Vector3.UP if absf(from.normalized().y) < 0.99 else Vector3.FORWARD
	camera.look_at_from_position(bounds.get_center() + from.normalized() * far, bounds.get_center(), up)
	camera.make_current()
	for frame in 12:
		await process_frame
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_png(words[1])
	print("saved ", words[1])
	quit()
