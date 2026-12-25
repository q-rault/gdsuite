extends SceneTree

var failed := false

func _initialize() -> void:
	exercise.call_deferred()

func check(ok: bool, message: String) -> void:
	if not ok:
		failed = true
		printerr(message)

func exercise() -> void:
	var script := load(OS.get_cmdline_user_args()[0]) as Script
	var group: RefCounted = script.new()
	var parent := Node3D.new()
	root.add_child(parent)
	parent.transform = Transform3D(Basis.from_euler(Vector3(0.3, 0.4, 0.2)).scaled_local(Vector3(2, 0.7, 1.4)), Vector3(1, 2, 3))
	var child := Node3D.new()
	parent.add_child(child)
	child.position = Vector3(1, 0, 0)
	var top_level_child := Node3D.new()
	top_level_child.top_level = true
	parent.add_child(top_level_child)
	top_level_child.position = Vector3(-2, 0, 1)
	var outside := Node3D.new()
	root.add_child(outside)
	outside.basis = Basis.from_euler(Vector3(0.1, 0.6, 0.2)).scaled_local(Vector3(0.75, 2, 3))
	var sibling := Node3D.new()
	outside.add_child(sibling)
	sibling.position = Vector3(0, 3, 0)
	var proxy := Node3D.new()
	root.add_child(proxy)
	var selection: Array[Node3D] = [child, parent, top_level_child, sibling]
	var original_globals: Array[Transform3D] = []
	var original_locals: Array[Transform3D] = []
	for node in selection:
		original_globals.append(node.global_transform)
		original_locals.append(node.transform)

	check(group.configure(selection, proxy, false), "Local group could not be configured")
	check(group.roots == [parent, top_level_child, sibling], "Inherited child must follow its selected parent once")
	check(group.begin(proxy), "Could not capture group")
	var anchor := proxy.transform
	var operation := Basis.from_euler(Vector3(0.4, 0.5, 0.1)).scaled(Vector3(1.7, 0.85, 1.2))
	proxy.transform = Transform3D(operation * anchor.basis, anchor.origin + Vector3(1, 2, -3))
	group.update(proxy)
	for i in selection.size():
		var before := original_globals[i]
		var expected := Transform3D(operation * before.basis, proxy.position + operation * (before.origin - anchor.origin))
		check(selection[i].global_transform.is_equal_approx(expected), "Wrong world transform for selection member %d" % i)
	check(child.transform == original_locals[0], "Inherited child's local transform changed")

	group.cancel()
	for i in selection.size():
		check(selection[i].transform == original_locals[i], "Cancellation did not restore member %d exactly" % i)
	check(group.configure(selection, proxy, true), "Global group could not be configured")
	check(proxy.basis == Basis.IDENTITY, "Global group axes do not match the world")
	check(group.begin(proxy), "Could not capture global group")
	var offset := Vector3(0, -0.5, 1)
	proxy.position += offset
	group.update(proxy)
	for i in selection.size():
		var expected := original_globals[i].translated(offset)
		check(selection[i].global_transform.is_equal_approx(expected), "Wrong global translation for member %d" % i)
	group.cancel()
	if not failed:
		print("GROUP HIERARCHY PASS")
	quit(1 if failed else 0)
