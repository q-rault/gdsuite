extends SceneTree

var failed := false

func _initialize() -> void:
	exercise.call_deferred()

func check(ok: bool, message: String) -> void:
	if not ok:
		failed = true
		printerr(message)

func add_mesh(center: Vector3, size: Vector3) -> MeshInstance3D:
	var node := MeshInstance3D.new()
	var shape := BoxMesh.new()
	shape.size = size
	node.mesh = shape
	root.add_child(node)
	node.position = center
	return node

func exercise() -> void:
	var script := load(OS.get_cmdline_user_args()[0]) as Script
	var selection: Node2D = script.new()
	root.add_child(selection)
	var camera := Camera3D.new()
	root.add_child(camera)
	camera.make_current()
	camera.near = 0.25
	camera.far = 12.0
	camera.cull_mask = 1

	var front := add_mesh(Vector3(0, 0, -3), Vector3.ONE * 0.4)
	var occluded := add_mesh(Vector3(0, 0, -6), Vector3.ONE * 0.4)
	var hidden := add_mesh(Vector3(0, 0, -4), Vector3.ONE * 0.4)
	hidden.hide()
	var masked := add_mesh(Vector3(0, 0, -4), Vector3.ONE * 0.4)
	masked.layers = 2
	var behind := add_mesh(Vector3(0, 0, 0.7), Vector3.ONE * 0.4)
	var far := add_mesh(Vector3(0, 0, -18), Vector3.ONE * 0.4)
	var near := add_mesh(Vector3(0.25, 0, -0.2), Vector3(0.12, 0.12, 0.32))
	var meshes: Array[MeshInstance3D] = [front, occluded, hidden, masked, behind, far, near]
	var center := camera.unproject_position(front.position)
	var hits: Array = selection.hits(camera, meshes, Rect2(center - Vector2.ONE * 4, Vector2.ONE * 8))
	check(hits == [front, occluded], "Rectangle should include occluded meshes, exclude hidden/layer-masked meshes and respect the depth range")
	var cut := camera.unproject_position(Vector3(0.25, 0, -0.28))
	hits = selection.hits(camera, meshes, Rect2(cut - Vector2.ONE * 4, Vector2.ONE * 8))
	check(hits == [near], "Mesh crossing the near plane should remain selectable")

	selection.begin(42, Vector2(32, 32), true, 2.0)
	check(not selection.move(Vector2(35, 36), Vector2(100, 100)), "Small movement should remain a click")
	check(selection.move(Vector2(-20, 140), Vector2(100, 100)), "Dragging should start the rectangle")
	check(selection.bounds == Rect2(0, 32, 32, 68), "Rectangle should clamp to the viewport")
	selection.clear()
	check(selection.id == 0 and not selection.dragged and not selection.bounds.has_area(), "Cancellation should remove rectangle")
	if not failed:
		print("BOX GEOMETRY PASS")
	quit(1 if failed else 0)
