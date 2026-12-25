extends Node2D
## The points of the selected Path3D or Path2D over the view, with their handles, as
## Godot draws them. Godot itself draws the curves, with its `debug_paths_hint`.

const FIRST := Color(0.2, 1.0, 0.0)
const LAST := Color(1.0, 0.2, 0.0)
const CLOSED := Color(1.0, 0.8, 0.0)
const POINT := Color(1.0, 1.0, 1.0)
const HANDLE := Color(0.75, 0.75, 0.75)
const SPACE_LINE := Color(0.6, 0.6, 0.6)
const FLAT_LINE := Color(0.5, 0.5, 0.5)

var scale_ui := 1.0
var path: Node
var camera: Camera3D
## What was drawn, for the tests.
var drawn := {}

func refresh(node: Node, view: Camera3D) -> void:
	var next: Node = node if (node is Path3D or node is Path2D) and node.is_visible_in_tree() and node.curve else null
	# A freed node equals null: what it left on the view tells the two apart.
	if next == null and drawn.get("points", 0) == 0:
		return
	path = next
	camera = view
	queue_redraw()

func _draw() -> void:
	drawn = {"points": 0, "handles": 0}
	if path == null or not is_instance_valid(path):
		path = null
		return
	if path is Path3D:
		_draw_space(path.curve, path.global_transform)
	else:
		_draw_flat(path.curve, path.get_global_transform_with_canvas())

func _draw_space(curve: Curve3D, transform: Transform3D) -> void:
	var count := curve.point_count
	for index in count:
		var at := transform * curve.get_point_position(index)
		if camera.is_position_behind(at):
			continue
		var color := POINT
		if index == 0:
			color = CLOSED if curve.closed else FIRST
		elif index == count - 1 and not curve.closed:
			color = LAST
		var ends: Array[Vector3] = []
		if index > 0 or curve.closed:
			ends.append(curve.get_point_in(index))
		if index < count - 1 or curve.closed:
			ends.append(curve.get_point_out(index))
		var place := camera.unproject_position(at)
		for end in ends:
			var tip := transform * (curve.get_point_position(index) + end)
			if not end.is_zero_approx() and not camera.is_position_behind(tip):
				_draw_handle(place, camera.unproject_position(tip), SPACE_LINE)
		_draw_point(place, color, true)

func _draw_flat(curve: Curve2D, transform: Transform2D) -> void:
	var count := curve.point_count
	for index in count:
		var place := transform * curve.get_point_position(index)
		var smooth := false
		for end: Vector2 in [curve.get_point_in(index) if index > 0 else Vector2.ZERO, curve.get_point_out(index) if index < count - 1 else Vector2.ZERO]:
			if not end.is_zero_approx():
				smooth = true
				_draw_handle(place, transform * (curve.get_point_position(index) + end), FLAT_LINE)
		_draw_point(place, POINT, smooth)

func _draw_handle(from: Vector2, to: Vector2, color: Color) -> void:
	drawn.handles += 1
	draw_line(from, to, color, maxf(1.0, scale_ui), true)
	draw_circle(to, 4.0 * scale_ui, Color.BLACK, true, -1.0, true)
	draw_circle(to, 3.0 * scale_ui, HANDLE, true, -1.0, true)

## A disk where the curve is smooth, a diamond at a corner.
func _draw_point(at: Vector2, color: Color, smooth: bool) -> void:
	drawn.points += 1
	for ring: Array in [[5.0, Color.BLACK], [3.8, color]]:
		var radius: float = ring[0] * scale_ui
		if smooth:
			draw_circle(at, radius, ring[1], true, -1.0, true)
		else:
			draw_colored_polygon(PackedVector2Array([at + Vector2(0, -radius), at + Vector2(radius, 0), at + Vector2(0, radius), at + Vector2(-radius, 0)]), ring[1])
