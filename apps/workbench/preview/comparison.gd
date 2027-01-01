extends RefCounted
## An older version of the scene, over the scene of today: what was removed or
## has moved shows in red where it was, what is new is outlined in green, and
## what changed in orange. The old scene is held in a view of its own that
## never draws: it only tells where its nodes were.

const COLORS := {"added": Color("5fd38a"), "removed": Color("ff5c5c"), "changed": Color("ffb454")}
const GHOST := Color(1.0, 0.25, 0.25, 0.4)
## The box of a node without a shape, such as a light.
const POINT := 0.5

var engine: Node
var view := SubViewport.new()
## The scene held apart.
var held: Node
## The commit and the file that `held` comes from.
var version := ""
var ghosts := Node3D.new()
var flat := Node2D.new()
var asked: Array = []
## Containers place their children on the next frame.
var waiting := 0
var mesh := ImmediateMesh.new()
var lines := 0
var line_material := StandardMaterial3D.new()
var fill := StandardMaterial3D.new()

func _init(owner: Node) -> void:
	engine = owner
	view.own_world_3d = true
	view.render_target_update_mode = SubViewport.UPDATE_DISABLED
	line_material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	line_material.vertex_color_use_as_albedo = true
	line_material.vertex_color_is_srgb = true
	line_material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	line_material.no_depth_test = true
	line_material.disable_fog = true
	fill.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	fill.albedo_color = GHOST
	fill.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	fill.disable_fog = true

func attach(stage: SubViewport, overlay: CanvasLayer) -> void:
	engine.add_child(view)
	stage.add_child(ghosts)
	overlay.add_child(flat)
	flat.modulate = Color(1.0, 0.45, 0.45, 0.55)

