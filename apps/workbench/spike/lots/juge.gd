extends SceneTree
## Compares the scene a trial left with the one it started from: `-- 1|2|3A|3B` in a project
## that holds stage/niveau.tscn (left) and stage/depart.tscn (start).

var wrong := PackedStringArray()

func _initialize() -> void:
	var task := OS.get_cmdline_user_args()[0]
	var packed := load("res://stage/niveau.tscn") as PackedScene
	if not packed:
		print("FAIL the scene does not open")
		quit(1)
		return
	var left := packed.instantiate() as Node3D
	var start := (load("res://stage/depart.tscn") as PackedScene).instantiate() as Node3D
	call("_task" + task.left(1), left, start, task)
	print("PASS" if wrong.is_empty() else "FAIL %d: %s" % [wrong.size(), "; ".join(wrong.slice(0, 12))])
	quit()

func _expect(ok: bool, what: String) -> void:
	if not ok:
		wrong.append(what)

## Every node and stored property as at the start, but for `allowed`: "path:property".
func _same(left: Node, start: Node, allowed: Array, gone := [], added := []) -> void:
	for node: Node in [start] + start.find_children("*", "", true, false):
		var path := str(start.get_path_to(node))
		if node != start and node.owner != start or gone.any(func(at: String) -> bool: return path == at or path.begins_with(at + "/")):
			continue
		var twin := left.get_node_or_null(NodePath(path))
		if not twin or twin.get_class() != node.get_class():
			wrong.append("lost " + path)
			continue
		for info in node.get_property_list():
			if int(info.usage) & PROPERTY_USAGE_STORAGE and not "%s:%s" % [path, info.name] in allowed:
				_expect(_alike(node.get(info.name), twin.get(info.name)), "%s:%s" % [path, info.name])
	for node: Node in left.find_children("*", "", true, false):
		var path := str(left.get_path_to(node))
		if node.owner == left and not start.has_node(NodePath(path)) and not added.any(func(at: String) -> bool: return path == at or path.begins_with(at + "/")):
			wrong.append("new " + path)

func _alike(a: Variant, b: Variant) -> bool:
	if a is Resource and b is Resource:
		if a == b:
			return true
		if a.get_class() != b.get_class():
			return false
		if a is Script or a is PackedScene:
			return a.resource_path == b.resource_path
		for info in a.get_property_list():
			if int(info.usage) & PROPERTY_USAGE_STORAGE and not str(info.name).begins_with("resource_") and not _alike(a.get(info.name), b.get(info.name)):
				return false
		return true
	if a is float and b is float or a is Vector3 and b is Vector3 or a is Transform3D and b is Transform3D or a is Color and b is Color:
		return is_equal_approx(a, b) if a is float else a.is_equal_approx(b)
	return typeof(a) == typeof(b) and a == b

func _task1(left: Node, start: Node, _task: String) -> void:
	var allowed := []
	for zone in range(1, 7):
		for lamp in start.get_node("Zone%d/Lampes" % zone).get_children():
			if zone == 3:
				continue
			var path := "Zone%d/Lampes/%s/Lumiere" % [zone, lamp.name]
			var light := left.get_node_or_null(path) as OmniLight3D
			_expect(light and is_equal_approx(light.light_energy, 2.5) and is_equal_approx(light.omni_range, 9) and light.shadow_enabled, path)
			allowed += [path + ":light_energy", path + ":omni_range", path + ":shadow_enabled"]
		var sign := "Zone%d/Panneau/Texte" % zone
		var label := left.get_node_or_null(sign) as Label3D
		_expect(label and label.font_size == 96, sign)
		allowed.append(sign + ":font_size")
	for pillar in start.get_node("Zone6/Piliers").get_children():
		var path := "Zone6/Piliers/%s" % pillar.name
		_expect(left.has_node(path) and not left.get_node(path).visible, path)
		allowed.append(path + ":visible")
	_same(left, start, allowed)

