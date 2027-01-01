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
		elif not fact.has("error") and index + 1 < steps.size() and not _do(steps[index], fact, index) is bool:
			fact = {"error": "Godot n’a pas pu faire cette action. Le détail est dans la Sortie."}
		if fact.has("error"):
			reply.failed = index
			reply.error = fact.error
			break
		reply.facts.append(fact)
	while not undo.is_empty():
		undo.pop_back().call()
	engine.tried.clear()
	engine.edited = {}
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
		"resource":
			return _give(step)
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
func _do(step: Dictionary, fact: Dictionary, index: int) -> Variant:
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
		"resource":
			if step.has("new"):
				# The host gives it its id, and knows it by its step until then.
				engine.tried[engine.edited.value] = "@%d" % index
			return _keep_resource(engine.edited)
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

## What a resource slot takes: a new one (`new`, its class), one of the project (`file`), or nothing.
## Says where the scene writes it, and what Godot writes of a file.
func _give(step: Dictionary) -> Dictionary:
	var node := _node(step.node)
	if not node or not engine._properties_editable(node):
		return {"error": "Ce nœud vient d’une autre scène : ouvrez-la pour le modifier."}
	var property: String = step.property
	var target: Dictionary = engine._resolve(node, property, true)
	if target.is_empty():
		return {"error": "%s ne mène à aucune ressource modifiable : l’emplacement d’avant est vide, ou sa ressource vient d’ailleurs." % property}
	var object: Object = target.object
	var name: String = target.property
	var info: Dictionary = engine._property_info(object, name)
	var of_script := object == node and info.is_empty()
	if of_script:
		info = engine._script_property_info(node, name)
	if info.is_empty() or int(info.usage) & PROPERTY_USAGE_STORAGE == 0:
		return {"error": "%s n’a pas de propriété %s à enregistrer." % [object.get_class(), name]}
	if int(info.type) != TYPE_OBJECT or int(info.hint) != PROPERTY_HINT_RESOURCE_TYPE:
		return {"error": "%s n’est pas un emplacement de ressource." % property}
	var attaches := object == node and name == "script"
	if attaches and engine._detached_script(node) and not engine._instance_base(node):
		return {"error": "Ce nœud a déjà un script : détachez-le d’abord."}
	var old: Variant = engine._scene_value(object, name)
	var default: Variant = engine._script_default(node, name) if of_script else engine._property_default(object, name)
	var wanted := str(info.hint_string)
	var takes := ", ".join(Array(wanted.split(",")).filter(func(one: String) -> bool:
		return not one.begins_with("-") and not Array(wanted.split(",")).any(func(other: String) -> bool: return other != one and ClassDB.is_parent_class(one, other))))
	var resource: Resource = null
	var fact := {"path": step.node, "property": name, "resource": target.resource, "holder": target.file, "was": _named(old),
		"stored": (old != null or default != null) and not engine._same_value(old, default)}
	if step.has("new"):
		var type: String = step.new
		if not ClassDB.class_exists(type) or not ClassDB.is_parent_class(type, "Resource"):
			return {"error": "Godot n’a pas de classe de ressource « %s »." % type}
		if not type in engine._resource_choices(info):
			if _fits(wanted, func(base: String) -> bool: return ClassDB.is_parent_class(type, base)):
				return {"error": "« %s » ne se crée pas vide : prenez une classe qui l’étend, ou un fichier du projet." % type}
			return {"error": "« %s » ne va pas dans %s, qui prend %s." % [type, property, takes]}
		resource = ClassDB.instantiate(type)
		# The scene writes the same lines: a new material of 2D particles falls down, and stays flat.
		if type == "ParticleProcessMaterial" and object is GPUParticles2D:
			resource.particle_flag_disable_z = true
			resource.gravity = Vector3(0, 98, 0)
	elif step.has("file"):
		var file: String = step.file
		if not file.begins_with("res://") or file != file.simplify_path() or not ResourceLoader.exists(file):
			return {"error": "Le projet n’a pas de ressource %s." % file}
		# A file cannot hold itself.
		if file == target.file:
			return {"error": "Un fichier ne peut pas se contenir lui-même."}
		resource = ResourceLoader.load(file)
		if not resource:
			return {"error": "Godot ne peut pas lire %s. Le détail est dans la Sortie." % file}
		if not _fits(wanted, resource.is_class):
			return {"error": "%s est un %s : il ne va pas dans %s, qui prend %s." % [file, resource.get_class(), property, takes]}
		if attaches and not resource.get_instance_base_type().is_empty() and not node.is_class(resource.get_instance_base_type()):
			return {"error": "%s étend %s : il ne va pas sur un %s." % [file, resource.get_instance_base_type(), node.get_class()]}
		# The instanced scene gives this file already: the line goes.
		if not engine._same_value(resource, default):
			var uid := ResourceLoader.get_resource_uid(file)
			fact.merge({"file": file, "type": engine._external_type(resource), "uid": ResourceUID.id_to_text(uid) if uid != ResourceUID.INVALID_ID else ""})
			if fact.type.is_empty():
				return {"error": "Godot n’enregistre pas %s comme ressource externe." % file}
	elif default != null:
		return {"error": "%s ne peut pas rester vide : la scène instanciée, ou Godot, lui donne une ressource." % property}
	fact.order = engine._stored_order(object, name, resource)
	engine.edited = {"object": object, "name": name, "value": resource, "script": of_script, "attaches": attaches}
	return fact

