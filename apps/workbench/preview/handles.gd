extends Node2D
## The handles of the selected node over the view: the sides of a shape or a volume,
## the points of a path or a polygon, the end of a ray. They follow Godot's editor
## (`gizmo_3d_helper.cpp`, `collision_shape_2d_editor_plugin.cpp`,
## `abstract_polygon_2d_editor.cpp`, `path_3d_editor_plugin.cpp`).
## A drag changes the live values; the scene file changes at the release.

const COMMAND := 1
const SHIFT := 2
const ALT := 4

const REACH := 9.0
const LEAST := 0.001
const FAR := 4096.0
## The segments a wire may have: a trimesh of a whole level would stall the view.
const WIRE_LIMIT := 6000
const PIECES := 16

const FILL := Color("ff6b57")
const HOVER := Color("ffd23f")
const WIRE := Color(0.35, 0.8, 0.95, 0.75)

## Godot's order of the eight handles of a rectangle.
const RECT: Array[Vector2] = [Vector2(1, 0), Vector2(1, 1), Vector2(0, 1), Vector2(-1, 1), Vector2(-1, 0), Vector2(-1, -1), Vector2(0, -1), Vector2(1, -1)]
const BOXES := ["CSGBox3D", "Decal", "FogVolume", "GPUParticlesAttractorBox3D", "GPUParticlesCollisionBox3D",
	"GPUParticlesCollisionHeightField3D", "GPUParticlesCollisionSDF3D", "ReflectionProbe", "VoxelGI"]
const BALLS := ["CSGSphere3D", "GPUParticlesAttractorSphere3D", "GPUParticlesCollisionSphere3D"]

var scale_ui := 1.0
var camera: Camera3D
## The 2D view, whose magnet the points follow; null in a 3D scene.
var canvas: Node
var node: Node
var subject := {}
var handles: Array[Dictionary] = []
var hovered := -1
## What a click does on a path or a polygon: "edit", "add" or "remove".
var mode := "edit"
## The first points of a new polygon, which is written once it has three.
var started := PackedVector2Array()
var drag := {}
## The drag that just ended: its values may have to go back.
var ended := {}
## Whether the scene may change what a slot of a node holds, asked once per object.
var allowed: Callable
var asked: Object
var open := false
## Neither locked nor held by another tool: its handles and its edges answer.
var ready_to_edit := false

func refresh(next: Node, view: Camera3D, plane: Node, unlocked: bool) -> void:
	camera = view
	canvas = plane
	if not drag.is_empty():
		if not is_instance_valid(drag.node):
			drag = {}
		else:
			next = drag.node
	var before := not handles.is_empty() or not subject.is_empty()
	ready_to_edit = unlocked
	# A plain Node has no place, so nothing to show.
	node = next if (next is CanvasItem or next is Node3D) and next.is_visible_in_tree() else null
	subject = describe(node) if node else {}
	var object: Object = subject.get("object")
	if object != asked:
		asked = object
		started.clear()
		open = object != null and allowed.call(node, str(subject.slot))
	handles = _places() if unlocked and open else ([] as Array[Dictionary])
	if hovered >= handles.size():
		hovered = -1
	if before or not subject.is_empty():
		queue_redraw()

