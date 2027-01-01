extends Node2D
## The editor's 2D view. Its transform and selection are preview state only.

var selected: Array[String] = []
var viewport: SubViewport
var scene: Node
var center := Vector2.ZERO
var magnification := 1.0
var frame_on_resize := false
var tool := "position"
## The cells of the selected node are being painted: its handles are away.
var painting := false
## The selected node has points to drag, such as a shape: it keeps those only.
var shaped := false
var pixel_scale := 2.0
var inherited: Dictionary = {}
var inherited_root := false
var gesture: Dictionary = {}
## The switches and the steps the host chose, as `CanvasSnapping` names them.
var snap: Dictionary = {}
## The lines of the smart snap being followed: an x, then a y, or null.
var snap_lines: Array = [null, null]
var marquee := Rect2()
## What a comparison outlines: an item of the scene, or where one was.
var marks: Array[Dictionary] = []

const ANCHORS := ["anchor_left", "anchor_top", "anchor_right", "anchor_bottom"]
const OFFSETS := ["offset_left", "offset_top", "offset_right", "offset_bottom"]
const OUTLINE := Color("ff9d59")
const ANCHOR_COLOR := Color("65dfcc")
# Godot's colors of its 2D view.
const AXES: Array[Color] = [Color(0.96, 0.2, 0.32, 0.75), Color(0.53, 0.84, 0.01, 0.75)]
const SCREEN_COLOR := Color(0.4, 0.4, 1.0, 0.4)
const GRID_COLOR := Color(1.0, 1.0, 1.0, 0.07)
const SNAP_COLOR := Color(0.9, 0.1, 0.1)
const MARQUEE_COLOR := Color(0.48, 0.75, 1.0)
## The keys of a gesture.
const COMMAND := 1
const SHIFT := 2
const ALT := 4
## The sides a resize handle holds on each axis, from the top left, clockwise: 0, 1, or -1 for none.
const HELD: Array[Vector2i] = [Vector2i(0, 0), Vector2i(-1, 0), Vector2i(1, 0), Vector2i(1, -1), Vector2i(1, 1), Vector2i(-1, 1), Vector2i(0, 1), Vector2i(0, -1)]
const HANDLE := 5.0

func open(view: SubViewport, root: Node, state: Variant) -> void:
	viewport = view
	scene = root
	if state is Vector3:
		frame_on_resize = false
		center = Vector2(state.x, state.y)
		magnification = state.z
		resize()
	else:
		frame_on_resize = true
		frame()

func close() -> void:
	gesture.clear()
	viewport = null
	scene = null
	clear_selection()
	frame_on_resize = false

func clear_selection() -> void:
	selected.clear()

func view_state() -> Vector3:
	return Vector3(center.x, center.y, magnification)

func resize() -> void:
	if frame_on_resize:
		frame()
	else:
		_update_view()

func pan(delta: Vector2) -> void:
	center -= delta / magnification
	_update_view()

func zoom_at(factor: float, point: Vector2) -> void:
	var relative := point - Vector2(viewport.size) * 0.5
	var anchor := center + relative / magnification
	magnification = clampf(magnification * factor, 0.05, 32.0)
	center = anchor - relative / magnification
	_update_view()

func _update_view() -> void:
	viewport.canvas_transform = Transform2D(Vector2(magnification, 0), Vector2(0, magnification),
		Vector2(viewport.size) * 0.5 - center * magnification)
	queue_redraw()

func frame() -> void:
	if viewport.size.x < 32 or viewport.size.y < 32:
		return
	frame_on_resize = false
	var bounds := Rect2()
	var found := false
	var items := _items()
	if not selected.is_empty():
		items = items.filter(func(item: CanvasItem) -> bool: return selected.has(str(scene.get_path_to(item))))
	for item in items:
		if not item.is_visible_in_tree() or item.get_canvas_layer_node() != null:
			continue
		var area := item.get_global_transform() * _rect(item)
		bounds = bounds.merge(area) if found else area
		found = true
	center = bounds.get_center() if found else Vector2.ZERO
	var room := Vector2(viewport.size) * 0.8
	var extent := bounds.size.max(Vector2(96, 96))
	magnification = clampf(minf(2.0, minf(room.x / extent.x, room.y / extent.y)), 0.05, 32.0)
	_update_view()

