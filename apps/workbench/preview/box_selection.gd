extends Node2D
## Draws the marquee and picks meshes by their projected, depth-clipped bounds.

const STROKE := Color(0.48, 0.75, 1.0)

var id := 0
var additive := false
var dragged := false
var origin := Vector2.ZERO
var bounds := Rect2()
var threshold := 5.0

func begin(gesture_id: int, point: Vector2, extend: bool, pixel_scale: float) -> void:
	id = gesture_id
	origin = point
	additive = extend
	threshold = 4.0 * pixel_scale

func move(point: Vector2, extent: Vector2) -> bool:
	dragged = dragged or point.distance_squared_to(origin) >= threshold * threshold
	if not dragged:
		return false
	var end := point.clamp(Vector2.ZERO, extent)
	var next := Rect2(origin, end - origin).abs()
	if bounds == next:
		return false
	bounds = next
	queue_redraw()
	return true

func clear() -> void:
	id = 0
	dragged = false
	bounds = Rect2()
	queue_redraw()

func _draw() -> void:
	if dragged and bounds.has_area():
		draw_rect(bounds, Color(0.35, 0.67, 1.0, 0.24))
		draw_rect(bounds, STROKE, false, 2.0)

func hits(camera: Camera3D, meshes: Array[MeshInstance3D], rect: Rect2) -> Array[Node3D]:
	var found: Array[Node3D] = []
	if not rect.has_area():
		return found
	var camera_pose := camera.get_camera_transform()
	var world_to_view := camera_pose.affine_inverse()
	var corners := PackedVector2Array([rect.position, Vector2(rect.end.x, rect.position.y),
		rect.end, Vector2(rect.position.x, rect.end.y)])
	for mesh in meshes:
		if not mesh.mesh or not mesh.is_visible_in_tree() or (mesh.layers & camera.cull_mask) == 0 or not mesh.global_transform.is_finite():
			continue
		var points := _projected_bounds(camera, camera_pose, world_to_view * mesh.global_transform, mesh.get_aabb())
		if _overlaps(points, rect, corners):
			found.append(mesh)
	return found

func _projected_bounds(camera: Camera3D, camera_pose: Transform3D, mesh_to_view: Transform3D, box: AABB) -> PackedVector2Array:
	var vertices := PackedVector3Array()
	var points := PackedVector2Array()
	var near_z := -camera.near
	var far_z := -camera.far
	var min_z := INF
	var max_z := -INF
	for i in 8:
		var vertex := mesh_to_view * box.get_endpoint(i)
		vertices.append(vertex)
		min_z = minf(min_z, vertex.z)
		max_z = maxf(max_z, vertex.z)
		if vertex.z >= far_z and vertex.z <= near_z:
			points.append(camera.unproject_position(camera_pose * vertex))
	if points.size() == 8 or min_z > near_z or max_z < far_z:
		return points
	# Keep the edge intersections so a box crossing the near plane remains selectable.
	for i in 8:
		var from := vertices[i]
		for bit in [1, 2, 4]:
			var neighbor: int = i ^ bit
			if neighbor <= i:
				continue
			var to := vertices[neighbor]
			for z in [near_z, far_z]:
				if (from.z < z and to.z > z) or (from.z > z and to.z < z):
					var clipped := from.lerp(to, (z - from.z) / (to.z - from.z))
					points.append(camera.unproject_position(camera_pose * clipped))
	return points

func _overlaps(points: PackedVector2Array, rect: Rect2, corners: PackedVector2Array) -> bool:
	if points.is_empty():
		return false
	var projected := Rect2(points[0], Vector2.ZERO)
	for point in points:
		if not point.is_finite():
			return false
		if rect.has_point(point):
			return true
		projected = projected.expand(point)
	if not rect.intersects(projected, true):
		return false
	var hull := Geometry2D.convex_hull(points)
	for corner in corners:
		if Geometry2D.is_point_in_polygon(corner, hull):
			return true
	for i in hull.size() - 1:
		for edge in 4:
			if Geometry2D.segment_intersects_segment(hull[i], hull[i + 1], corners[edge], corners[(edge + 1) % 4]) != null:
				return true
	return false