## What the handles of a node change: the object that holds the values, their
## names, and the slot of the node this object is in, or "" for the node itself.
static func describe(of: Node) -> Dictionary:
	if of is CollisionShape3D:
		return _shape_3d(of.shape)
	if of is CollisionShape2D:
		return _shape_2d(of.shape)
	if of is Path3D:
		return _held("path", of.curve, "curve", "Curve3D", ["_data", "closed", "point_count"])
	if of is Path2D:
		return _held("path", of.curve, "curve", "Curve2D", ["_data", "point_count"])
	if of is LightOccluder2D:
		return _held("points", of.occluder, "occluder", "OccluderPolygon2D", ["polygon"])
	if of is OccluderInstance3D:
		if of.occluder is BoxOccluder3D:
			return _held("box", of.occluder, "occluder", "", ["size"])
		if of.occluder is SphereOccluder3D:
			return _held("ball", of.occluder, "occluder", "", ["radius"])
		return _held("points", of.occluder, "occluder", "", ["polygon"]) if of.occluder is PolygonOccluder3D else {}
	if of is CollisionPolygon3D or of is CSGPolygon3D or of is CollisionPolygon2D or of is Polygon2D:
		return _held("points", of, "", "", ["polygon"])
	if of is Line2D:
		return _held("points", of, "", "", ["points", "closed"])
	if of is RayCast2D or of is ShapeCast2D:
		return _held("end", of, "", "", ["target_position"])
	if of is CSGCylinder3D:
		return _held("tube", of, "", "", ["radius", "height"])
	if of.get_class() in BOXES:
		return _held("box", of, "", "", ["size"])
	if of.get_class() in BALLS:
		return _held("ball", of, "", "", ["radius"])
	return {}

static func _held(kind: String, object: Object, slot: String, wanted: String, names: Array) -> Dictionary:
	return {"kind": kind, "object": object, "slot": slot, "class": wanted, "names": names}

static func _shape_3d(shape: Shape3D) -> Dictionary:
	if shape is BoxShape3D:
		return _held("box", shape, "shape", "", ["size"])
	if shape is SphereShape3D:
		return _held("ball", shape, "shape", "", ["radius"])
	if shape is CapsuleShape3D or shape is CylinderShape3D:
		return _held("tube", shape, "shape", "", ["radius", "height"])
	if shape is SeparationRayShape3D:
		return _held("length", shape, "shape", "", ["length"])
	return _held("none", shape, "shape", "", []) if shape else {}

static func _shape_2d(shape: Shape2D) -> Dictionary:
	if shape is RectangleShape2D:
		return _held("rect", shape, "shape", "", ["size"])
	if shape is CircleShape2D:
		return _held("circle", shape, "shape", "", ["radius"])
	if shape is CapsuleShape2D:
		return _held("pill", shape, "shape", "", ["radius", "height"])
	if shape is SegmentShape2D:
		return _held("segment", shape, "shape", "", ["a", "b"])
	if shape is SeparationRayShape2D:
		return _held("length", shape, "shape", "", ["length"])
	if shape is WorldBoundaryShape2D:
		return _held("line", shape, "shape", "", ["distance", "normal"])
	if shape is ConvexPolygonShape2D:
		return _held("loose", shape, "shape", "", ["points"])
	if shape is ConcavePolygonShape2D:
		return _held("loose", shape, "shape", "", ["segments"])
	return {}

func has_points() -> bool:
	return subject.get("kind") in ["path", "points"]

## The name of the property that holds the points of a polygon or of a line.
func _list() -> String:
	return subject.names[0]

func _flat() -> bool:
	return node is CanvasItem

## A polygon of the 3D view lies in the plane XY of its node, where Godot draws it.
func _depth() -> float:
	return node.depth * 0.5 if node is CollisionPolygon3D else 0.0

func _offset() -> Vector2:
	return node.offset if node is Polygon2D else Vector2.ZERO

