extends RefCounted
## What only Godot knows of a list of actions: the lines a property writes, and the pose that
## keeps a node where it is under another parent. Each action is done on the scene shown, so that
## the next one sees it, and all is taken back before the next frame: the scene did not change.

var engine: Node
## What takes back each thing done, in the order they were done.
var undo: Array[Callable] = []

func _init(owner: Node) -> void:
	engine = owner

## `steps` come from `Step` in actions/resolve.rs, with the names already chosen. Answers one
## fact for each, or the step that Godot refuses.
func answer(payload: Dictionary) -> void:
	var steps: Array = payload.steps
	var reply := {"kind": "actions", "request": int(payload.request), "facts": []}
	if steps.size() > 1 or steps[0].op in ["reparent", "transform"]:
		engine._reset_animation()
	engine.live_value.pause()
	for index in steps.size():
		var fact: Variant = _fact(steps[index])
		if not fact is Dictionary:
			fact = {"error": "Godot n’a pas pu faire cette action. Le détail est dans la Sortie."}
		# Nothing looks at the scene after the last step.
		elif not fact.has("error") and index + 1 < steps.size() and not _do(steps[index], fact) is bool:
			fact = {"error": "Godot n’a pas pu faire cette action. Le détail est dans la Sortie."}
		if fact.has("error"):
			reply.failed = index
			reply.error = fact.error
			break
		reply.facts.append(fact)
	while not undo.is_empty():
		undo.pop_back().call()
	engine.live_value.resume()
	engine._report(reply)

func _node(path: String) -> Node:
	return engine.world.get_node_or_null(NodePath(path))

func _fact(step: Dictionary) -> Variant:
	var handler: Callable
	match str(step.op):
		"reparent":
			handler = engine._reparent
		"set":
			handler = engine._compute_property_edit
		"transform":
			return _place(step)
		_:
			return {}
	return _said(handler, step)

func _said(handler: Callable, step: Dictionary) -> Variant:
	# The handler reports to the host: this keeps what it says.
	engine.captured = []
	engine.edited = {}
	handler.call(step)
	var said: Array = engine.captured
	engine.captured = null
	return said[0] if said.size() == 1 else null

## Does one step on the scene shown. True once it is done: an error in a script gives null.
func _do(step: Dictionary, fact: Dictionary) -> Variant:
	match str(step.op):
		"create":
			var node: Node = ClassDB.instantiate(step["class"])
			if not str(step.script).is_empty():
				node.set_script(load(step.script))
			engine._detach_scripts(node)
			_node(step.parent).add_child(node)
			node.name = step.name
			node.owner = engine.world
			undo.append(engine._free_scene.bind(node))
		"rename":
			var node := _node(step.node)
			undo.append(node.set_name.bind(node.name))
			node.name = step.name
		"reparent":
			var node := _node(step.node) as Node3D
			var from := node.get_parent()
			undo.append(_put_back.bind(node, from, node.get_index(), node.name, node.transform))
			node.reparent(_node(step.parent), false)
			node.name = step.name
			node.transform = engine._transform_from_pose(fact.after)
		"set":
			_keep_edit(engine.edited)
		"duplicate":
			_duplicate(step.nodes, step.names)
		"delete":
			for path: String in step.nodes:
				_take_away(_node(path))
	# `_place` has placed the node already.
	return true

## Places a node, one component after the other, and says for each what the scene writes.
func _place(step: Dictionary) -> Dictionary:
	var node := _node(step.node)
	if not node or not engine._properties_editable(node):
		return {"error": "Ce nœud vient d’une autre scène : ouvrez-la pour le placer."}
	if node is Control and node.get_parent() is Container:
		return {"error": "Ce nœud est dans un conteneur, qui le place lui-même."}
	var parts := []
	for part: Dictionary in step.parts:
		var fact: Variant = _place_spatial(node, part) if node is Node3D else _place_canvas(node, part)
		if not fact is Dictionary:
			fact = {"error": "Godot n’a pas pu placer ce nœud. Le détail est dans la Sortie."}
		if fact.has("error"):
			return fact
		parts.append(fact)
	return {"parts": parts}

func _place_spatial(node: Node3D, part: Dictionary) -> Dictionary:
	var before := node.transform
	var pose: Dictionary = engine._pose(node)
	var value: Vector3 = engine._vector(part.value)
	if not value.is_finite():
		return {"error": "La transformation dépasse les limites numériques de Godot."}
	if part.component != "position" and not engine._orthogonal_basis(before.basis):
		return {"error": "Rotation et échelle indisponibles pour une base cisaillée ou singulière."}
	if part.component == "scale" and not engine._valid_scale(value):
		return {"error": "Les trois axes de l’échelle doivent être non nuls et de même signe."}
	undo.append(engine._set_pose.bind(node, before, pose.rotation, pose.scale))
	match str(part.component):
		"position":
			node.position = value
		"rotation":
			node.rotation_degrees = value
		"scale":
			node.scale = value
	if not node.transform.is_finite() or (part.component != "position" and not engine._orthogonal_basis(node.basis)):
		return {"error": "Cette transformation ne peut pas être représentée par Godot."}
	var fact := {"before": pose, "after": engine._pose(node)}
	if engine._is_inherited(node) or engine._editable_child(node):
		var line: Variant = engine._inherited_transform(node, before)
		if line == null:
			return {"error": "Godot n’a pas donné la surcharge de transformation."}
		fact.lines = [line.merged({"property": "transform"})]
	return fact