func _items() -> Array[CanvasItem]:
	var items: Array[CanvasItem] = []
	_collect(scene, items)
	return items

func _collect(node: Node, items: Array[CanvasItem]) -> void:
	if node is CanvasItem:
		items.append(node)
	for child in node.get_children():
		_collect(child, items)

## Godot's own rectangle of a node, or a small one around a node without any.
func _rect(item: CanvasItem) -> Rect2:
	if item is TileMapLayer and item.tile_set and item.get_used_rect().has_area():
		var used: Rect2i = item.get_used_rect()
		var room := Vector2(item.tile_set.tile_size) / 2.0
		var bounds := Rect2(item.map_to_local(used.position), Vector2.ZERO)
		for corner: Vector2i in [used.end - Vector2i.ONE, Vector2i(used.end.x - 1, used.position.y), Vector2i(used.position.x, used.end.y - 1)]:
			bounds = bounds.expand(item.map_to_local(corner))
		return bounds.grow_individual(room.x, room.y, room.x, room.y)
	if item._edit_use_rect():
		return item._edit_get_rect()
	return Rect2(-Vector2.ONE * 5, Vector2.ONE * 10)

## The topmost node under a point, as Godot chooses it: by what it draws, then
## by its layer and its z-index, then by the order of the tree.
func pick(point: Vector2) -> String:
	var items := _items()
	items.reverse()
	var found: CanvasItem = null
	var height := -INF
	for item in items:
		var transform := item.get_global_transform_with_canvas()
		if not item.is_visible_in_tree() or transform.determinant() == 0.0:
			continue
		var inverse := transform.affine_inverse()
		var reach := inverse.basis_xform(Vector2(8.0 * pixel_scale, 0)).length()
		if not _is_hit(item, inverse * point, reach):
			continue
		var owner := _editable(item)
		if owner and _height(item) > height:
			found = owner
			height = _height(item)
	return str(scene.get_path_to(found)) if found else ""

## The node a click in the view selects: the instance rather than what is inside,
## a group rather than its children, and nothing that is locked.
func _editable(item: CanvasItem) -> CanvasItem:
	var node: Node = item
	while node and node != scene and node.owner != scene and not (node.owner and scene.is_editable_instance(node.owner)):
		node = node.owner if node.owner else node.get_parent()
	var chosen := node
	while node:
		if node is CanvasItem and node.has_meta("_edit_group_"):
			chosen = node
		node = node.get_parent() if node != scene else null
	return null if chosen == null or chosen.has_meta("_edit_lock_") else chosen as CanvasItem

func _height(item: CanvasItem) -> float:
	var layer := item.get_canvas_layer_node()
	var z := item.z_index
	while item.z_as_relative and item.get_parent() is CanvasItem:
		item = item.get_parent()
		z += item.z_index
	return (layer.layer if layer else 0) * 10000.0 + z

## Whether a node draws something at a point of its own space.
func _is_hit(item: CanvasItem, point: Vector2, reach: float) -> bool:
	if item is Sprite2D and item.texture:
		return item.is_pixel_opaque(point)
	if item is Polygon2D and item.polygon.size() > 2:
		return Geometry2D.is_point_in_polygon(point - item.offset, item.polygon)
	if item is CollisionPolygon2D and item.polygon.size() > 2:
		return Geometry2D.is_point_in_polygon(point, item.polygon)
	if item is LightOccluder2D and item.occluder and item.occluder.polygon.size() > 1:
		var outline: PackedVector2Array = item.occluder.polygon
		return Geometry2D.is_point_in_polygon(point, outline) if item.occluder.closed else _is_near(outline, point, reach)
	if item is Line2D and item.points.size() > 1:
		return _is_near(item.points, point, item.width / 2.0 + reach)
	if item is Path2D and item.curve and item.curve.point_count > 1:
		return _is_near(item.curve.tessellate(), point, reach)
	if item is CollisionShape2D and item.shape:
		var tip := CircleShape2D.new()
		tip.radius = reach / 8.0
		return item.shape.collide(Transform2D.IDENTITY, tip, Transform2D(0.0, point))
	if item is TileMapLayer:
		return _rect(item).has_point(point) and _has_cell(item, point)
	if item._edit_use_rect():
		return item._edit_get_rect().has_point(point)
	return point.length() < reach