## Every handle: where it is in the node, and on the screen.
func _places() -> Array[Dictionary]:
	var found: Array[Dictionary] = []
	var object: Object = subject.get("object")
	if object == null:
		return found
	match str(subject.kind):
		"box":
			for axis in 3:
				for way: float in [1.0, -1.0]:
					var at := Vector3.ZERO
					at[axis] = object.size[axis] * 0.5 * way
					_add(found, at, {"axis": axis, "way": way})
		"ball":
			_add(found, Vector3(object.radius, 0, 0), {})
		"tube":
			_add(found, Vector3(0, object.height * 0.5, 0), {"axis": 1, "way": 1.0})
			_add(found, Vector3(0, object.height * -0.5, 0), {"axis": 1, "way": -1.0})
			_add(found, Vector3(object.radius, 0, 0), {"axis": 0, "way": 1.0})
		"length":
			_add(found, Vector2(0, object.length) if _flat() else Vector3(0, 0, object.length), {})
		"rect":
			for corner in RECT:
				_add(found, corner * object.size * 0.5, {"corner": corner})
		"circle":
			_add(found, Vector2(object.radius, 0), {})
		"pill":
			_add(found, Vector2(object.radius, 0), {"axis": 0})
			_add(found, Vector2(0, object.height * 0.5), {"axis": 1})
		"segment":
			_add(found, object.a, {"name": "a"})
			_add(found, object.b, {"name": "b"})
		"line":
			_add(found, object.normal * object.distance, {"name": "distance"})
			_add(found, object.normal * (object.distance + 30.0), {"name": "normal"})
		"end":
			_add(found, object.target_position, {})
		"points", "loose":
			var points: PackedVector2Array = object.get(_list())
			for index in points.size():
				var at := points[index] + _offset()
				_add(found, at if _flat() else Vector3(at.x, at.y, _depth()), {"index": index, "part": "point"})
		"path":
			_path_places(found, object)
	return found

func _path_places(found: Array[Dictionary], curve: Resource) -> void:
	var count: int = curve.point_count
	var closed: bool = curve is Curve3D and curve.closed
	# The points come first: a click takes them before a handle that touches them.
	for index in count:
		_add(found, curve.get_point_position(index), {"index": index, "part": "point"})
	for index in count:
		var at: Variant = curve.get_point_position(index)
		if (index > 0 or closed) and not curve.get_point_in(index).is_zero_approx():
			_add(found, at + curve.get_point_in(index), {"index": index, "part": "in"})
		if (index < count - 1 or closed) and not curve.get_point_out(index).is_zero_approx():
			_add(found, at + curve.get_point_out(index), {"index": index, "part": "out"})

func _add(found: Array[Dictionary], at: Variant, what: Dictionary) -> void:
	var spot: Variant = _screen(at)
	if spot != null:
		found.append(what.merged({"at": at, "spot": spot}))

## A place of the node on the screen, or null behind the camera.
func _screen(at: Variant) -> Variant:
	if at is Vector2:
		return node.get_global_transform_with_canvas() * at
	var place: Vector3 = node.global_transform * at
	return null if camera.is_position_behind(place) else camera.unproject_position(place)

func _hit(point: Vector2) -> int:
	var closest := REACH * scale_ui
	var found := -1
	for index in handles.size():
		var gap := point.distance_to(handles[index].spot)
		if gap < closest:
			closest = gap
			found = index
	return found

func hover(point: Vector2) -> bool:
	var next := _hit(point) if drag.is_empty() else hovered
	if next == hovered:
		return false
	hovered = next
	queue_redraw()
	return true

## The segment of a path or a polygon under the pointer: the index of its first
## point, how far along it is, and the place in the node.
func _edge(point: Vector2, reach := REACH) -> Dictionary:
	var closest := reach * scale_ui
	var found := {}
	for segment in _segments():
		var pieces := PIECES if segment.has("out") else 1
		for piece in pieces:
			var from: Variant = _screen(_along_segment(segment, float(piece) / pieces))
			var to: Variant = _screen(_along_segment(segment, float(piece + 1) / pieces))
			if from == null or to == null:
				continue
			var near := Geometry2D.get_closest_point_to_segment(point, from, to)
			var gap := point.distance_to(near)
			if gap < closest:
				closest = gap
				var length: float = from.distance_to(to)
				var along: float = (piece + (from.distance_to(near) / length if length > 0.0 else 0.0)) / pieces
				found = {"index": segment.index, "along": along, "at": _along_segment(segment, along)}
	return found