## Whether a hint such as Texture2D,-AtlasTexture takes what is of these classes.
func _fits(hint: String, is_of: Callable) -> bool:
	var bases := Array(hint.split(","))
	return bases.any(func(base: String) -> bool: return not base.begins_with("-") and is_of.call(base)) \
		and not bases.any(func(base: String) -> bool: return base.begins_with("-") and is_of.call(base.substr(1)))

func _named(value: Variant) -> String:
	var resource := value as Resource
	if not resource:
		return ""
	return resource.get_class() if resource.resource_path.is_empty() or "::" in resource.resource_path else resource.resource_path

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
			if from is MeshInstance3D and engine.painted.has(from):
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

## Puts a resource in its slot. Godot then forgets what went with the one that leaves, such as
## the materials of the surfaces of a mesh: all comes back with it.
func _keep_resource(edited: Dictionary) -> Variant:
	var object: Object = edited.object
	if edited.attaches:
		# As `_detach_scripts` leaves it. The script itself never runs here.
		var values := {}
		for info: Dictionary in edited.value.get_script_property_list() if edited.value else []:
			if engine._script_variable(info):
				values[str(info.name)] = edited.value.get_property_default_value(info.name)
		for meta: Array in [[&"__workbench_script", edited.value], [&"__workbench_script_values", values]]:
			undo.append(object.set_meta.bind(meta[0], object.get_meta(meta[0], null)))
			object.set_meta(meta[0], meta[1])
	elif edited.script:
		_keep_edit(edited)
	elif edited.name == "material_overlay" and object is MeshInstance3D and engine.painted.has(object):
		# The selection is drawn with it: see `_scene_value`.
		undo.append(_paint.bind(object, engine.painted[object]))
		_paint(object, edited.value)
	else:
		var saved := {edited.name: object.get(edited.name)}
		for info in object.get_property_list():
			if int(info.usage) & PROPERTY_USAGE_STORAGE and info.name != "script":
				saved[str(info.name)] = object.get(info.name)
		undo.append(_restore.bind(object, saved))
		object.set(edited.name, edited.value)
	return true

func _paint(mesh: MeshInstance3D, overlay: Material) -> void:
	engine.painted[mesh] = overlay

func _restore(object: Object, saved: Dictionary) -> void:
	for name: String in saved:
		var now: Variant = object.get(name)
		if typeof(now) != typeof(saved[name]) or now != saved[name]:
			object.set(name, saved[name])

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
