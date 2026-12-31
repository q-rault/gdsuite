extends SceneTree
## Opens the scene that a task left, and says what is not as asked: `-- 1`, `2` or `3`.

var wrong := PackedStringArray()

func _initialize() -> void:
	var packed := ResourceLoader.load("res://stage/stage.tscn") as PackedScene
	if not packed:
		print("TASK FAIL the scene does not open")
		quit(1)
		return
	var scene := packed.instantiate() as Node3D
	match OS.get_cmdline_user_args()[0]:
		"1": _several(scene)
		"2": _built(scene)
		"3": _repaired(scene)
	print("TASK PASS" if wrong.is_empty() else "TASK FAIL " + ", ".join(wrong))
	quit(0 if wrong.is_empty() else 1)

func _expect(ok: bool, what: String) -> void:
	if not ok:
		wrong.append(what)

func _several(scene: Node3D) -> void:
	for number in range(1, 8):
		_expect(is_equal_approx(scene.get_node("Reflection%d" % number).max_distance, 40), "probe %d" % number)
	_expect(is_equal_approx(scene.get_node("DirectionalLight3D").shadow_blur, 1), "blur")
	_expect(scene.get_node("Label3D").font_size == 64, "font")
	_expect(not scene.get_node("ExtraFloor2").visible, "floor")
	_expect(scene.get_node("ExtraFloor1").visible and scene.get_child_count() == 13, "the rest")

func _built(scene: Node3D) -> void:
	var bridge := scene.get_node_or_null("Passerelle") as Node3D
	if not bridge:
		wrong.append("no Passerelle")
		return
	_expect(bridge.position.is_equal_approx(Vector3(15, 0, 10)), "place of Passerelle")
	for number in 3:
		var step := bridge.get_node_or_null("Marche%d" % (number + 1)) as StaticBody3D
		if not step:
			wrong.append("no Marche%d" % (number + 1))
			continue
		_expect(step.position.is_equal_approx(Vector3(2.5, 0.5, 0) * number), "place of Marche%d" % (number + 1))
		var shape := step.get_node_or_null("Forme") as MeshInstance3D
		var hit := step.get_node_or_null("Choc") as CollisionShape3D
		_expect(shape != null and shape.mesh is BoxMesh and shape.mesh.size.is_equal_approx(Vector3(2, 0.5, 2)), "Forme %d" % (number + 1))
		_expect(hit != null and hit.shape is BoxShape3D and hit.shape.size.is_equal_approx(Vector3(2, 0.5, 2)), "Choc %d" % (number + 1))
	var label := bridge.get_node_or_null("Label3D") as Label3D
	_expect(label != null and (bridge.transform * label.transform).origin.is_equal_approx(Vector3(17.2106, 6, -1.99773)), "Label3D")
	_expect(not scene.has_node("Label3D") and scene.get_child_count() == 13, "the rest")

func _repaired(scene: Node3D) -> void:
	var floors := {"ExtraFloor1": Vector3(19, -3, 17), "ExtraFloor2": Vector3(21, -3, 17), "Label3D": Vector3(17.2106, 6, -1.99773)}
	for name: String in floors:
		var node := scene.get_node(name) as Node3D
		_expect(node.visible and node.transform.is_equal_approx(Transform3D(Basis.IDENTITY, floors[name])), name)
	var label := scene.get_node("Label3D") as Label3D
	_expect(is_equal_approx(label.pixel_size, 0.01), "pixel_size")
	_expect(label.modulate.v > 0.5, "modulate")