## The segments with their ends, and with their two handles where a path bends.
func _segments() -> Array[Dictionary]:
	var found: Array[Dictionary] = []
	var object: Object = subject.object
	if subject.kind == "path":
		var count: int = object.point_count
		var last := count if object is Curve3D and object.closed else count - 1
		for index in last:
			var next := (index + 1) % count
			var segment := {"index": index, "from": object.get_point_position(index), "to": object.get_point_position(next)}
			var leaves: Variant = object.get_point_out(index)
			var comes: Variant = object.get_point_in(next)
			if not leaves.is_zero_approx() or not comes.is_zero_approx():
				segment["out"] = leaves
				segment["in"] = comes
			found.append(segment)
		return found
	var points: PackedVector2Array = object.get(_list())
	var closed: bool = object.closed if "closed" in object else true
	for index in points.size() if closed and points.size() > 2 else points.size() - 1:
		var ends: Array = [points[index], points[(index + 1) % points.size()]].map(func(at: Vector2) -> Variant:
			var moved := at + _offset()
			return moved if _flat() else Vector3(moved.x, moved.y, _depth()))
		found.append({"index": index, "from": ends[0], "to": ends[1]})
	return found

func _along_segment(segment: Dictionary, along: float) -> Variant:
	if not segment.has("out"):
		return segment.from.lerp(segment.to, along)
	return segment.from.bezier_interpolate(segment.from + segment.out, segment.to + segment.in, segment.to, along)

## Starts a drag on a handle. `anywhere` also takes a segment, and any place while adding.
func begin(id: int, point: Vector2, shifted: bool, anywhere: bool) -> bool:
	if subject.is_empty() or not open or not ready_to_edit or subject.object == null or not drag.is_empty():
		return false
	var editing := mode if has_points() else "edit"
	var index := _hit(point)
	if index < 0 and (not anywhere or editing == "remove" or not has_points()):
		return false
	var edge := _edge(point) if index < 0 else {}
	if index < 0 and editing == "edit" and (edge.is_empty() or shifted):
		return false
	_hold(id, point)
	if index >= 0 and editing == "remove":
		_remove(handles[index])
		drag["still"] = true
	elif index >= 0:
		drag["handle"] = handles[index].duplicate()
		if shifted and drag.handle.get("part") == "point" and subject.kind == "path":
			drag.handle.part = "out"
			drag["pulled"] = true
	elif editing == "add" and _starts():
		var at: Variant = _under(point)
		if at != null:
			started.append(Vector2(at.x, at.y) - _offset())
		drag["still"] = true
		if started.size() == 3:
			subject.object.set(_list(), started)
			started.clear()
	elif not _insert(point, edge):
		restore()
		return false
	if drag.has("handle"):
		_grab(point)
	return true

## Godot refuses a polygon of one or two points: they wait here for the third.
func _starts() -> bool:
	return subject.kind == "points" and not node is Line2D and subject.object.get(_list()).size() < 3

## Keeps what the drag may change, to compute each step from it and to go back.
func _hold(id: int, point: Vector2) -> void:
	drag = {"id": id, "node": node, "object": subject.object, "subject": subject, "point": point, "moved": false,
		"before": _values(), "place": node.transform if node is Node3D else (node.position if node is Node2D else null),
		"frame": node.global_transform if node is Node3D else canvas._to_canvas(node)}

func _values() -> Dictionary:
	var values := {}
	for name: String in subject.names:
		values[name] = subject.object.get(name)
	return values

## The steps of a drag start again from here: a new point stays, its place may change.
func _base() -> void:
	drag["base"] = _values()

func _grab(point: Vector2) -> void:
	_base()
	drag["from"] = drag.frame * drag.handle.at
	drag["grab"] = Vector2.ZERO if drag.has("pulled") else drag.handle.spot - point

