extends Node2D
## Screen-space drawing and picking share the same projected axis handles.

const COLORS := [Color("#ff626b"), Color("#76df96"), Color("#72b1ff")]
const NAMES := ["X", "Y", "Z"]
const SEGMENTS := 48
const PLANES := [[1, 2], [0, 2], [0, 1]]
const PLANE_NEAR := 0.24
const PLANE_FAR := 0.45
const MIN_RAY_ANGLE := 0.15

var handles: Array[Dictionary] = []
var plane_handles: Array[Dictionary] = []
var view_camera: Camera3D
var active_axis := -1
var hovered_axis := -1
var mode := ""
var global_axes := false
var radius := 0.0
var drag: Dictionary = {}

func refresh(camera: Camera3D, selected: Node3D, component: String, use_global_axes: bool, enabled: bool) -> void:
	handles.clear()
	plane_handles.clear()
	view_camera = camera
	mode = component
	global_axes = use_global_axes
	if not enabled or not selected or camera.is_position_behind(selected.global_position):
		queue_redraw()
		return
	var origin := selected.global_position
	var center := camera.unproject_position(origin)
	var depth := (camera.to_local(origin)).z * -1.0
	var view_size := camera.get_viewport().get_visible_rect().size
	radius = clampf(minf(view_size.x, view_size.y) * 0.18, 54.0, 150.0)
	# An orthographic view shows `size` units from top to bottom, whatever the depth.
	var world_span := camera.size if camera.projection == Camera3D.PROJECTION_ORTHOGONAL \
		else depth * tan(deg_to_rad(camera.fov) * 0.5) * 2.0
	var length := radius * world_span / maxf(view_size.y, 1.0)
	var axes := Basis.IDENTITY if global_axes else selected.global_basis
	for axis in 3:
		var direction := axes[axis].normalized()
		if direction.is_zero_approx():
			continue
		var points := PackedVector2Array()
		if mode == "rotation":
			var u := axes[(axis + 1) % 3].normalized()
			var v := axes[(axis + 2) % 3].normalized()
			for i in SEGMENTS + 1:
				var angle := TAU * float(i) / SEGMENTS
				points.append(camera.unproject_position(origin + (u * cos(angle) + v * sin(angle)) * length))
		else:
			var end := camera.unproject_position(origin + direction * length)
			if end.distance_to(center) < 14.0:
				continue
			points.append(center.lerp(end, 0.16))
			points.append(end)
		handles.append({"axis": axis, "points": points, "length": length, "center": center})
	if mode == "position":
		_project_planes(axes, origin, center, length)
	queue_redraw()

func _project_planes(axes: Basis, origin: Vector3, center: Vector2, length: float) -> void:
	for index in PLANES.size():
		var pair: Array = PLANES[index]
		var u := axes[pair[0]].normalized()
		var v := axes[pair[1]].normalized()
		var normal := u.cross(v).normalized()
		if absf(normal.dot(view_camera.project_ray_normal(center))) < MIN_RAY_ANGLE:
			continue
		var points := PackedVector2Array()
		for corner in [Vector2(PLANE_NEAR, PLANE_NEAR), Vector2(PLANE_FAR, PLANE_NEAR),
				Vector2(PLANE_FAR, PLANE_FAR), Vector2(PLANE_NEAR, PLANE_FAR)]:
			points.append(view_camera.unproject_position(origin + length * (u * corner.x + v * corner.y)))
		var edge_u := points[1] - points[0]
		var edge_v := points[3] - points[0]
		if absf(edge_u.cross(edge_v)) < 6.0 * maxf(edge_u.length(), edge_v.length()):
			continue
		# Too near the camera, the corners cross and cannot be filled.
		if Geometry2D.triangulate_polygon(points).is_empty():
			continue
		plane_handles.append({"axis": index + 3, "pair": pair, "points": points, "origin": origin,
			"u": u, "v": v, "normal": normal, "length": length})

func _draw_planes() -> void:
	for handle in plane_handles:
		var axis: int = handle.axis
		var emphasized := axis == active_axis or (active_axis < 0 and axis == hovered_axis)
		var color: Color = COLORS[axis - 3]
		var points: PackedVector2Array = handle.points
		draw_colored_polygon(points, color.lightened(0.18) if emphasized else Color(color, 0.82))
		var outline := points.duplicate()
		outline.append(points[0])
		draw_polyline(outline, color, 2.0, true)