func _place_canvas(node: Node, part: Dictionary) -> Dictionary:
	# A scene keeps the place of a Control in its offsets.
	if node is Control and part.component == "position":
		var place := Vector2(part.value[0], part.value[1])
		if not place.is_finite():
			return {"error": "La transformation dépasse les limites numériques de Godot."}
		var before := {}
		for name: String in engine.CanvasPreview.OFFSETS:
			before[name] = node.get(name)
			undo.append(node.set.bind(name, before[name]))
		node.position = place
		var lines := []
		for name: String in before:
			var value: float = node.get(name)
			var default: Variant = engine._property_default(node, name)
			if not engine._same_value(value, before[name]):
				lines.append({"property": name, "before": null if engine._same_value(before[name], default) else var_to_str(before[name]),
					"after": null if engine._same_value(value, default) else var_to_str(value), "order": engine._stored_order(node, name, value)})
		return {"lines": lines}
	var said: Variant = _said(engine._compute_property_edit, {"node": str(engine.world.get_path_to(node)), "property": part.component, "value": part.value})
	if not said is Dictionary or said.has("error"):
		return said
	_keep_edit(engine.edited)
	return {"lines": [said]}

## Copies nodes after the last one of each parent, as the scene will have them.
func _duplicate(paths: Array, names: Array) -> void:
	var originals := paths.map(_node)
	var last := {}
	for node: Node in originals:
		last[node.get_parent()] = node
	for index in originals.size():
		var node: Node = originals[index]
		var parent := node.get_parent()
		# Without what an instance would bring again: scripts, and players that play.
		var copy := node.duplicate(Node.DUPLICATE_GROUPS)
		undo.append(engine._free_scene.bind(copy))
		var copies := {}
		_pair(node, copy, copies)
		for from: Node in copies:
			for meta in from.get_meta_list():
				copies[from].set_meta(meta, _in_copy(from.get_meta(meta), copies))
			if engine.painted.has(from):
				copies[from].material_overlay = engine.painted[from]
		parent.add_child(copy)
		copy.name = names[index]
		parent.move_child(copy, last[parent].get_index() + 1)
		last[parent] = copy
		for from: Node in copies:
			copies[from].owner = copies.get(from.owner, from.owner)

func _pair(from: Node, to: Node, copies: Dictionary) -> void:
	copies[from] = to
	for index in from.get_child_count():
		_pair(from.get_child(index), to.get_child(index), copies)

## The exported variables of a script name nodes: in the copy, they name its own.
func _in_copy(value: Variant, copies: Dictionary) -> Variant:
	if value is Dictionary or value is Array:
		value = value.duplicate()
		for key: Variant in (value if value is Dictionary else range(value.size())):
			value[key] = _in_copy(value[key], copies)
	elif value is Node:
		return copies.get(value, value)
	return value

func _take_away(node: Node) -> void:
	var parent := node.get_parent()
	var owners := []
	for one: Node in [node] + node.find_children("*", "", true, false):
		if one.owner:
			owners.append([one, one.owner])
	undo.append(_bring_back.bind(node, parent, node.get_index(), owners))
	parent.remove_child(node)

func _bring_back(node: Node, parent: Node, place: int, owners: Array) -> void:
	parent.add_child(node)
	parent.move_child(node, place)
	for one: Array in owners:
		one[0].owner = one[1]

func _put_back(node: Node3D, from: Node, place: int, name: StringName, pose: Transform3D) -> void:
	node.reparent(from, false)
	from.move_child(node, place)
	node.name = name
	node.transform = pose

## The value that `_compute_property_edit` tried, then took back.
func _keep_edit(edited: Dictionary) -> void:
	var object: Object = edited.object
	if edited.has("copy"):
		for info in object.get_property_list():
			var name := str(info.name)
			if int(info.usage) & PROPERTY_USAGE_STORAGE and not name.begins_with("resource_"):
				undo.append(object.set.bind(name, object.get(name)))
				object.set(name, edited.copy.get(name))
	elif edited.script:
		var values: Dictionary = object.get_meta(&"__workbench_script_values", {})
		undo.append(object.set_meta.bind(&"__workbench_script_values", values))
		object.set_meta(&"__workbench_script_values", values.merged({edited.name: edited.value}, true))
	else:
		undo.append(object.set.bind(edited.name, object.get(edited.name)))
		object.set(edited.name, edited.value)