func _put(held: Dictionary, from := "before") -> void:
	var values: Dictionary = held[from]
	# The radius and the height of a capsule push each other: the second pass settles them.
	for pass_index in 2:
		for name: String in values:
			if name != "point_count":
				held.object.set(name, values[name])

## Removes a point, or folds the handle of a path back into its point.
func _remove(handle: Dictionary) -> void:
	var object: Object = subject.object
	if subject.kind == "path":
		match str(handle.part):
			"in":
				object.set_point_in(handle.index, object.get_point_in(handle.index) * 0.0)
			"out":
				object.set_point_out(handle.index, object.get_point_out(handle.index) * 0.0)
			_:
				object.remove_point(handle.index)
		return
	var points: PackedVector2Array = object.get(_list())
	# As in Godot, less than a triangle or a line is nothing.
	if points.size() > (2 if node is Line2D else 3):
		points.remove_at(handle.index)
	else:
		points.clear()
	object.set(_list(), points)

## A new point: on the segment under the pointer, or where the pointer is. A path and
## a line go on from their end; a polygon opens its nearest side.
func _insert(point: Vector2, edge: Dictionary) -> bool:
	var object: Object = subject.object
	var index := -1
	var at: Variant = null
	if not edge.is_empty():
		index = edge.index + 1
		at = edge.at
	else:
		at = _under(point)
		if at == null:
			return false
		if subject.kind == "points" and not node is Line2D:
			var side := _edge(point, INF)
			index = side.index + 1 if not side.is_empty() else -1
	if subject.kind == "path":
		var split := {}
		if not edge.is_empty():
			split = _split(edge)
		object.add_point(at, split.get("in", at * 0.0), split.get("out", at * 0.0), index)
		if index < 0:
			index = object.point_count - 1
		elif not split.is_empty():
			object.set_point_out(index - 1, split.before)
			object.set_point_in((index + 1) % object.point_count, split.after)
	else:
		var points: PackedVector2Array = object.get(_list())
		index = points.size() if index < 0 else index
		points.insert(index, Vector2(at.x, at.y) - _offset())
		object.set(_list(), points)
	drag["added"] = true
	drag["handle"] = {"index": index, "part": "point", "at": at, "spot": _screen(at)}
	# Dragging a new end of a path pulls its handles out, as Godot does in 2D.
	if subject.kind == "path" and edge.is_empty():
		drag.handle.part = "out"
		drag["pulled"] = true
	return true

## The handles that keep a bent segment as it was once a point cuts it in two.
func _split(edge: Dictionary) -> Dictionary:
	for segment in _segments():
		if segment.index != edge.index or not segment.has("out"):
			continue
		var along: float = edge.along
		var a: Variant = segment.from.lerp(segment.from + segment.out, along)
		var b: Variant = (segment.from + segment.out).lerp(segment.to + segment.in, along)
		var c: Variant = (segment.to + segment.in).lerp(segment.to, along)
		return {"before": a - segment.from, "in": a.lerp(b, along) - edge.at, "out": b.lerp(c, along) - edge.at, "after": c - segment.to}
	return {}

## The place of the node under the pointer, for a new point.
func _under(point: Vector2) -> Variant:
	if _flat():
		return drag.frame.affine_inverse() * canvas.snap_handle(point, 0, drag.frame.origin, node)
	if subject.kind == "points":
		return _on_polygon(point)
	var last := node.global_position as Vector3
	if subject.object.point_count > 0:
		last = node.global_transform * subject.object.get_point_position(subject.object.point_count - 1)
	var place: Variant = _facing(point, last)
	return null if place == null else drag.frame.affine_inverse() * (place as Vector3)

## Where the ray of the pointer meets the plane that faces the camera there.
func _facing(point: Vector2, through: Vector3) -> Variant:
	return Plane(camera.global_basis.z, through).intersects_ray(camera.project_ray_origin(point), camera.project_ray_normal(point))