func _is_near(line: PackedVector2Array, point: Vector2, reach: float) -> bool:
	for index in line.size() - 1:
		if Geometry2D.get_closest_point_to_segment(point, line[index], line[index + 1]).distance_to(point) <= reach:
			return true
	return false

## The nodes entirely inside a rectangle of the view. The root stays out: it holds them all.
func inside(area: Rect2) -> Array[String]:
	var found: Array[String] = []
	for item in _items():
		if item == scene or not item.is_visible_in_tree() or _editable(item) != item:
			continue
		var points := _corners(item) if item._edit_use_rect() or item is TileMapLayer \
			else PackedVector2Array([item.get_global_transform_with_canvas().origin])
		var held := true
		for point in points:
			held = held and area.has_point(point)
		if held:
			found.append(str(scene.get_path_to(item)))
	return found

## A click between the tiles goes to what is behind them.
func _has_cell(layer: TileMapLayer, point: Vector2) -> bool:
	return not layer.get_used_rect().has_area() or layer.get_cell_source_id(layer.local_to_map(point)) >= 0

func can_transform(item: CanvasItem) -> bool:
	return item != null and (item == scene or item.owner == scene) and not inherited.has(str(scene.get_path_to(item))) \
		and not (item == scene and inherited_root) and not (item is Control and item.get_parent() is Container) \
		and not item.get_meta("_edit_lock_", false)

## The selected nodes a gesture moves. A node follows the selected parent it has.
func _movable() -> Array[CanvasItem]:
	var found: Array[CanvasItem] = []
	if painting:
		return found
	for path in selected:
		var item := scene.get_node_or_null(NodePath(path)) as CanvasItem
		if not can_transform(item) or not item.is_visible_in_tree() or item.get_transform().determinant() == 0.0:
			continue
		var parent := item.get_parent()
		while parent and not selected.has(str(scene.get_path_to(parent))):
			parent = parent.get_parent() if parent != scene else null
		if not parent:
			found.append(item)
	return found

## The node that has the handles: the first one of the selection.
func _selected_item() -> CanvasItem:
	var items := _movable()
	return null if items.is_empty() or (tool == "anchors" and items.size() > 1) else items[0]

## The node that is alone in the selection.
func single() -> Node:
	return scene.get_node_or_null(NodePath(selected[0])) if selected.size() == 1 else null

## From a node to the canvas, where the grid and the guides are.
func _to_canvas(item: CanvasItem) -> Transform2D:
	return viewport.canvas_transform.affine_inverse() * item.get_global_transform_with_canvas()

func _parent_transform(item: CanvasItem) -> Transform2D:
	return item.get_global_transform_with_canvas() * item.get_transform().affine_inverse()

func _handles(item: CanvasItem) -> PackedVector2Array:
	if not item or item.get_transform().determinant() == 0.0:
		return PackedVector2Array()
	var transform := item.get_global_transform_with_canvas()
	if tool == "anchors" and item is Control:
		var parent := _parent_transform(item)
		var size: Vector2 = item.get_parent_area_size()
		if size.x <= 0 or size.y <= 0:
			return PackedVector2Array()
		var separation := Vector2(8, 8) * pixel_scale
		return PackedVector2Array([
			parent * (Vector2(item.anchor_left, item.anchor_top) * size) - separation,
			parent * (Vector2(item.anchor_right, item.anchor_bottom) * size) + separation])
	var pivot: Vector2 = transform * (item.pivot_offset if item is Control else Vector2.ZERO)
	if tool == "rotation":
		return PackedVector2Array([pivot + Vector2.UP * 30 * pixel_scale])
	if tool == "scale":
		return PackedVector2Array([transform * item.size if item is Control else pivot + Vector2.RIGHT * 30 * pixel_scale])
	return PackedVector2Array()

func hit_handle(point: Vector2) -> int:
	var handles := _handles(_selected_item())
	for index in handles.size():
		if point.distance_to(handles[index]) <= 8.0 * pixel_scale:
			return index
	return -1

## The node with handles around it: alone in the selection, with a rectangle of its own.
func _resizable() -> CanvasItem:
	if tool != "position" or shaped or selected.size() != 1:
		return null
	var items := _movable()
	return items[0] if not items.is_empty() and items[0]._edit_use_rect() and items[0]._edit_get_rect().has_area() else null

