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
	if steps.size() > 1 or steps[0].op == "reparent":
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
		_:
			return {}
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
	return true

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
