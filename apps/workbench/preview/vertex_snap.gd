extends Node2D
## B held over the 3D view, as in Godot (`_vertex_snap_…` of its
## node_3d_editor_viewport.cpp): a yellow mark on the closest vertex of the
## selection, and a green one on the vertex of another node it is dragged onto.

const REACH := 30.0
const HIDDEN_ALPHA := 0.3

enum Mode { OFF, MESHES, COLLISIONS }

var mode := Mode.OFF
## The gesture of the host that drags the vertex, or 0.
var id := 0
var scale_ui := 1.0
var roots: Array[Node3D] = []

var camera: Camera3D
var world: Node3D
var source: Variant = null
var target: Variant = null
var moved := Vector3.ZERO
var plane := Plane()
## The points of each mesh or shape, in its own space, while B is held.
var points := {}

func hold(next: int, scene: Node3D, view: Camera3D, selection: Array[Node3D], point: Vector2) -> void:
	if mode == Mode.OFF:
		points.clear()
	mode = next as Mode
	world = scene
	camera = view
	if id == 0:
		roots = selection
		hover(point)
	queue_redraw()

func release() -> void:
	mode = Mode.OFF
	if id == 0:
		clear()

func clear() -> void:
	id = 0
	source = null
	target = null
	moved = Vector3.ZERO
	roots = []
	if mode == Mode.OFF:
		points.clear()
	queue_redraw()

## Finds the vertex to drag. Without any in the selection, a light for instance,
## it is one of the scene, where the origin of the selection will go.
func hover(point: Vector2) -> void:
	source = null
	if not roots.is_empty():
		source = _closest(point, _held(roots)) if has_vertices() else _closest(point, _others())
	queue_redraw()

func has_vertices() -> bool:
	return not _held(roots).is_empty()

func begin(gesture: int) -> void:
	id = gesture
	moved = Vector3.ZERO
	target = null
	plane = Plane(camera.global_basis.z, source)

## How far the selection goes for the pointer to be there.
func drag(point: Vector2) -> Vector3:
	target = _closest(point, _others())
	var end: Variant = target
	if end == null:
		end = plane.intersects_ray(camera.project_ray_origin(point), camera.project_ray_normal(point))
	if end != null:
		moved = end - source
	queue_redraw()
	return moved

## What has vertices for the mode: the meshes, or the shapes with Shift.
func _sources(from: Node) -> Array[Node3D]:
	var found: Array[Node3D] = []
	var kinds := ["CollisionShape3D"] if mode == Mode.COLLISIONS else ["MeshInstance3D", "CSGShape3D"]
	var nodes: Array[Node] = [from]
	for kind: String in kinds:
		nodes.append_array(from.find_children("*", kind, true, false))
	for node in nodes:
		if kinds.any(func(kind: String) -> bool: return node.is_class(kind)) and node.is_visible_in_tree() and not _points(node).is_empty():
			found.append(node)
	return found

func _held(parents: Array[Node3D]) -> Array[Node3D]:
	var found: Array[Node3D] = []
	for parent in parents:
		found.append_array(_sources(parent))
	return found

func _others() -> Array[Node3D]:
	return _sources(world).filter(func(node: Node3D) -> bool:
		return not roots.any(func(root: Node3D) -> bool: return root == node or root.is_ancestor_of(node)))

func _points(node: Node3D) -> PackedVector3Array:
	var kept: Variant = null
	if node is MeshInstance3D:
		kept = node.mesh
	elif node is CollisionShape3D:
		kept = node.shape
	elif node is CSGShape3D:
		kept = node
	if kept == null:
		return PackedVector3Array()
	if not points.has(kept):
		var all := PackedVector3Array()
		if kept is Shape3D:
			var drawn: ArrayMesh = kept.get_debug_mesh()
			if drawn.get_surface_count() > 0:
				all = drawn.surface_get_arrays(0)[Mesh.ARRAY_VERTEX]
		elif kept is Mesh:
			all = kept.get_faces()
		else:
			var built: Array = kept.get_meshes()
			if built.size() == 2 and built[1]:
				all = (built[0] as Transform3D) * (built[1] as Mesh).get_faces()
		# The triangles share their corners.
		var seen := {}
		for corner in all:
			seen[corner] = true
		points[kept] = PackedVector3Array(seen.keys())
	return points[kept]

func _closest(point: Vector2, nodes: Array[Node3D]) -> Variant:
	var nearest := REACH * scale_ui
	var found: Variant = null
	for node in nodes:
		for corner in node.global_transform * _points(node):
			if camera.is_position_behind(corner):
				continue
			var gap := camera.unproject_position(corner).distance_to(point)
			if gap < nearest:
				nearest = gap
				found = corner
	return found

## Whether a mesh hides this place.
func _is_hidden(place: Vector3) -> bool:
	var from := camera.project_ray_origin(camera.unproject_position(place))
	var to := from + (place - from) * maxf(0.0, 1.0 - 0.01 / maxf(from.distance_to(place), 0.01))
	for node: MeshInstance3D in world.find_children("*", "MeshInstance3D", true, false):
		if not node.mesh or not node.is_visible_in_tree() or absf(node.global_basis.determinant()) < 0.000001:
			continue
		var inverse := node.global_transform.affine_inverse()
		if node.mesh.get_aabb().intersects_segment(inverse * from, inverse * to) == null:
			continue
		var triangles := node.mesh.generate_triangle_mesh()
		if triangles and not triangles.intersect_segment(inverse * from, inverse * to).is_empty():
			return true
	return false

func _draw() -> void:
	if camera == null or source == null or (mode == Mode.OFF and id == 0):
		return
	_mark(source + moved, Color.YELLOW)
	if target != null:
		_mark(target, Color.GREEN)

func _mark(place: Vector3, color: Color) -> void:
	if camera.is_position_behind(place):
		return
	var alpha := HIDDEN_ALPHA if _is_hidden(place) else 1.0
	var at := camera.unproject_position(place)
	draw_circle(at, 8.0 * scale_ui, Color(0, 0, 0, 0.6 * alpha), true, -1.0, true)
	draw_circle(at, 6.0 * scale_ui, Color(color, alpha), true, -1.0, true)