## `file` holds the old scene; empty when the version is the one already held.
func show(payload: Dictionary) -> void:
	clear()
	if str(payload.get("version", "")).is_empty():
		_forget()
		return
	if str(payload.version) != version:
		_forget()
		var packed := ResourceLoader.load(payload.file, "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
		var scene := packed.instantiate() if packed else null
		if not scene:
			engine._report({"kind": "compared", "error": "Godot ne peut pas ouvrir l’ancienne version : la vue ne la montre pas."})
			return
		engine._detach_scripts(scene)
		view.size = Vector2i(int(ProjectSettings.get_setting("display/window/size/viewport_width", 1152)),
			int(ProjectSettings.get_setting("display/window/size/viewport_height", 648)))
		view.add_child(scene)
		held = scene
		version = str(payload.version)
	asked = payload.nodes
	waiting = 2

## What the scene was, and what it is. The marks say what changed from one to the other.
func _before() -> Node:
	return held

func _after() -> Node:
	return engine.world

## Where the marks of a 2D scene go.
func _flat_marks() -> Array[Dictionary]:
	return engine.canvas.marks

func _tell(marks: Array[Dictionary]) -> void:
	engine._report({"kind": "compared", "marks": marks})

func _forget() -> void:
	if held:
		engine._free_scene(held)
	held = null
	version = ""

## The scene of today goes away, with the marks on its nodes.
func clear() -> void:
	waiting = 0
	asked = []
	_flat_marks().clear()
	engine.canvas.queue_redraw()
	for parent: Node in [ghosts, flat]:
		for child in parent.get_children():
			parent.remove_child(child)
			child.free()

## Draws the marks once the old scene is laid out. True when they are new.
func settle() -> bool:
	if waiting == 0:
		return false
	waiting -= 1
	if waiting > 0:
		return false
	var marks: Array[Dictionary] = []
	var old := _before()
	var world := _after()
	mesh = ImmediateMesh.new()
	lines = 0
	var kinds := {}
	for entry: Dictionary in asked:
		kinds[str(entry.new if entry.kind == "added" else entry.old)] = entry.kind
	for entry: Dictionary in asked:
		var kind := str(entry.kind)
		# The box of an added or removed node holds its children.
		if kind != "changed" and _within(str(entry.new if kind == "added" else entry.old), kind, kinds):
			continue
		var before: Node = old.get_node_or_null(NodePath(str(entry.old))) if entry.old != null else null
		var after: Node = world.get_node_or_null(NodePath(str(entry.new))) if entry.new != null else null
		var moved := false
		if before is Node3D or after is Node3D:
			moved = _mark_3d(kind, before as Node3D, after as Node3D)
		elif before is CanvasItem or after is CanvasItem:
			moved = _mark_2d(kind, before as CanvasItem, after as CanvasItem)
		else:
			continue
		marks.append({"path": str(entry.old if after == null else entry.new), "kind": kind, "moved": moved})
	if lines > 0:
		mesh.surface_end()
		var outlines := MeshInstance3D.new()
		outlines.mesh = mesh
		outlines.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		ghosts.add_child(outlines)
	_tell(marks)
	return true

func _within(path: String, kind: String, kinds: Dictionary) -> bool:
	while path.contains("/"):
		path = path.get_base_dir()
		if kinds.get(path) == kind:
			return true
	return false

func _geometries(node: Node, whole: bool) -> Array[Node]:
	var found: Array[Node] = []
	if whole:
		found = node.find_children("*", "GeometryInstance3D", true, false)
		found.append_array(node.find_children("*", "GridMap", true, false))
	if node is GeometryInstance3D or node is GridMap:
		found.append(node)
	return found

## The box around a node, in its own space.
func _box(node: Node3D, whole: bool) -> AABB:
	var box := AABB()
	var found := false
	var inverse := node.global_transform.affine_inverse()
	for shape: Node3D in _geometries(node, whole):
		var part: AABB = inverse * engine._grid_bounds(shape as GridMap) if shape is GridMap \
			else (inverse * shape.global_transform) * (shape as GeometryInstance3D).get_aabb()
		box = box.merge(part) if found else part
		found = true
	return box if found else AABB(Vector3.ONE * POINT * -0.5, Vector3.ONE * POINT)

func _outline(node: Node3D, box: AABB, color: Color) -> void:
	for corner in 8:
		for axis in 3:
			if corner & (1 << axis) == 0:
				_line(node.global_transform * box.get_endpoint(corner), node.global_transform * _across(box, corner, axis), color)

## The corner of a box next to another one along an axis.
func _across(box: AABB, corner: int, axis: int) -> Vector3:
	var point := box.get_endpoint(corner)
	var center := box.get_center()
	point[axis] = 2.0 * center[axis] - point[axis]
	return point

func _line(from: Vector3, to: Vector3, color: Color) -> void:
	if lines == 0:
		mesh.surface_begin(Mesh.PRIMITIVE_LINES, line_material)
	lines += 1
	mesh.surface_set_color(color)
	mesh.surface_add_vertex(from)
	mesh.surface_set_color(color)
	mesh.surface_add_vertex(to)

func _flat_transform(node: Node3D) -> bool:
	return absf(node.global_basis.determinant()) < 0.000001

func _mark_3d(kind: String, before: Node3D, after: Node3D) -> bool:
	if (before and _flat_transform(before)) or (after and _flat_transform(after)):
		return false
	var moved := before == null or after == null or not before.transform.is_equal_approx(after.transform) \
		or not _box(before, false).is_equal_approx(_box(after, false))
	# The whole scene would hide what else changed.
	if after and after != _after():
		_outline(after, _box(after, moved), COLORS[kind])
	if before == null or not moved:
		return false
	var box := _box(before, true)
	_outline(before, box, COLORS.removed)
	if after:
		_line(before.global_transform * box.get_center(), after.global_transform * _box(after, true).get_center(), COLORS.removed)
	for shape in _geometries(before, true):
		var source := shape as MeshInstance3D
		if not source or not source.mesh or not source.is_visible_in_tree():
			continue
		var ghost := MeshInstance3D.new()
		ghost.mesh = source.mesh
		ghost.material_override = fill
		ghost.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		ghosts.add_child(ghost)
		ghost.global_transform = source.global_transform
		# The next image comes before Godot would tell the renderer.
		ghost.force_update_transform()
	return true

func _mark_2d(kind: String, before: CanvasItem, after: CanvasItem) -> bool:
	var canvas: Node2D = engine.canvas
	var moved: bool = before == null or after == null or not before.get_transform().is_equal_approx(after.get_transform()) \
		or not canvas._rect(before).is_equal_approx(canvas._rect(after))
	if after and after != _after():
		_flat_marks().append({"item": after, "color": COLORS[kind]})
	if before == null or not moved:
		return false
	var layer := before.get_canvas_layer_node() != null
	var rect: Rect2 = canvas._rect(before)
	var place := before.get_global_transform_with_canvas() if layer else before.get_global_transform()
	_flat_marks().append({"points": PackedVector2Array([place * rect.position, place * Vector2(rect.end.x, rect.position.y),
		place * rect.end, place * Vector2(rect.position.x, rect.end.y), place * rect.position]), "layer": layer, "color": COLORS.removed})
	if layer or not before.is_visible_in_tree():
		return true
	var holder := Node2D.new()
	holder.transform = place
	flat.add_child(holder)
	var ghost := before.duplicate(0) as CanvasItem
	holder.add_child(ghost)
	if ghost is Control:
		var control := ghost as Control
		control.set_anchors_preset(Control.PRESET_TOP_LEFT)
		control.position = Vector2.ZERO
		control.rotation = 0.0
		control.scale = Vector2.ONE
		control.size = (before as Control).size
	else:
		(ghost as Node2D).transform = Transform2D.IDENTITY
	return true