## The handles around a node, outside its corners and its sides, as Godot places them.
func _side_handles(item: CanvasItem) -> PackedVector2Array:
	var places := PackedVector2Array()
	if item:
		var corners := _corners(item)
		for index in 4:
			var corner := corners[index]
			var next := corners[(index + 1) % 4]
			var out := ((corner - corners[(index + 3) % 4]).normalized() + (corner - next).normalized()).normalized()
			places.append(corner + out * HANDLE * pixel_scale)
			# Out of the node, even when it is mirrored.
			var side := (corner + next) / 2.0
			var away := (next - corner).orthogonal().normalized()
			if away.dot(side - (corners[0] + corners[2]) / 2.0) < 0.0:
				away = -away
			places.append(side + away * HANDLE * pixel_scale)
	return places

## The handle around the selected node under a point, or -1.
func hit_side(point: Vector2) -> int:
	var places := _side_handles(_resizable())
	for index in places.size():
		if point.distance_to(places[index]) < HANDLE * 1.5 * pixel_scale:
			return index
	return -1

func start_resize(point: Vector2, handle: int) -> void:
	var item := _resizable()
	var names: Array = OFFSETS if item is Control else ["position", "scale"]
	if item is Sprite2D and changes_region(item):
		names = ["position", "region_rect"]
	var values := {}
	for name: String in names:
		values[name] = item.get(name)
	var canvas := _to_canvas(item)
	gesture = {"items": [{"item": item, "before": values, "canvas": canvas, "rect": item._edit_get_rect()}], "tool": "resize", "start": point,
		"handle": handle, "moved": false, "from": canvas * item._edit_get_rect().position}

## Whether the handles change the region of a sprite instead of its scale. As in
## Godot, one cut in frames keeps its region.
func changes_region(item: Sprite2D) -> bool:
	return snap.get("region", false) and item.region_enabled and item.hframes == 1 and item.vframes == 1

## The rectangle of the node follows the pointer by one side or two. ⇧ keeps its shape, ⌥ its middle.
func _resize_item(delta: Vector2, keys: int) -> void:
	var kept: Dictionary = gesture.items[0]
	var item: CanvasItem = kept.item
	var canvas: Transform2D = kept.canvas
	var rect: Rect2 = kept.rect
	var held := HELD[gesture.handle]
	for name: String in kept.before:
		item.set(name, kept.before[name])
	var least: Vector2 = item.get_combined_minimum_size() if item is Control else rect.size * 0.01
	var sides: Array[Vector2] = [rect.position, rect.end]
	var middle := rect.get_center()
	var control := item as Control
	for side in 2:
		if held.x != side and held.y != side:
			continue
		# ⇧ has another meaning here than the steps of a move.
		var to: Vector2 = canvas.affine_inverse() * _snapped(canvas * sides[side] + delta, keys & ~SHIFT, control)
		for axis in 2:
			if held[axis] == side:
				var room := least[axis] / 2.0 if keys & ALT else least[axis]
				var still: float = middle[axis] if keys & ALT else sides[1 - side][axis]
				to[axis] = maxf(to[axis], still + room) if side == 1 else minf(to[axis], still - room)
				sides[side][axis] = to[axis]
	if keys & SHIFT:
		var shares := (sides[1] - sides[0]) / rect.size
		# A corner follows its longer side; a side takes the other along.
		var share: float = shares.x if held.y < 0 or (held.x >= 0 and rect.size.x >= rect.size.y) else shares.y
		for axis in 2:
			var length := rect.size[axis] * share
			if held[axis] == 0:
				sides[0][axis] = sides[1][axis] - length
			else:
				sides[1][axis] = sides[0][axis] + length
	if keys & ALT:
		for axis in 2:
			if held[axis] >= 0:
				sides[1 - held[axis]][axis] = 2.0 * middle[axis] - sides[held[axis]][axis]
	var wanted := Rect2(sides[0], sides[1] - sides[0])
	if kept.before.has("region_rect"):
		_resize_region(item, rect, wanted, held)
	else:
		item._edit_set_rect(wanted)