func _draw() -> void:
	for handle in handles:
		var axis: int = handle.axis
		var points: PackedVector2Array = handle.points
		var emphasized := axis == active_axis or (active_axis < 0 and axis == hovered_axis)
		var color: Color = COLORS[axis].lightened(0.35) if emphasized else COLORS[axis]
		draw_polyline(points, Color(0.03, 0.04, 0.06, 0.88), 8.0, true)
		draw_polyline(points, color, 5.0 if emphasized else 3.5, true)
		if mode == "rotation":
			continue
		var tip := points[-1]
		var along := (tip - points[0]).normalized()
		var across := along.orthogonal()
		if mode == "position":
			draw_colored_polygon(PackedVector2Array([tip, tip - along * 17.0 + across * 8.0, tip - along * 17.0 - across * 8.0]), color)
		else:
			draw_rect(Rect2(tip - Vector2.ONE * 7.0, Vector2.ONE * 14.0), color)
		draw_string(ThemeDB.fallback_font, tip + along * 18.0 + Vector2(-4.0, 5.0), NAMES[axis], HORIZONTAL_ALIGNMENT_LEFT, -1, 21, color)
	_draw_planes()

func _hit(point: Vector2) -> Dictionary:
	for index in range(plane_handles.size() - 1, -1, -1):
		var plane := plane_handles[index]
		if Geometry2D.is_point_in_polygon(point, plane.points):
			return {"handle": plane}
	var closest := 14.0
	var result := {}
	for handle in handles:
		var points: PackedVector2Array = handle.points
		for i in points.size() - 1:
			var start := points[i]
			var end := points[i + 1]
			if start.distance_squared_to(end) < 1.0:
				continue
			var projected := Geometry2D.get_closest_point_to_segment(point, start, end)
			var gap := point.distance_to(projected)
			if gap < closest:
				closest = gap
				result = {"handle": handle, "tangent": (end - start).normalized()}
	return result

func hover(point: Vector2) -> bool:
	if not drag.is_empty():
		return false
	var hit := _hit(point)
	var axis: int = -1 if hit.is_empty() else hit.handle.axis
	if axis == hovered_axis:
		return false
	hovered_axis = axis
	queue_redraw()
	return true

func begin(target: Node3D, point: Vector2, id: int) -> bool:
	var hit := _hit(point)
	if hit.is_empty():
		return false
	var handle: Dictionary = hit.handle
	var axis: int = handle.axis
	if axis >= 3:
		return _begin_plane(target, point, id, handle)
	var points: PackedVector2Array = handle.points
	var before := target.transform
	var axis_vector := Vector3.ZERO
	axis_vector[axis] = 1.0
	var direction := before.basis[axis].normalized()
	var span_in_space: float = handle.length
	var parent_basis := Basis.IDENTITY
	var parent_inverse := Basis.IDENTITY
	if global_axes:
		parent_basis = _parent_basis(target)
		if not parent_basis.is_finite() or parent_basis.determinant() == 0.0:
			return false
		parent_inverse = parent_basis.inverse()
		if not parent_inverse.is_finite():
			return false
		direction = parent_inverse * axis_vector
	else:
		# Match the visible local line even through a rotated or scaled parent.
		if direction.is_zero_approx():
			return false
		var world_per_local := target.global_basis[axis].length() / before.basis[axis].length()
		if world_per_local < 0.000001 or not is_finite(world_per_local):
			return false
		span_in_space /= world_per_local
	var start_scale := before.basis.get_scale() if mode == "rotation" and not global_axes else Vector3.ONE
	drag = {"id": id, "target": target, "before": before, "point": point, "axis": axis, "mode": mode,
		"tangent": hit.tangent, "span": maxf(24.0, points[-1].distance_to(handle.center)),
		"span_in_space": span_in_space, "direction": direction, "axis_vector": axis_vector,
		"global_axes": global_axes, "parent_basis": parent_basis, "parent_inverse": parent_inverse,
		"radius": radius, "start_scale": start_scale}
	active_axis = axis
	return true

func _parent_basis(target: Node3D) -> Basis:
	var parent := target.get_parent_node_3d()
	return parent.global_basis if parent and not target.top_level else Basis.IDENTITY

func _plane_intersection(handle: Dictionary, point: Vector2) -> Variant:
	var ray_origin := view_camera.project_ray_origin(point)
	var ray_direction := view_camera.project_ray_normal(point)
	var normal: Vector3 = handle.normal
	var denominator := normal.dot(ray_direction)
	if absf(denominator) < MIN_RAY_ANGLE:
		return null
	var distance := normal.dot(handle.origin - ray_origin) / denominator
	return ray_origin + ray_direction * distance if distance >= 0.0 else null