func _world(node: Node, scene: Node) -> Transform3D:
	var pose := Transform3D.IDENTITY
	while node and node != scene:
		if node is Node3D:
			pose = node.transform * pose
		node = node.get_parent()
	return pose

func _task2(left: Node, start: Node, _task: String) -> void:
	var bridge := left.get_node_or_null("Zone4/Passerelle") as Node3D
	if not bridge:
		wrong.append("no Passerelle")
		return
	_expect(bridge.transform.is_equal_approx(Transform3D(Basis.from_euler(Vector3(0, PI / 2, 0)), Vector3(9, 0, 2))), "pose of Passerelle")
	for number in range(1, 6):
		var step := bridge.get_node_or_null("Marche%d" % number) as StaticBody3D
		if not step:
			wrong.append("no Marche%d" % number)
			continue
		_expect(step.transform.is_equal_approx(Transform3D(Basis.IDENTITY, Vector3(2.5, 0.5, 0) * (number - 1))), "pose of Marche%d" % number)
		var shape := step.get_node_or_null("Forme") as MeshInstance3D
		var hit := step.get_node_or_null("Choc") as CollisionShape3D
		_expect(shape and shape.transform.is_equal_approx(Transform3D.IDENTITY) and shape.mesh is BoxMesh and shape.mesh.size.is_equal_approx(Vector3(2, 0.4, 2)), "Forme %d" % number)
		_expect(hit and hit.transform.is_equal_approx(Transform3D.IDENTITY) and hit.shape is BoxShape3D and hit.shape.size.is_equal_approx(Vector3(2, 0.4, 2)), "Choc %d" % number)
		var coin := step.get_node_or_null("Piece") as Node3D
		_expect(coin and coin.scene_file_path == "res://coin/coin.tscn" and coin.transform.is_equal_approx(Transform3D(Basis.IDENTITY, Vector3(0, 1, 0))), "Piece %d" % number)
	var light := bridge.get_node_or_null("Lumiere") as OmniLight3D
	_expect(light and light.position.is_equal_approx(Vector3(5, 4, 0)) and is_equal_approx(light.omni_range, 12) and light.light_color.is_equal_approx(Color(1, 0.8, 0.6)), "Lumiere")
	_expect(bridge.get_child_count() == 7, "children of Passerelle")
	var sign := bridge.get_node_or_null("Panneau") as Node3D
	var before := _world(start.get_node("Zone2/Panneau"), start)
	var after := _world(sign, left) if sign else Transform3D()
	_expect(sign and after.origin.distance_to(before.origin) < 0.005 and after.basis.is_equal_approx(before.basis) or sign and after.basis.x.distance_to(before.basis.x) < 0.005 and after.origin.distance_to(before.origin) < 0.005, "place of Panneau")
	_expect(sign and sign.has_node("Planche") and sign.has_node("Texte") and sign.get_node("Texte").text == "La mine" and sign.get_node("Texte").font_size == 56, "content of Panneau")
	_same(left, start, [], ["Zone2/Panneau"], ["Zone4/Passerelle"])

func _task3(left: Node, start: Node, task: String) -> void:
	var path := "Zone5/Caisses/Caisse4" if task == "3A" else "Zone2/Panneau/Texte"
	var node := left.get_node_or_null(path) as Node3D
	if node:
		var old: Transform3D = start.get_node(path).transform
		_expect(node.basis.is_equal_approx(old.basis), "turn of " + path)
		if task == "3A":
			_expect(absf(node.position.y - 1.7) < 0.03 and absf(node.position.x - old.origin.x) < 0.01 and absf(node.position.z - old.origin.z) < 0.01, "place of %s %s" % [path, node.position])
		else:
			_expect(node.position.z > 0.0605 and node.position.z < 0.16 and absf(node.position.x) < 0.01 and absf(node.position.y) < 0.01, "place of %s %s" % [path, node.position])
	_same(left, start, [path + ":transform"])
