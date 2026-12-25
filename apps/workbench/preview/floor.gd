extends RefCounted
## Page Down, as in Godot (`_snap_selected_nodes_to_floor` of its
## node_3d_editor_plugin.cpp): the selection goes down to the first solid thing.

const MAX_HEIGHT := 500.0

## Where the origin of each node goes, for those that have a floor under them.
static func places(roots: Array[Node3D]) -> Dictionary:
	var found := {}
	for root in roots:
		var bottom := _bottom(root)
		var query := PhysicsRayQueryParameters3D.create(bottom + Vector3.UP, bottom + Vector3.UP * (1.0 - MAX_HEIGHT))
		var own: Array[RID] = []
		for body in _with_children(root, "PhysicsBody3D"):
			own.append(body.get_rid())
		query.exclude = own
		var hit := root.get_world_3d().direct_space_state.intersect_ray(query)
		if not hit.is_empty():
			var place := root.global_position
			# The ray answers 0.49999976 for a floor at 0.5: the scene gets the round number.
			place.y = snappedf(place.y + hit.position.y - bottom.y, 0.00001)
			found[root] = place
	return found

## The middle of the underside: of the collision shapes, or of what is drawn, or the origin.
static func _bottom(root: Node3D) -> Vector3:
	var boxes: Array[AABB] = []
	for shape in _with_children(root, "CollisionShape3D"):
		if shape.shape:
			boxes.append(shape.global_transform * shape.shape.get_debug_mesh().get_aabb())
	if boxes.is_empty():
		for drawn in _with_children(root, "VisualInstance3D"):
			boxes.append(drawn.global_transform * drawn.get_aabb())
	if boxes.is_empty():
		return root.global_position
	var box := boxes[0]
	for other in boxes:
		box = box.merge(other)
	return box.position + box.size * Vector3(0.5, 0.0, 0.5)

static func _with_children(root: Node3D, kind: String) -> Array[Node]:
	var nodes: Array[Node] = root.find_children("*", kind, true, false)
	if root.is_class(kind):
		nodes.append(root)
	return nodes