func _begin_plane(target: Node3D, point: Vector2, id: int, handle: Dictionary) -> bool:
	var start: Variant = _plane_intersection(handle, point)
	if start == null:
		return false
	var before := target.transform
	var directions := PackedVector3Array()
	if global_axes:
		var parent_basis := _parent_basis(target)
		if not parent_basis.is_finite() or parent_basis.determinant() == 0.0:
			return false
		var inverse := parent_basis.inverse()
		if not inverse.is_finite():
			return false
		directions = PackedVector3Array([inverse * handle.u, inverse * handle.v])
	else:
		for axis in handle.pair:
			var world_length := target.global_basis[axis].length()
			if world_length < 0.000001 or not is_finite(world_length):
				return false
			directions.append(before.basis[axis] / world_length)
	drag = {"id": id, "target": target, "before": before, "plane": handle,
		"intersection": start, "directions": directions}
	active_axis = handle.axis
	return true

func _move_plane(point: Vector2, step: float) -> void:
	var handle: Dictionary = drag.plane
	var end: Variant = _plane_intersection(handle, point)
	if end == null:
		return
	var offset: Vector3 = end - drag.intersection
	var u: Vector3 = handle.u
	var v: Vector3 = handle.v
	# Local axes can project to nonorthogonal world directions under a scaled parent.
	var coupling := u.dot(v)
	var determinant := 1.0 - coupling * coupling
	if determinant < 0.00001:
		return
	var along := Vector2(offset.dot(u) - coupling * offset.dot(v),
		offset.dot(v) - coupling * offset.dot(u)) / determinant
	var directions: PackedVector3Array = drag.directions
	if step > 0.0:
		for axis in 2:
			var units_per_world := 1.0 if global_axes else directions[axis].length()
			along[axis] = snappedf(along[axis] * units_per_world, step) / units_per_world
	var next: Transform3D = drag.before
	next.origin += directions[0] * along.x + directions[1] * along.y
	if next.is_finite():
		drag.target.transform = next

## Blender's G, R and S: the target follows the pointer from where the
## gesture started, freely or along one axis, until it is confirmed or
## cancelled. `axis` is -1 for free: move in the view plane, rotate around
## the view axis, scale on all axes.
func begin_modal(target: Node3D, camera: Camera3D, point: Vector2, id: int, component: String, axis: int) -> bool:
	var parent_basis := _parent_basis(target)
	if not parent_basis.is_finite() or parent_basis.determinant() == 0.0:
		return false
	var parent_inverse := parent_basis.inverse()
	var origin := target.global_position
	if camera.is_position_behind(origin):
		return false
	view_camera = camera
	var world_axis := camera.global_basis.z.normalized()
	if axis >= 0:
		world_axis = (Basis.IDENTITY if global_axes else target.global_basis)[axis].normalized()
		if world_axis.is_zero_approx():
			return false
	drag = {"id": id, "target": target, "before": target.transform, "modal": component, "axis": axis,
		"start": point, "last": point, "center": camera.unproject_position(origin), "origin": origin,
		"world_axis": world_axis, "parent_basis": parent_basis, "parent_inverse": parent_inverse}
	active_axis = axis
	return true

## Changes the axis of a modal gesture. The new axis counts the pointer from
## the same start, as if it had been chosen first.
func constrain_modal(axis: int) -> bool:
	if not drag.has("modal"):
		return false
	var target: Node3D = drag.target
	var start: Vector2 = drag.start
	var last: Vector2 = drag.last
	var component: String = drag.modal
	var id: int = drag.id
	var value: Variant = drag.get("value")
	var step: float = drag.get("step", 0.0)
	target.transform = drag.before
	if not begin_modal(target, view_camera, start, id, component, axis):
		return false
	if value != null:
		drag.value = value
	move_drag(last, step)
	return true

## A value typed during a modal gesture: units, degrees or a factor. It
## replaces the pointer until it is erased with `null`.
func type_modal(value: Variant) -> void:
	if not drag.has("modal"):
		return
	if value == null:
		drag.erase("value")
	else:
		drag.value = float(value)
	move_drag(drag.last, drag.get("step", 0.0))