## The region grows from its corner, by whole pixels, and the sprite moves to
## keep the other side in place.
func _resize_region(sprite: Sprite2D, rect: Rect2, wanted: Rect2, held: Vector2i) -> void:
	var size := wanted.size.round().max(Vector2.ONE)
	var place := wanted.position
	for axis in 2:
		if held[axis] == 0 and is_equal_approx(wanted.end[axis], rect.end[axis]):
			place[axis] = rect.end[axis] - size[axis]
	sprite.region_rect = Rect2(sprite.region_rect.position, size)
	sprite.position += sprite.get_transform().basis_xform(place - sprite._edit_get_rect().position)

func start_gesture(point: Vector2, handle: int) -> void:
	var items := _movable()
	if items.is_empty() or (tool == "anchors" and not items[0] is Control):
		return
	var kept: Array[Dictionary] = []
	for item in items:
		var parent := _to_canvas(item) * item.get_transform().affine_inverse()
		if parent.determinant() == 0.0 or (tool == "anchors" and item != items[0]):
			continue
		var names := [tool]
		if item is Control and tool != "rotation":
			names = ANCHORS + OFFSETS if tool == "anchors" else OFFSETS
		var values := {}
		for name: String in names:
			values[name] = item.get(name)
		kept.append({"item": item, "before": values, "position": item.position, "canvas": _to_canvas(item),
			"size": item.size if item is Control else Vector2.ZERO, "parent": parent})
	if kept.is_empty():
		return
	var first: Dictionary = kept[0]
	var pivot: Vector2 = first.canvas * (first.item.pivot_offset if first.item is Control else Vector2.ZERO)
	var from: Vector2 = first.parent * first.position
	if kept.size() > 1:
		from = _bounds(items).position
	gesture = {"items": kept, "tool": tool, "start": point, "handle": handle, "moved": false, "pivot": pivot, "from": from}

## What holds these nodes, on the canvas.
func _bounds(items: Array[CanvasItem]) -> Rect2:
	var bounds := _to_canvas(items[0]) * _rect(items[0])
	for item in items:
		bounds = bounds.merge(_to_canvas(item) * _rect(item))
	return bounds

func gesture_items() -> Array:
	return gesture.get("items", [])

func move_gesture(point: Vector2, keys: int) -> void:
	if gesture.has("box"):
		_move_box(point)
		return
	if gesture.is_empty():
		return
	var start: Vector2 = gesture.start
	if not gesture.moved and point.distance_to(start) < 3.0 * pixel_scale:
		return
	gesture.moved = true
	snap_lines = [null, null]
	var to_canvas := viewport.canvas_transform.affine_inverse()
	var delta := to_canvas.basis_xform(point - start)
	match str(gesture.tool):
		"position":
			_move_items(delta, keys)
		"rotation":
			_turn_items((to_canvas * start - gesture.pivot).angle_to(to_canvas * point - gesture.pivot), keys)
		"scale":
			_scale_items(to_canvas * start, delta, keys)
		"resize":
			_resize_item(delta, keys)
		"anchors":
			var kept: Dictionary = gesture.items[0]
			_move_anchors(kept, kept.parent.affine_inverse().basis_xform(delta), keys & SHIFT != 0)
	queue_redraw()

## ⇧ alone follows the steps in the Workbench interface.
func _forced(keys: int) -> bool:
	return keys & SHIFT != 0 and not snap.get("godot", false)

func _move_items(delta: Vector2, keys: int) -> void:
	var from: Vector2 = gesture.from
	var to := _snapped(from + delta, keys)
	if keys & SHIFT != 0 and snap.get("godot", false):
		if absf(to.x - from.x) > absf(to.y - from.y):
			to.y = from.y
		else:
			to.x = from.x
	for kept: Dictionary in gesture.items:
		kept.item.position = kept.position + kept.parent.affine_inverse().basis_xform(to - from).snapped(Vector2(0.01, 0.01))

func _turn_items(angle: float, keys: int) -> void:
	var step := deg_to_rad(snap.get("rotation_step", 15.0))
	var stepped: bool = step > 0.0 and ((snap.get("smart", false) or snap.get("rotation", false)) != (keys & COMMAND != 0) or _forced(keys))
	var offset := deg_to_rad(snap.get("rotation_offset", 0.0))
	for kept: Dictionary in gesture.items:
		var turn := -angle if kept.parent.determinant() < 0.0 else angle
		var before: float = kept.before.rotation
		if not stepped:
			kept.item.rotation = before + turn
		elif snap.get("relative", false):
			kept.item.rotation = before + snappedf(turn, step)
		else:
			kept.item.rotation = snappedf(before + turn - offset, step) + offset