func _ray(point: Vector2) -> Array[Vector3]:
	var back: Transform3D = drag.frame.affine_inverse()
	var origin := camera.project_ray_origin(point)
	return [back * origin, back * (origin + camera.project_ray_normal(point) * FAR)]

func _on_polygon(point: Vector2) -> Variant:
	var ray := _ray(point)
	return Plane(Vector3.BACK, _depth()).intersects_segment(ray[0], ray[1])

func move(point: Vector2, step: float, keys: int) -> void:
	if drag.is_empty() or drag.has("still") or not is_instance_valid(drag.node):
		return
	if not drag.moved and point.distance_to(drag.point) < 3.0 * scale_ui:
		return
	drag.moved = true
	_put(drag, "base")
	if _flat():
		var canvas_place: Vector2 = canvas.snap_handle(point + drag.grab, keys, drag.from, node)
		_move_flat(drag.frame.affine_inverse() * canvas_place, keys)
	else:
		_move_space(point + drag.grab, step, keys)

func _move_flat(at: Vector2, keys: int) -> void:
	var object: Object = drag.object
	var handle: Dictionary = drag.handle
	match str(subject.kind):
		"rect":
			var size: Vector2 = drag.base.size
			var shift := Vector2.ZERO
			for axis in 2:
				var way: float = handle.corner[axis]
				if way == 0.0:
					continue
				var half := size[axis] * 0.5
				var length := maxf(at[axis] * way + half, 0.0) if keys & ALT == 0 else absf(at[axis]) * 2.0
				if keys & ALT == 0:
					shift[axis] = (length - size[axis]) * 0.5 * way
				size[axis] = length
			object.size = size
			node.position = drag.place + node.get_transform().basis_xform(shift)
		"circle":
			object.radius = at.length()
		"pill":
			if handle.axis == 0:
				object.radius = absf(at.x)
			else:
				object.height = absf(at.y) * 2.0
		"segment":
			object.set(handle.name, at)
		"length":
			object.length = absf(at.y)
		"line":
			if handle.name == "distance":
				object.distance = at.dot(object.normal) / object.normal.length_squared()
			elif not at.is_zero_approx():
				object.normal = at.normalized() * (-1.0 if object.distance < 0.0 else 1.0)
		"end":
			object.target_position = at
		"points", "loose":
			var points: PackedVector2Array = object.get(_list())
			var before := points[handle.index]
			at -= _offset()
			if keys & SHIFT and not drag.has("added"):
				if absf(at.x - before.x) > absf(at.y - before.y):
					at.y = before.y
				else:
					at.x = before.x
			points[handle.index] = at
			object.set(_list(), points)
		"path":
			_move_path(at, keys)

func _move_space(point: Vector2, step: float, keys: int) -> void:
	var object: Object = drag.object
	var handle: Dictionary = drag.handle
	match str(subject.kind):
		"box":
			var size: Vector3 = drag.base.size
			var reach := _reach(point, handle.axis, handle.way)
			var length := maxf(snappedf(reach * 2.0 if keys & ALT else reach + size[handle.axis] * 0.5, step), LEAST)
			_shift(handle, (length - size[handle.axis]) * 0.5 if keys & ALT == 0 else 0.0)
			size[handle.axis] = length
			object.size = size
		"tube":
			var reach := snappedf(_reach(point, handle.axis, handle.way), step)
			if handle.axis == 0:
				object.radius = maxf(reach, LEAST)
			else:
				var height: float = drag.base.height
				var length := maxf(reach * 2.0 if keys & ALT else reach + height * 0.5, LEAST)
				_shift(handle, (length - height) * 0.5 if keys & ALT == 0 else 0.0)
				object.height = length
		"ball":
			object.radius = maxf(snappedf(_reach(point, 0, 1.0), step), LEAST)
		"length":
			object.length = maxf(snappedf(_reach(point, 2, 1.0), step), LEAST)
		"points":
			var place: Variant = _on_polygon(point)
			if place != null:
				var points: PackedVector2Array = object.get(_list())
				points[handle.index] = Vector2(place.x, place.y).snappedf(step)
				object.set(_list(), points)
		"path":
			var place: Variant = _facing(point, drag.from)
			if place != null:
				_move_path((drag.frame.affine_inverse() * (place as Vector3)).snappedf(step), keys)