func _move_modal(point: Vector2, step: float) -> void:
	drag.last = point
	drag.step = step
	var before: Transform3D = drag.before
	var next := before
	var axis: int = drag.axis
	var world_axis: Vector3 = drag.world_axis
	var center: Vector2 = drag.center
	var typed := drag.has("value")
	match drag.modal:
		"position":
			var offset := Vector3.ZERO
			if typed:
				# A typed distance without an axis moves along X, as in Blender.
				offset = (world_axis if axis >= 0 else Vector3.RIGHT) * float(drag.value)
			elif axis >= 0:
				# One world unit along the axis covers this much of the screen.
				var screen: Vector2 = view_camera.unproject_position(drag.origin + world_axis) - center
				if screen.length_squared() < 1.0:
					return
				var distance: float = (point - drag.start).dot(screen) / screen.length_squared()
				offset = world_axis * (snappedf(distance, step))
			else:
				var depth: float = -view_camera.to_local(drag.origin).z
				var from := view_camera.project_position(drag.start, depth)
				var to := view_camera.project_position(point, depth)
				offset = to - from
				offset = offset.snapped(Vector3.ONE * step)
			next.origin = before.origin + drag.parent_inverse * offset
		"rotation":
			var angle := 0.0
			if typed:
				angle = deg_to_rad(float(drag.value))
			else:
				if (point - center).length() < 4.0 or (drag.start - center).length() < 4.0:
					return
				var turn: float = angle_difference((drag.start - center).angle(), (point - center).angle())
				# The screen's y points down: a clockwise pointer turns the target
				# clockwise on screen, whichever way the axis faces.
				var facing := signf(world_axis.dot(view_camera.global_basis.z))
				angle = -turn * (facing if facing != 0.0 else 1.0)
				angle = snappedf(angle, deg_to_rad(step))
			next.basis = drag.parent_inverse * Basis(world_axis, angle) * drag.parent_basis * before.basis
		"scale":
			var factor := 1.0
			if typed:
				factor = float(drag.value)
			else:
				var start_distance: float = (drag.start - center).length()
				if start_distance < 4.0:
					return
				factor = (point - center).length() / start_distance
				factor = snappedf(factor, step / 100.0)
			if absf(factor) < 0.001:
				return
			var scale := Vector3.ONE * factor
			if axis >= 0:
				# Scaling one axis follows the node's own axes, like Godot's scale gizmo.
				scale = Vector3.ONE
				scale[axis] = factor
			next.basis = before.basis.scaled_local(scale)
	if next.is_finite():
		drag.target.transform = next

## `step` is in units, degrees or percents, or 0 to move freely.
func move_drag(point: Vector2, step: float) -> void:
	if drag.is_empty():
		return
	if drag.has("modal"):
		_move_modal(point, step)
		return
	if drag.has("plane"):
		_move_plane(point, step)
		return
	var before: Transform3D = drag.before
	var next := before
	var delta: float = (point - drag.point).dot(drag.tangent)
	if absf(delta) > 0.001:
		match drag.mode:
			"position":
				var distance: float = (delta / drag.span) * drag.span_in_space
				distance = snappedf(distance, step)
				next.origin += drag.direction * distance
			"rotation":
				var angle: float = delta / drag.radius
				angle = snappedf(angle, deg_to_rad(step))
				if angle != 0.0:
					var rotation := Basis(drag.axis_vector, angle)
					if drag.global_axes:
						next.basis = _in_parent_space(rotation) * before.basis
					else:
						var scale: Vector3 = drag.start_scale
						var orientation := before.basis.scaled_local(Vector3.ONE / scale)
						next.basis = (orientation * rotation).scaled_local(scale)
			"scale":
				var factor := Vector3.ONE
				var multiplier := exp(clampf(delta / drag.span, -3.0, 3.0))
				if step > 0.0:
					multiplier = maxf(step / 100.0, snappedf(multiplier, step / 100.0))
				factor[drag.axis] = multiplier
				if multiplier != 1.0:
					if drag.global_axes:
						next.basis = _in_parent_space(Basis.from_scale(factor)) * before.basis
					else:
						next.basis = before.basis.scaled_local(factor)
	if next.is_finite():
		drag.target.transform = next

func _in_parent_space(operation: Basis) -> Basis:
	return drag.parent_inverse * operation * drag.parent_basis

func finish(cancel: bool) -> void:
	if cancel:
		drag.target.transform = drag.before
	drag.clear()
	active_axis = -1

func test_handle(axis: int) -> Dictionary:
	if axis >= 3:
		for handle in plane_handles:
			if handle.axis != axis:
				continue
			var anchor: Vector3 = handle.origin + (handle.u + handle.v) * handle.length * (PLANE_NEAR + PLANE_FAR) * 0.5
			var start := view_camera.unproject_position(anchor)
			var hit := _hit(start)
			if not hit.is_empty() and hit.handle.axis == axis:
				var end := view_camera.unproject_position(anchor + (handle.u + handle.v) * 0.45)
				return {"start": [start.x, start.y], "end": [end.x, end.y]}
		return {}
	for handle in handles:
		if handle.axis != axis:
			continue
		var points: PackedVector2Array = handle.points
		for i in points.size() - 1:
			for ratio in [0.7, 0.5, 0.3]:
				var start := points[i].lerp(points[i + 1], ratio)
				var hit := _hit(start)
				if not hit.is_empty() and hit.handle.axis == axis:
					var end: Vector2 = start + hit.tangent * 28.0
					return {"start": [start.x, start.y], "end": [end.x, end.y]}
	return {}