func _scale_items(start: Vector2, delta: Vector2, keys: int) -> void:
	var first: Dictionary = gesture.items[0]
	var direction: Vector2 = start - gesture.pivot
	var ratio := maxf(0.05, (direction + delta).dot(direction) / direction.length_squared()) if direction != Vector2.ZERO else 1.0
	if first.item is Control:
		# Its corner follows the pointer, and may meet the grid or another node.
		var corner: Vector2 = first.canvas * first.size
		delta = _snapped(corner + delta, keys, first.item) - corner
	var step: float = snap.get("scale_step", 0.1)
	var stepped: bool = (snap.get("scale", false) and keys & COMMAND == 0) or _forced(keys)
	for kept: Dictionary in gesture.items:
		if kept.item is Control:
			var added: Vector2 = kept.canvas.affine_inverse().basis_xform(delta).snapped(Vector2(0.01, 0.01))
			kept.item.size = (kept.size + added).max(kept.item.get_combined_minimum_size())
			continue
		var before: Vector2 = kept.before.scale
		if not stepped:
			kept.item.scale = before * ratio
		elif snap.get("relative", false):
			kept.item.scale = before * maxf(step, snappedf(ratio, step))
		else:
			var scaled := before * ratio
			for axis in 2:
				scaled[axis] = signf(before[axis]) * maxf(step, snappedf(absf(scaled[axis]), step))
			kept.item.scale = scaled

## Where a point of the canvas goes, as Godot's `snap_point` decides: to the
## closest side in reach of another node, or to the grid when it is closer, then to the pixel.
## `resized` is the Control whose corner this is: it may also meet its parent and its anchors.
func _snapped(point: Vector2, keys: int, resized: Control = null) -> Vector2:
	var best: Array = [null, null]
	if snap.get("smart", false) != (keys & COMMAND != 0):
		var straight := not resized or is_zero_approx(_to_canvas(resized).get_rotation())
		if resized and straight:
			var parent := _to_canvas(resized) * resized.get_transform().affine_inverse()
			var size := resized.get_parent_area_size()
			if snap.get("parent", true):
				for part: float in [0.0, 0.5, 1.0]:
					_offer(best, point, parent * (size * part))
			if snap.get("anchors", true):
				_offer(best, point, parent * (size * Vector2(resized.anchor_left, resized.anchor_top)))
				_offer(best, point, parent * (size * Vector2(resized.anchor_right, resized.anchor_bottom)))
		if snap.get("others", true) and straight:
			for item in _items():
				if not item.is_visible_in_tree() or _is_moved(item):
					continue
				var canvas := _to_canvas(item)
				if not is_zero_approx(angle_difference(0.0, canvas.get_rotation())):
					continue
				if item._edit_use_rect():
					var rect := item._edit_get_rect()
					_offer(best, point, canvas * rect.position)
					_offer(best, point, canvas * rect.end)
				else:
					_offer(best, point, canvas.origin)
	snap_lines = best.duplicate()
	var result := point
	for axis in 2:
		if snap.get("grid", false) or _forced(keys):
			var step := maxf(0.001, float(snap.get("step", [8.0, 8.0])[axis]))
			var offset: float = gesture.from[axis] if snap.get("relative", false) else float(snap.get("offset", [0.0, 0.0])[axis])
			var line := snappedf(point[axis] - offset, step) + offset
			if best[axis] == null or absf(line - point[axis]) <= absf(best[axis] - point[axis]):
				best[axis] = line
				snap_lines[axis] = null
		if best[axis] != null:
			result[axis] = best[axis]
	return result.round() if snap.get("pixel", false) else result

## Keeps the closest coordinates, when they are within ten points of the pointer.
func _offer(best: Array, point: Vector2, target: Vector2) -> void:
	for axis in 2:
		var distance := absf(point[axis] - target[axis])
		if distance < 10.0 * pixel_scale / magnification and (best[axis] == null or distance < absf(point[axis] - best[axis])):
			best[axis] = target[axis]