## How far along an axis of the node the pointer is.
func _reach(point: Vector2, axis: int, way: float) -> float:
	var line := Vector3.ZERO
	line[axis] = way
	var ray := _ray(point)
	return line.dot(Geometry3D.get_closest_points_between_segments(line * -FAR, line * FAR, ray[0], ray[1])[0])

## Moves the node by half of what a side moved: the other side stays in place.
func _shift(handle: Dictionary, half: float) -> void:
	var offset := Vector3.ZERO
	offset[handle.axis] = half * handle.way
	node.transform = (drag.place as Transform3D).translated_local(offset)

func _move_path(at: Variant, keys: int) -> void:
	var curve: Resource = drag.object
	var index: int = drag.handle.index
	if drag.handle.part == "point":
		curve.set_point_position(index, at)
		return
	var leaves: bool = drag.handle.part == "out"
	var other: Variant = curve.get_point_in(index) if leaves else curve.get_point_out(index)
	var own: Variant = curve.get_point_out(index) if leaves else curve.get_point_in(index)
	var value: Variant = at - curve.get_point_position(index)
	# Two handles in line stay so, unless ⌥ parts them; those already apart stay apart.
	var paired: bool = drag.has("pulled") or (own + other).length() < 0.001 * maxf(1.0, own.length())
	if leaves:
		curve.set_point_out(index, value)
	else:
		curve.set_point_in(index, value)
	if paired and keys & ALT == 0:
		if leaves:
			curve.set_point_in(index, -value)
		else:
			curve.set_point_out(index, -value)

## Closes a path or a line, or opens it again. A Curve2D closes with a last point on
## the first, as Godot does.
func toggle_closed(id: int) -> bool:
	if not has_points() or not open or not ready_to_edit or subject.object == null or not drag.is_empty():
		return false
	var object: Object = subject.object
	_hold(id, Vector2.ZERO)
	drag["still"] = true
	if "closed" in object:
		object.closed = not object.closed
	elif object is Curve2D and object.point_count > 2:
		var last: int = object.point_count - 1
		if object.get_point_position(last).is_equal_approx(object.get_point_position(0)):
			object.remove_point(last)
		else:
			object.add_point(object.get_point_position(0), object.get_point_in(0), Vector2.ZERO)
	return true

## Removes what is under the pointer whatever the mode is, for a right click.
func erase(id: int, point: Vector2) -> bool:
	if not has_points() or not open or not ready_to_edit or subject.object == null or not drag.is_empty() or _hit(point) < 0:
		return false
	_hold(id, point)
	drag["still"] = true
	_remove(handles[_hit(point)])
	return true

## Puts back the values from before the drag.
func restore() -> void:
	var held := ended if drag.is_empty() else drag
	if not held.is_empty() and is_instance_valid(held.node):
		_put(held)
		if held.node is Node3D:
			held.node.transform = held.place
		elif held.node is Node2D:
			held.node.position = held.place
	drag = {}
	ended = {}

## Ends the drag and says what was held. The new values stay on the live scene.
func finish() -> Dictionary:
	ended = drag
	drag = {}
	return ended

func _draw() -> void:
	if subject.is_empty() or not is_instance_valid(node):
		return
	if subject.object != null:
		_draw_outline()
	for index in handles.size():
		var handle := handles[index]
		var held: bool = drag.has("handle") and drag.handle.get("index", -1) == handle.get("index", -2) and drag.handle.get("part") == handle.get("part")
		var lit := index == hovered or held
		# The points of a path have a drawing of their own.
		if subject.kind == "path":
			if lit:
				draw_arc(handle.spot, 7.5 * scale_ui, 0.0, TAU, 24, HOVER, 2.0 * scale_ui, true)
			continue
		draw_circle(handle.spot, 5.5 * scale_ui, Color.BLACK, true, -1.0, true)
		draw_circle(handle.spot, 4.8 * scale_ui, Color.WHITE, true, -1.0, true)
		draw_circle(handle.spot, 3.4 * scale_ui, HOVER if lit else FILL, true, -1.0, true)