## Where a handle of `item` goes on the canvas for this place of the pointer, with the magnet.
func snap_handle(point: Vector2, keys: int, from: Vector2, item: CanvasItem) -> Vector2:
	gesture = {"from": from, "items": [{"item": item}]}
	var place := _snapped(viewport.canvas_transform.affine_inverse() * point, keys)
	gesture = {}
	queue_redraw()
	return place

func end_handle() -> void:
	snap_lines = [null, null]
	queue_redraw()

func _is_moved(item: CanvasItem) -> bool:
	for kept: Dictionary in gesture.items:
		if kept.item == item or kept.item.is_ancestor_of(item):
			return true
	return false

## A drag from an empty place, or with ⇧ from anywhere: `under` is the node clicked, for a mere click.
func start_box(point: Vector2, additive: bool, under: String) -> void:
	gesture = {"box": true, "start": point, "moved": false, "additive": additive, "under": under}

func _move_box(point: Vector2) -> void:
	gesture.moved = gesture.moved or point.distance_to(gesture.start) >= 4.0 * pixel_scale
	if gesture.moved:
		var end := point.clamp(Vector2.ZERO, Vector2(viewport.size))
		marquee = Rect2(gesture.start, end - gesture.start).abs()
		queue_redraw()

func _move_anchors(kept: Dictionary, delta: Vector2, stepped: bool) -> void:
	var control: Control = kept.item
	var size := control.get_parent_area_size()
	if size.x <= 0 or size.y <= 0:
		return
	var original: Dictionary = kept.before
	var sides := [SIDE_LEFT, SIDE_TOP] if gesture.handle == 0 else [SIDE_RIGHT, SIDE_BOTTOM]
	for axis in 2:
		var side: int = sides[axis]
		var previous := float(original[ANCHORS[side]])
		var anchor := clampf(snappedf(previous + delta[axis] / size[axis], 0.05 if stepped else 0.001), 0.0, 1.0)
		control.set_anchor(side, anchor, false, false)
		control.set_offset(side, float(original[OFFSETS[side]]) + (previous - control.get_anchor(side)) * size[axis])

func restore_gesture() -> void:
	if gesture.get("moved", false):
		for kept: Dictionary in gesture_items():
			var item: CanvasItem = kept.item
			var original: Dictionary = kept.before
			if item is Control and gesture.tool == "anchors":
				for side in ANCHORS.size():
					item.set_anchor(side, original[ANCHORS[side]], true, true)
			for name: String in original:
				if not name in ANCHORS:
					item.set(name, original[name])
	gesture.clear()
	marquee = Rect2()
	snap_lines = [null, null]
	queue_redraw()

## A disc with a white edge, as Godot's. The region has another color.
func _draw_side_handles() -> void:
	var item := _resizable()
	var color := ANCHOR_COLOR if item is Sprite2D and changes_region(item) else Color("ff5f5f")
	for place in _side_handles(item):
		draw_circle(place, HANDLE * pixel_scale, Color(0, 0, 0, 0.3), true, -1.0, true)
		draw_circle(place, 4.0 * pixel_scale, Color.WHITE, true, -1.0, true)
		draw_circle(place, 3.0 * pixel_scale, color, true, -1.0, true)

func _draw_handles() -> void:
	_draw_side_handles()
	var item := _selected_item()
	var handles := _handles(item)
	if handles.is_empty():
		return
	if tool == "anchors" and item is Control:
		var parent := _parent_transform(item)
		var size: Vector2 = item.get_parent_area_size()
		draw_polyline(PackedVector2Array([parent * Vector2.ZERO, parent * Vector2(size.x, 0),
			parent * size, parent * Vector2(0, size.y), parent * Vector2.ZERO]), Color(0.4, 0.9, 0.8, 0.55), 1.0, true)
		var anchors := [Vector2(item.anchor_left, item.anchor_top), Vector2(item.anchor_right, item.anchor_bottom)]
		for index in handles.size():
			draw_line(parent * (anchors[index] * size), handles[index], ANCHOR_COLOR, 1.0, true)
	elif tool == "rotation" or (tool == "scale" and item is Node2D):
		var pivot: Vector2 = item.get_global_transform_with_canvas() * (item.pivot_offset if item is Control else Vector2.ZERO)
		draw_line(pivot, handles[0], OUTLINE, 1.0, true)
	for handle in handles:
		var radius := 3.5 * pixel_scale
		var square := Rect2(handle - Vector2.ONE * radius, Vector2.ONE * radius * 2.0)
		draw_rect(square, ANCHOR_COLOR if tool == "anchors" else OUTLINE)
		draw_rect(square, Color("17242a"), false, 1.0)