func _draw_outline() -> void:
	var width := maxf(1.0, scale_ui)
	if node is CollisionShape2D:
		var place: Transform2D = node.get_global_transform_with_canvas()
		draw_set_transform_matrix(place)
		(subject.object as Shape2D).draw(get_canvas_item(), Color(WIRE, 0.35))
		draw_set_transform_matrix(Transform2D.IDENTITY)
		return
	if subject.kind == "end":
		var from: Vector2 = _screen(Vector2.ZERO)
		var to: Vector2 = _screen(subject.object.target_position)
		draw_line(from, to, WIRE, 2.0 * width, true)
		return
	if subject.kind == "path":
		for segment in _segments():
			var pieces := PIECES if segment.has("out") else 1
			for piece in pieces:
				_draw_edge(_along_segment(segment, float(piece) / pieces), _along_segment(segment, float(piece + 1) / pieces), 1.5 * width)
		return
	if subject.kind == "points":
		var last: Variant = null
		for corner in started:
			var moved := corner + _offset()
			var place: Variant = moved if _flat() else Vector3(moved.x, moved.y, _depth())
			var spot: Variant = _screen(place)
			if last != null:
				_draw_edge(last, place, width)
			if spot != null:
				draw_circle(spot, 4.0 * scale_ui, HOVER, true, -1.0, true)
			last = place
		for segment in _segments():
			_draw_edge(segment.from, segment.to, width)
			if node is CollisionPolygon3D:
				var deep := Vector3(0, 0, -node.depth)
				_draw_edge(segment.from + deep, segment.to + deep, width)
				_draw_edge(segment.from, segment.from + deep, width)
		return
	if node is CSGShape3D:
		return
	var lines := _wire()
	if lines.size() <= WIRE_LIMIT * 2:
		for index in range(0, lines.size() - 1, 2):
			_draw_edge(lines[index], lines[index + 1], width)

func _draw_edge(from: Variant, to: Variant, width: float) -> void:
	var start: Variant = _screen(from)
	var end: Variant = _screen(to)
	if start != null and end != null:
		draw_line(start, end, WIRE, width, true)

## The segments of a shape or a volume, two places for each.
func _wire() -> PackedVector3Array:
	var lines := PackedVector3Array()
	var object: Object = subject.object
	if object is Shape3D:
		var mesh: ArrayMesh = object.get_debug_mesh()
		for surface in mesh.get_surface_count():
			if mesh.surface_get_primitive_type(surface) == Mesh.PRIMITIVE_LINES:
				lines.append_array(mesh.surface_get_arrays(surface)[Mesh.ARRAY_VERTEX])
	elif subject.kind == "box":
		var half: Vector3 = object.size * 0.5
		for axis in 3:
			for corner in 4:
				var from := half
				from[axis] = -half[axis]
				from[(axis + 1) % 3] *= 1.0 if corner & 1 else -1.0
				from[(axis + 2) % 3] *= 1.0 if corner & 2 else -1.0
				var to := from
				to[axis] = half[axis]
				lines.append_array([from, to])
	elif subject.kind == "ball":
		for axis in 3:
			for piece in 48:
				for end in 2:
					var turn: Vector2 = Vector2.from_angle(TAU * (piece + end) / 48.0) * object.radius
					var at := Vector3.ZERO
					at[(axis + 1) % 3] = turn.x
					at[(axis + 2) % 3] = turn.y
					lines.append(at)
	return lines