func _corners(item: CanvasItem) -> PackedVector2Array:
	var rect := _rect(item)
	var t := item.get_global_transform_with_canvas()
	return PackedVector2Array([
		t * rect.position, t * Vector2(rect.end.x, rect.position.y), t * rect.end,
		t * Vector2(rect.position.x, rect.end.y), t * rect.position])

func _draw() -> void:
	if not is_instance_valid(scene):
		return
	var size := Vector2(viewport.size)
	if snap.get("visible", false):
		_draw_grid(size)
	_draw_across(1, 0.0, AXES[0])
	_draw_across(0, 0.0, AXES[1])
	draw_rect(viewport.canvas_transform * Rect2(Vector2.ZERO, Vector2(
		ProjectSettings.get_setting("display/window/size/viewport_width", 1152),
		ProjectSettings.get_setting("display/window/size/viewport_height", 648))), SCREEN_COLOR, false)
	draw_marks(self, marks)
	for path in selected:
		var item := scene.get_node_or_null(NodePath(path)) as CanvasItem
		if not item or not item.is_visible_in_tree():
			continue
		draw_polyline(_corners(item), OUTLINE, 2.0, true)
	_draw_handles()
	for axis in 2:
		if snap_lines[axis] != null:
			_draw_across(axis, snap_lines[axis], SNAP_COLOR)
	if marquee.has_area():
		draw_rect(marquee, Color(MARQUEE_COLOR, 0.24))
		draw_rect(marquee, MARQUEE_COLOR, false, 2.0)

## The marks of a comparison, on this view or on that of a proposal: both move together.
func draw_marks(on: Node2D, drawn: Array[Dictionary]) -> void:
	for mark in drawn:
		var points: PackedVector2Array = _corners(mark.item) if mark.has("item") and is_instance_valid(mark.item) \
			else (PackedVector2Array() if mark.has("item") else (mark.points if mark.layer else viewport.canvas_transform * (mark.points as PackedVector2Array)))
		if not points.is_empty():
			on.draw_polyline(points, mark.color, 2.0, true)

## A line across the view, where one coordinate of the canvas has this value.
func _draw_across(axis: int, value: float, color: Color) -> void:
	var place := (viewport.canvas_transform * (Vector2.ONE * value))[axis]
	var size := Vector2(viewport.size)
	if place >= 0 and place < size[axis]:
		draw_line(Vector2(place, 0) if axis == 0 else Vector2(0, place), Vector2(place, size.y) if axis == 0 else Vector2(size.x, place), color)

func _draw_grid(size: Vector2) -> void:
	var from := viewport.canvas_transform.affine_inverse() * Vector2.ZERO
	var lines := [PackedVector2Array(), PackedVector2Array()]
	var movable := _movable()
	for axis in 2:
		var step := maxf(0.001, float(snap.step[axis]))
		var every := maxi(1, int(snap.primary[axis]))
		# Lines too close to be told apart leave only the strong ones.
		var stride := 1
		while step * stride * magnification < 4.0 * pixel_scale:
			stride *= maxi(2, every)
		var offset: float = _bounds(movable).position[axis] if snap.relative and not movable.is_empty() else float(snap.offset[axis])
		var cell := ceili((from[axis] - offset) / (step * stride)) * stride
		while true:
			var place := (cell * step + offset - from[axis]) * magnification
			if place >= size[axis]:
				break
			var end := Vector2(place, size.y) if axis == 0 else Vector2(size.x, place)
			lines[1 if every > 1 and cell % every == 0 else 0].append_array([Vector2(place, 0) if axis == 0 else Vector2(0, place), end])
			cell += stride
	for strong in 2:
		if not lines[strong].is_empty():
			draw_multiline(lines[strong], Color(GRID_COLOR, GRID_COLOR.a * (2.5 if strong else 1.0)))
