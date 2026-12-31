extends Node
## A disposable Godot process renders the project. The host owns the source file.

const CopyEffect = preload("copy_effect.gd")
const Gizmo = preload("gizmo.gd")
const BoxSelection = preload("box_selection.gd")
const GroupTransform = preload("group_transform.gd")
const CanvasPreview = preload("canvas_preview.gd")
const ResourcePreview = preload("resource_preview.gd")
const Ramps = preload("ramps.gd")
const LiveValue = preload("live_value.gd")
const NumberRange = preload("number_range.gd")
const CellPainter = preload("cell_painter.gd")
const TileSetEditor = preload("tile_set_editor.gd")
const SpriteFramesView = preload("sprite_frames.gd")
const Particles = preload("particles.gd")
const NodeTypes = preload("node_types.gd")
const AnimationCalls = preload("animation_calls.gd")
const ProjectSettingsEditor = preload("project_settings.gd")
const AudioBuses = preload("audio_buses.gd")
const ImportSettings = preload("import_settings.gd")
const ExportSettings = preload("export_settings.gd")
const Comparison = preload("comparison.gd")
const NodeClasses = preload("node_classes.gd")
const Guides = preload("guides.gd")
const VertexSnap = preload("vertex_snap.gd")
const PathPoints = preload("path_points.gd")
const Handles = preload("handles.gd")
const Daylight = preload("daylight.gd")
const Floor = preload("floor.gd")

## Keeps the errors Godot reports while it compiles a shader: its line and
## message, as its shader editor shows them.
class ShaderErrors extends Logger:
	var collecting := false
	var errors: Array = []

	func _log_error(_function: String, _file: String, line: int, code: String, rationale: String, _editor_notify: bool, error_type: int, _script_backtraces: Array[ScriptBacktrace]) -> void:
		if collecting and error_type == Logger.ERROR_TYPE_SHADER:
			errors.append({"line": line, "message": code if rationale.is_empty() else rationale})

var bridge := Bridge.new()
var outer := SubViewport.new()
## The viewport that holds the scene. It is also the first view.
var stage := SubViewport.new()
## The active view's viewport and camera: the one clicked last, which shows the gizmo.
var inner := stage
var camera := Camera3D.new()
## The views of the scene, side by side in the shared image, as Godot's 1, 2 and
## 4 viewports: {viewport, camera, rect, axis, yaw, pitch, pivot, distance}.
## The active view's camera lives in the variables below while it is active.
var views: Array[Dictionary] = []
var active_view := 0
## "" for a perspective view, "orthogonal" for an orthographic view that turns
## freely, or the fixed direction of an orthographic one.
var axis := ""
var tool_overlay := CanvasLayer.new()
var full_size := Vector2i.ZERO
## The bounds of the scene's meshes, measured when the scene is framed.
var scene_center := Vector3.ZERO
var scene_radius := 50.0
## The orthographic directions, as pitch and yaw.
const VIEW_AXES := {"top": Vector2(-PI / 2, 0), "bottom": Vector2(PI / 2, 0), "left": Vector2(0, -PI / 2),
	"right": Vector2(0, PI / 2), "front": Vector2(0, 0), "rear": Vector2(0, PI)}
const VIEW_LAYOUTS := {1: [""], 2: ["", "top"], 4: ["", "top", "front", "right"]}
const VIEW_NAMES := {"": "Perspective", "orthogonal": "Orthogonale", "top": "Dessus", "bottom": "Dessous", "left": "Gauche",
	"right": "Droite", "front": "Face", "rear": "Arrière"}
## The host's pixels per point, for the size of the view names.
var ui_scale := 2.0
## The scene camera the active view looks through, or "". Each other view
## keeps its own in its entry of `views`.
var camera_view := ""
## What a view's camera takes from the scene camera it looks through.
const CAMERA_COPIED := ["projection", "fov", "size", "near", "far", "h_offset", "v_offset", "keep_aspect",
	"frustum_offset", "cull_mask", "environment", "attributes", "compositor"]
## A plain camera's settings, to come back to after looking through a scene camera.
var editor_camera := {}
var effect := CopyEffect.new()
var metal_copy := false
var world: Node
var canvas := CanvasPreview.new()
var painter := CellPainter.new()
var particles := Particles.new()
## What the tests wait for: see `turn`.
var turns: Array[int] = []
## The sounds of the animation being previewed.
var sounds := AnimationCalls.new()
var control_characters := RegEx.create_from_string("[\\x01-\\x1f]")
var project_settings := ProjectSettingsEditor.new(self)
var import_settings := ImportSettings.new(self)
var audio_buses := AudioBuses.new(self)
var export_settings := ExportSettings.new(self)
var comparison := Comparison.new(self)
var node_classes := NodeClasses.new(self)
## The grid and the origin axes of the views.
var guides := Guides.new()
var guides_probe := false
## The cells before the last stroke, for a stroke the host refuses.
var painted_before: Variant = null
var canvas_tabs: Dictionary = {}
var canvas_drag_id := -1
## The last selection the host asked for, and the click in the view being answered.
var last_select := 0
var ending_click := -1
var canvas_pixel_probe := false
## A test asked for the color at the center of the preview.
var pixel_probe := false
var pixel_probe_at := Vector2(0.5, 0.5)
var shader_errors := ShaderErrors.new()
## The pictures of materials, meshes and textures for the inspector and Fichiers.
var previews := ResourcePreview.new()
## Godot compiles a material's shader once it has drawn it: a hidden view
## draws one material per shader type, whose shader then checks the code.
var shader_checkers := {}
var pending_shader_checks: Array = []
var targets: Array = []
var selected: Node3D
var selected_nodes: Array[Node3D] = []
var painted: Dictionary[MeshInstance3D, Material] = {}
var overlay := StandardMaterial3D.new()
var sequence := 0
var yaw := 0.6
var pitch := -0.5
var pivot := Vector3.ZERO
var distance := 10.0
var dirty := false
var vertex := VertexSnap.new()
var path_points := PathPoints.new()
var handles := Handles.new()
var daylight := Daylight.new()
var draw_queued := false
## Images left to draw for what Godot spreads over several: see `_unfinished`.
var unfinished := 0
## The images that the reflection probes of the open scene need.
var probe_images := 0
var group := GroupTransform.new()
var group_proxy := Node3D.new()
var gizmo := Gizmo.new()
var marquee := BoxSelection.new()
var meshes: Array[MeshInstance3D] = []
var gizmo_mode := "position"
var gizmo_global_axes := false
var gizmo_enabled := false
var probe_axis := -1
## The test asks whether the other views draw the gizmo too.
var probe_mirrors := false
var probe_marquee := false
## Values that the animation preview replaced, in the order they were first changed.
var animation_snapshot := {}
## The file the preview scene came from. Its built-in animations can be edited.
var scene_file := ""
## The editor camera of each scene shown in another tab: yaw, pitch, pivot, distance.
var tab_cameras := {}
## One untouched copy of each instanced scene: the values an instance overrides.
var instance_bases := {}
var inherited_file := ""
var inherited_ids := {}
var gizmo_before := Transform3D.IDENTITY

func _read_inheritance(packed: PackedScene) -> void:
	var state := packed.get_state().get_base_scene_state()
	var base_path := state.get_path() if state else ""
	if inherited_file == base_path:
		return
	inherited_file = base_path
	inherited_ids.clear()
	while state:
		var base := load(state.get_path()) as PackedScene
		var ids: PackedInt32Array = base._bundled.get("node_ids", PackedInt32Array()) if base else PackedInt32Array()
		for index in state.get_node_count():
			var path := str(state.get_node_path(index)).trim_prefix("./")
			if not inherited_ids.has(path):
				inherited_ids[path] = ids[index] if index < ids.size() else -1
		state = state.get_base_scene_state()

func _inherit_info(request: Dictionary) -> void:
	var source := str(request.path)
	var packed := ResourceLoader.load(source, "PackedScene") as PackedScene
	if not packed or packed.get_state().get_node_count() == 0:
		_error("Impossible de lire la scène de base.")
		return
	var root := str(packed.get_state().get_node_name(0))
	var ids: PackedInt32Array = packed._bundled.get("node_ids", PackedInt32Array())
	var id := ids[0] if not ids.is_empty() else -1
	if id == -1:
		id = maxi(1, ResourceUID.create_id() & 0x7fffffff)
	_report({"kind": "inherit_info", "source": source, "root": root,
		"filename": root.to_snake_case() + ".tscn", "uid": ResourceUID.id_to_text(ResourceUID.create_id()),
		"root_id": id})

func _is_inherited(node: Node) -> bool:
	return not inherited_file.is_empty() and (node == world or inherited_ids.has(str(world.get_path_to(node))))

## The request number of the last reply, to detect handlers that stopped early.
var answered_request := -1
const TRACK_KINDS := ["value", "position", "rotation", "scale", "blend_shape", "method", "bezier", "audio", "animation"]
## Commands that change the scene or depend on its real pose end the animation preview first.
const ENDS_ANIMATION_PREVIEW := ["select", "edit", "restore", "restore_group", "reload_scene", "reparent", "place_node", "pointer_down", "canvas_down", "cells_down"]

## The cameras as the host knows them, and when to tell it again.
var told_view := ""
var next_view := 0

## The cameras in one line of text: a new process takes them back if this one stops.
func _view_state() -> String:
	var kept: Array = []
	if not world is CanvasItem:
		for index in views.size():
			var view := views[index]
			kept.append([axis, yaw, pitch, pivot, distance] if index == active_view else [view.axis, view.yaw, view.pitch, view.pivot, view.distance])
	return Marshalls.variant_to_base64({"tabs": tab_cameras, "canvas_tabs": canvas_tabs, "views": kept, "active": active_view,
		"scale": ui_scale, "canvas": canvas.view_state() if world is CanvasItem else null})

func _tell_view() -> void:
	if not world or Time.get_ticks_msec() < next_view:
		return
	next_view = Time.get_ticks_msec() + 500
	var state := _view_state()
	if state != told_view:
		told_view = state
		_report({"kind": "view_state", "state": state})

func _restore_view(text: String) -> void:
	var state: Variant = Marshalls.base64_to_variant(text)
	if not state is Dictionary:
		return
	tab_cameras = state.tabs
	canvas_tabs = state.canvas_tabs
	ui_scale = state.scale
	if world is CanvasItem:
		if state.canvas != null:
			_set_dimension(state.canvas)
		return
	var kept: Array = state.views
	if kept.is_empty():
		return
	_set_views(kept.size())
	for index in views.size():
		_use_view(index)
		axis = kept[index][0]
		yaw = kept[index][1]
		pitch = kept[index][2]
		pivot = kept[index][3]
		distance = kept[index][4]
		_place_camera()
	_use_view(0)
	_activate_view(state.active, false)
	_report_views()

## A process that takes over from another one learns the ids of the files that
## moved or appeared since the import.
func _read_moved_ids() -> void:
	var text := FileAccess.get_file_as_string("res://__workbench/uids.json") if FileAccess.file_exists("res://__workbench/uids.json") else ""
	var entries: Variant = JSON.parse_string(text) if not text.is_empty() else null
	if not entries is Array:
		return
	for entry: Dictionary in entries:
		var id := ResourceUID.text_to_id(entry.uid)
		if ResourceUID.has_id(id):
			ResourceUID.set_id(id, entry.path)
		elif id != ResourceUID.INVALID_ID:
			ResourceUID.add_id(id, entry.path)

func _ready() -> void:
	var args := OS.get_cmdline_user_args()
	bridge.connect_to(args[0])
	# The scripts of the project see the types of its autoloads, which do not run.
	var autoloads: Dictionary = ProjectSettings.get_setting("workbench/autoloads", {})
	for autoload: String in autoloads:
		ProjectSettings.set_setting("autoload/" + autoload, autoloads[autoload])
	# The window is tiny: `prepare.gd` kept the size of the game's screen.
	var screen: Vector2i = ProjectSettings.get_setting("workbench/screen", Vector2i(1152, 648))
	ProjectSettings.set_setting("display/window/size/viewport_width", screen.x)
	ProjectSettings.set_setting("display/window/size/viewport_height", screen.y)
	var method := RenderingServer.get_current_rendering_method()
	var driver := RenderingServer.get_current_rendering_driver_name()
	metal_copy = driver == "metal" and RenderingServer.get_rendering_device() != null
	_report({"kind": "renderer", "method": method, "driver": driver})
	_read_moved_ids()
	OS.add_logger(shader_errors)
	_add_shader_checkers()
	add_child(previews)
	RenderingServer.render_loop_enabled = false
	# Like Godot's editor, the preview shows the scene at rest.
	PhysicsServer3D.set_active(false)
	# Like Godot's editor too, it shows the curves of the paths.
	get_tree().debug_paths_hint = true
	DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_MINIMIZED)
	outer.size = Vector2i(2, 2)
	outer.own_world_3d = true
	outer.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	stage.own_world_3d = true
	stage.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(outer)
	outer.add_child(stage)
	daylight.attach(stage)
	if metal_copy:
		var copier := Camera3D.new()
		copier.compositor = Compositor.new()
		copier.compositor.compositor_effects = [effect]
		outer.add_child(copier)
		copier.make_current()
	scene_file = "res://" + args[1]
	var packed := ResourceLoader.load(scene_file, "PackedScene") as PackedScene
	var scene := packed.instantiate() if packed else null
	if not scene is Node3D and not scene is CanvasItem:
		if scene:
			scene.free()
		_report({"kind": "error", "message": "Cette scène doit avoir une racine Node3D, Node2D ou Control."})
		return
	world = scene
	_read_inheritance(packed)
	# Keep _ready, processing and gameplay callbacks out of the preview.
	_detach_scripts(world)
	stage.add_child(world)
	_count_probes()
	# Editor navigation and handle picking need the same camera pose immediately.
	camera.physics_interpolation_mode = Node.PHYSICS_INTERPOLATION_MODE_OFF
	stage.add_child(camera)
	stage.add_child(group_proxy)
	views = [_view_marks({"viewport": stage, "camera": camera, "rect": Rect2i(), "axis": ""})]
	var plain := Camera3D.new()
	for property: String in CAMERA_COPIED:
		editor_camera[property] = plain.get(property)
	plain.free()
	tool_overlay.layer = 100
	stage.add_child(tool_overlay)
	comparison.attach(stage, tool_overlay)
	guides.attach(stage.find_world_3d())
	tool_overlay.add_child(path_points)
	handles.allowed = _handle_allowed
	tool_overlay.add_child(handles)
	tool_overlay.add_child(gizmo)
	tool_overlay.add_child(vertex)
	tool_overlay.add_child(marquee)
	tool_overlay.add_child(canvas)
	tool_overlay.add_child(painter)
	stage.add_child(painter.ghost)
	painter.ghost.hide()
	camera.make_current()
	overlay.albedo_color = Color(1, 0.61, 0.27, 0.4)
	overlay.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	overlay.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	daylight.follow(world)
	_set_dimension()
	_report({"kind": "ready", "nodes": _scene_rows(), "animations": _animation_rows()})

func _detach_scripts(node: Node) -> void:
	# The inspector still shows exported variables: keep the script and the values the scene gave them.
	var script := node.get_script() as Script
	if script:
		var values := {}
		for info in script.get_script_property_list():
			if _script_variable(info):
				values[str(info.name)] = node.get(str(info.name))
		node.set_meta(&"__workbench_script", script)
		node.set_meta(&"__workbench_script_values", values)
	node.set_script(null)
	if node is Camera2D:
		node.set_meta(&"__workbench_camera_enabled", node.enabled)
		node.enabled = false
	# Players and trees stay still until the host previews an animation.
	var held := {}
	if node is AnimationMixer:
		held.active = (node as AnimationMixer).active
		(node as AnimationMixer).active = false
	# Autoplay would apply one frame of its animation when the scene loads.
	if node is AnimationPlayer:
		node.set_meta(&"__workbench_autoplay", (node as AnimationPlayer).autoplay)
		held.autoplay = (node as AnimationPlayer).autoplay
		(node as AnimationPlayer).autoplay = &""
	# Like Godot's editor, the preview stays silent.
	if node is AudioStreamPlayer or node is AudioStreamPlayer2D or node is AudioStreamPlayer3D:
		held.autoplay = node.get("autoplay")
		node.set("autoplay", false)
	if Particles.handles(node):
		# A burst that ends turns it off, but the scene still has it on.
		held.emitting = node.get("emitting")
	if not held.is_empty():
		node.set_meta(&"__workbench_held", held)
	if node is AnimatedSprite2D or node is AnimatedSprite3D:
		# It starts to play once ready: it then goes back to the frame of its scene.
		node.ready.connect(_still_sprite.bind(node, node.get("animation"), node.get("frame"), node.get("frame_progress")), CONNECT_ONE_SHOT)
	for child in node.get_children():
		_detach_scripts(child)

func _scene_rows() -> Array[Dictionary]:
	meshes.clear()
	var nodes: Array[Dictionary] = []
	_index(world, 0, nodes)
	return nodes

## Frees a scene after taking its materials away. Godot 4.8 still prints
## "Parameter material is null" when a node that uses both a material override
## and a surface override is freed while another copy of the scene exists
## (godotengine/godot#85817); emptying the slots first avoids it.
func _free_scene(scene: Node) -> void:
	_release_materials(scene)
	scene.free()

func _release_materials(scene: Node) -> void:
	if not scene:
		return
	var geometries := scene.find_children("*", "GeometryInstance3D", true, false)
	if scene is GeometryInstance3D:
		geometries.append(scene)
	for geometry: GeometryInstance3D in geometries:
		geometry.material_override = null
		geometry.material_overlay = null
		var mesh := geometry as MeshInstance3D
		if mesh:
			for surface in mesh.get_surface_override_material_count():
				mesh.set_surface_override_material(surface, null)

## Files of the project changed place: their ids lead to the new paths, and an
## open scene keeps its camera.
func _follow_moved_files(payload: Dictionary) -> void:
	for entry: Dictionary in payload.ids:
		var id := ResourceUID.text_to_id(entry.uid)
		if ResourceUID.has_id(id):
			ResourceUID.set_id(id, entry.path)
		elif id != ResourceUID.INVALID_ID:
			ResourceUID.add_id(id, entry.path)
	for kept: Dictionary in [tab_cameras, canvas_tabs]:
		for scene: String in kept.keys():
			if scene == payload.from or scene.begins_with(payload.from + "/"):
				kept[payload.to + scene.trim_prefix(payload.from)] = kept[scene]
				kept.erase(scene)

## Another Godot has just imported this file again. Every user of the loaded
## resource sees the new one; the host then loads the scene again.
func _follow_reimport(payload: Dictionary) -> void:
	var id := ResourceUID.text_to_id(str(payload.uid))
	if id != ResourceUID.INVALID_ID:
		if ResourceUID.has_id(id):
			ResourceUID.set_id(id, payload.path)
		else:
			ResourceUID.add_id(id, payload.path)
	# The files it wrote, such as a mesh, carry no uid: only the model tells them.
	for needed in ResourceLoader.get_dependencies(payload.path):
		var parts := needed.split("::")
		var file := ResourceUID.text_to_id(parts[0])
		if file != ResourceUID.INVALID_ID and not ResourceUID.has_id(file) and parts.size() > 2 and FileAccess.file_exists(parts[2]):
			ResourceUID.add_id(file, parts[2])
	# The unmodified copies of instanced scenes may hold the old model.
	for base: Node in instance_bases.values():
		if base:
			_free_scene(base)
	instance_bases.clear()
	if ResourceLoader.has_cached(payload.path):
		ResourceLoader.load(payload.path, "", ResourceLoader.CACHE_MODE_REPLACE_DEEP)

## Other programs changed these files, or the host saved a scene that others may
## instance. Who already holds them sees the new version: the files that others
## use come first.
const CHANGED_ORDER := ["gdshaderinc", "gdshader", "gd", "tres", "tscn"]

func _follow_changed_files(payload: Dictionary) -> void:
	for entry: Dictionary in payload.ids:
		var id := ResourceUID.text_to_id(entry.uid)
		if ResourceUID.has_id(id):
			ResourceUID.set_id(id, entry.path)
		elif id != ResourceUID.INVALID_ID:
			ResourceUID.add_id(id, entry.path)
	for base: Node in instance_bases.values():
		if base:
			_free_scene(base)
	instance_bases.clear()
	var paths: Array = payload.paths
	paths.sort_custom(func(a: String, b: String) -> bool:
		return CHANGED_ORDER.find(a.get_extension()) < CHANGED_ORDER.find(b.get_extension()))
	for path: String in paths:
		if not ResourceLoader.has_cached(path) or not FileAccess.file_exists(path):
			continue
		if path.get_extension() == "gd":
			_read_script_again(path)
		else:
			ResourceLoader.load(path, "", ResourceLoader.CACHE_MODE_REPLACE)

## GDScript's loader gives back the script it has, even to replace it. The
## scripts that extend this one see its new variables too.
func _read_script_again(path: String) -> void:
	var script := load(path) as GDScript
	var source := FileAccess.get_file_as_string(path)
	if script and script.source_code != source:
		script.source_code = source
		script.reload(true)

func _attached_scripts(node: Node, found: Dictionary[Script, bool]) -> void:
	var script := _detached_script(node)
	if script:
		found[script] = true
	for child in node.get_children(true):
		_attached_scripts(child, found)

## The host saved scripts. Whether the variables that the scene's nodes export
## changed: only a scene loaded again gives them their values.
func _follow_saved_scripts(paths: Array) -> void:
	var attached: Dictionary[Script, bool] = {}
	if world:
		_attached_scripts(world, attached)
	var exported := func() -> Array:
		var all := []
		for script: Script in attached:
			for info in script.get_script_property_list():
				all.append([info, script.get_property_default_value(info.name)])
		return all
	var before: Array = exported.call()
	for path: String in paths:
		if ResourceLoader.has_cached(path) and FileAccess.file_exists(path):
			_read_script_again(path)
	_report({"kind": "scripts_read", "exports": exported.call() != before})

func _reload_scene(payload: Variant) -> void:
	if not payload is Dictionary or not payload.file is String or not payload.paths is Array:
		_error("Impossible de préparer la nouvelle version de la scène.")
		return
	# The new scene holds the dragged value, or the scene stays as it was.
	live_value.end()
	handles.restore()
	# Resource files with edits: their copies changed, and every user of the
	# loaded resource sees the new values, the scene about to load included.
	for file: Variant in payload.get("resources", []):
		if file is String and _resource_file(load(file)) == file:
			ResourceLoader.load(file, "", ResourceLoader.CACHE_MODE_REPLACE)
	var packed := ResourceLoader.load(payload.file, "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
	var candidate := packed.instantiate() if packed else null
	if not candidate is Node3D and not candidate is CanvasItem:
		if candidate:
			_free_scene(candidate)
		_error("Godot ne peut pas ouvrir la nouvelle version de la scène.")
		return
	var selection: Array[Node3D] = []
	for path in payload.paths:
		var target := candidate.get_node_or_null(NodePath(path))
		if not target:
			_free_scene(candidate)
			_error("Un nœud de la sélection manque dans la nouvelle version de la scène.")
			return
		if target is Node3D:
			selection.append(target)
	_detach_scripts(candidate)
	if payload.has("expected_world"):
		var expected := _transform_from_pose(payload.expected_world)
		var original_name := candidate.name
		stage.add_child(candidate)
		var matches := selection.size() == 1 and selection[0].global_transform.is_equal_approx(expected)
		stage.remove_child(candidate)
		candidate.name = original_name
		if not matches:
			_free_scene(candidate)
			_error("Le déplacement ne conserverait pas la transformation globale.")
			return
	comparison.clear()
	scene_file = payload.file
	next_view = 0
	# Another tab: its scene comes back with the camera it had, or framed the first time.
	var switch: Variant = payload.get("switch")
	var was_canvas := world is CanvasItem
	if switch is Dictionary and was_canvas:
		canvas_tabs[str(switch.get("from", ""))] = canvas.view_state()
	if switch is Dictionary and not was_canvas:
		tab_cameras[str(switch.get("from", ""))] = [yaw, pitch, pivot, distance, axis]
		_leave_camera_views()
	if was_canvas != (candidate is CanvasItem):
		_leave_camera_views()
	_set_selection([], false)
	canvas.clear_selection()
	painter.attach(null)
	particles.forget()
	_free_scene(world)
	world = candidate
	_read_inheritance(packed)
	stage.add_child(world)
	daylight.follow(world)
	_count_probes()
	if world is CanvasItem or was_canvas:
		var state: Variant = canvas_tabs.get(str(switch.get("to", ""))) if switch is Dictionary else (canvas.view_state() if was_canvas else null)
		_set_dimension(state)
	if switch is Dictionary and not world is CanvasItem:
		var saved: Variant = tab_cameras.get(str(switch.get("to", "")))
		if saved is Array:
			yaw = saved[0]
			pitch = saved[1]
			pivot = saved[2]
			distance = saved[3]
			axis = saved[4]
			_place_camera()
			_report_views()
		else:
			_frame_scene()
	painter.attach(world)
	_show_camera(camera_view)
	_set_selection(selection, false)
	if world is CanvasItem:
		var paths: Array[String] = []
		paths.assign(payload.paths)
		canvas.selected = paths
	_report({"kind": "reloaded", "nodes": _scene_rows(), "paths": payload.paths,
		"pose": _pose(selected), "world_pose": _transform_values(selected.global_transform) if selected else null, "camera_view": camera_view if not camera_view.is_empty() else null,
		"animations": _animation_rows()})

## Makes the active view look through a camera of the scene, or "" to come back
## to the editor camera. The view's own camera copies the scene camera on each
## frame, so any view can look through it: a viewport only uses its own cameras.
func _show_camera(path: String) -> void:
	# A camera of the scene that is current in the scene must not take the first view.
	views[0].camera.make_current()
	var target := _scene_camera(path)
	if target:
		if camera_view.is_empty():
			views[active_view]["editor_far"] = camera.far
		camera_view = path
		_sync_camera_views()
		return
	if not camera_view.is_empty():
		for property: String in CAMERA_COPIED:
			camera.set(property, editor_camera[property])
		camera.far = views[active_view].get("editor_far", camera.far)
		camera_view = ""
		_place_camera()
	camera_view = ""

## A camera of the open scene that a view can look through.
func _scene_camera(path: String) -> Camera3D:
	var target := world.get_node_or_null(NodePath(path)) as Camera3D if world and not path.is_empty() else null
	return target if target and target.is_inside_tree() and target.get_viewport() == stage else null

## The scene camera a view looks through, or "".
func _view_camera_path(index: int) -> String:
	return camera_view if index == active_view else str(views[index].get("camera_view", ""))

## Each view that looks through a scene camera copies it, as it is now.
func _sync_camera_views() -> void:
	for index in views.size():
		var path := _view_camera_path(index)
		if path.is_empty():
			continue
		var source := _scene_camera(path)
		if not source:
			var previous := active_view
			_use_view(index)
			_show_camera("")
			_use_view(previous)
			continue
		var target := views[index].camera as Camera3D
		for property: String in CAMERA_COPIED:
			target.set(property, source.get(property))
		target.global_transform = source.global_transform

## Every view comes back to its editor camera, as when another tab shows.
func _leave_camera_views() -> void:
	var previous := active_view
	for index in views.size():
		if not _view_camera_path(index).is_empty():
			_use_view(index)
			_show_camera("")
	_use_view(previous)

func _index(node: Node, depth: int, nodes: Array[Dictionary]) -> void:
	if node is MeshInstance3D:
		meshes.append(node)
	var spatial := node as Node3D
	var path := str(world.get_path_to(node))
	var inherited := _is_inherited(node)
	nodes.append({"path": path, "name": str(node.name), "class": node.get_class(), "depth": depth,
		"spatial": spatial != null, "canvas": node is CanvasItem, "control": node is Control, "container": node is Container,
		"managed": node is Control and node.get_parent() is Container, "visible": spatial.visible if spatial else null,
		"local": not inherited and (node == world or node.owner == world), "editable": _editable_child(node),
		"inherited": inherited, "base_id": inherited_ids.get(path, -1),
		"child_count": node.get_child_count(), "optics": _optics(node),
		"instance": node.scene_file_path if node != world else "",
		"seen": (node as Node3D).visible if spatial else ((node as CanvasItem).visible if node is CanvasItem else null),
		"signals": _signals(node), "script_methods": _script_methods(node),
		"script_path": _detached_script(node).resource_path if _detached_script(node) else "",
		"unique": node.unique_name_in_owner and node.owner == world, "groups": _groups(node),
		"locked": _locked(node), "grouped": node.has_meta("_edit_group_")})
	for child in node.get_children():
		_index(child, depth + 1, nodes)

## The groups of a node, without those Godot uses itself. The ones that come
## from the scene of an instance cannot be taken off here.
func _groups(node: Node) -> Array[Dictionary]:
	var result: Array[Dictionary] = []
	var names: Array[String] = []
	for group in node.get_groups():
		if not str(group).begins_with("_"):
			names.append(str(group))
	if names.is_empty():
		return result
	names.sort()
	var borrowed := {}
	if node != world and not node.scene_file_path.is_empty():
		_add_scene_groups(node.scene_file_path, ".", borrowed)
	if node != world and node.owner and node.owner != world:
		_add_scene_groups(node.owner.scene_file_path, str(node.owner.get_path_to(node)), borrowed)
	elif not inherited_file.is_empty():
		_add_scene_groups(inherited_file, str(world.get_path_to(node)), borrowed)
	for group in names:
		result.append({"name": group, "inherited": borrowed.has(group)})
	return result

func _add_scene_groups(file: String, path: String, groups: Dictionary) -> void:
	var packed := load(file) as PackedScene if ResourceLoader.exists(file) else null
	var state := packed.get_state() if packed else null
	while state:
		for index in state.get_node_count():
			if str(state.get_node_path(index)).trim_prefix("./") == path:
				for group in state.get_node_groups(index):
					groups[str(group)] = true
		state = state.get_base_scene_state()

func _locked(node: Node) -> bool:
	return node.get_meta("_edit_lock_", false)

## What a click on a mesh takes, as in Godot: the highest of its parents that
## groups its children, and nothing when that one is locked.
func _clicked(node: Node3D) -> Node3D:
	var taken := node
	var parent: Node = node
	while parent:
		if parent is Node3D and parent.has_meta("_edit_group_"):
			taken = parent
		parent = parent.get_parent() if parent != world else null
	return null if taken == null or _locked(taken) else taken

## The selected nodes that a gesture may move.
func _unlocked() -> Array[Node3D]:
	return selected_nodes.filter(func(node: Node3D) -> bool: return not _locked(node))

func _signals(node: Node) -> Array[Dictionary]:
	var by_name := {}
	var script := _detached_script(node)
	while script:
		for info in script.get_script_signal_list():
			if not by_name.has(str(info.name)):
				by_name[str(info.name)] = _signal_info(info)
		script = script.get_base_script()
	for info in node.get_signal_list():
		if not by_name.has(str(info.name)):
			by_name[str(info.name)] = _signal_info(info)
	var names := by_name.keys()
	names.sort()
	var result: Array[Dictionary] = []
	for signal_name in names:
		result.append(by_name[signal_name])
	return result

func _signal_info(info: Dictionary) -> Dictionary:
	var arguments: Array[String] = []
	for argument in info.args:
		arguments.append(str(argument.name))
	return {"name": str(info.name), "arguments": arguments}

func _script_methods(node: Node) -> Array[String]:
	var result: Array[String] = []
	var script := _detached_script(node)
	while script:
		for info in script.get_script_method_list():
			result.append(str(info.name))
		script = script.get_base_script()
	return result

func _optics(node: Node) -> Variant:
	var light := node as Light3D
	if light:
		var color := light.light_color
		var data := {
			"kind": "light",
			"color": [color.r, color.g, color.b, color.a],
			"energy": light.light_energy,
			"shadows": light.shadow_enabled,
		}
		if light is OmniLight3D:
			data["omni_range"] = (light as OmniLight3D).omni_range
		if light is SpotLight3D:
			var spot := light as SpotLight3D
			data["spot_range"] = spot.spot_range
			data["spot_angle"] = spot.spot_angle
		return data
	var scene_camera := node as Camera3D
	if scene_camera:
		return {
			"kind": "camera",
			"projection": scene_camera.projection,
			"fov": scene_camera.fov,
			"size": scene_camera.size,
			"near": scene_camera.near,
			"far": scene_camera.far,
		}
	return null

func _process(delta: float) -> void:
	_tell_view()
	if world is CanvasItem:
		particles.follow(world, canvas.selected)
	sounds.settle()
	# Before new input: what the last `_process` deferred is done, its image is drawn and
	# its messages are sent. A comparison takes more images.
	while not turns.is_empty() and comparison.waiting == 0:
		_report({"kind": "turned", "turn": turns.pop_front(), "images": sequence})
	var levels: Variant = audio_buses.levels()
	if levels != null:
		_report({"kind": "audio_levels", "levels": levels})
	for line: String in bridge.wait_input(4 if unfinished > 0 else 12 if particles.live() else 35):
		var split := line.find(" ")
		var kind := line if split < 0 else line.left(split)
		var tail := "" if split < 0 else line.substr(split + 1)
		var part := tail.split(" ")
		if kind in ENDS_ANIMATION_PREVIEW and not animation_snapshot.is_empty():
			_reset_animation()
		match kind:
			"ping":
				# Nothing to draw: the host only asks whether this process still answers.
				_report({"kind": "pong"})
				continue
			"turn":
				# The tests: answered by the next `_process`, once all that this one leaves for later is done.
				turns.append(int(part[0]))
				continue
			"quit":
				daylight.release()
				effect.target = RID()
				outer.render_target_update_mode = SubViewport.UPDATE_DISABLED
				for view in views:
					(view.viewport as SubViewport).render_target_update_mode = SubViewport.UPDATE_DISABLED
				RenderingServer.force_sync()
				guides.release()
				bridge.release_surfaces()
				targets.clear()
				# The copies of instanced scenes live outside the tree.
				for base: Node in instance_bases.values():
					if base:
						_free_scene(base)
				_release_materials(world)
				instance_bases.clear()
				get_tree().quit()
				return
			"size":
				_resize(Vector2i(int(part[0]), int(part[1])))
			"select":
				var selection: Variant = JSON.parse_string(tail)
				if world and selection is Dictionary:
					last_select = int(selection.select)
					var path: String = selection.path
					if world is CanvasItem:
						_canvas_select(path, selection.toggle)
					else:
						var target := world.get_node_or_null(NodePath(path)) as Node3D if not path.is_empty() else null
						_select(target, true, selection.toggle)
			"canvas_pixel_probe":
				canvas_pixel_probe = true
			"guides":
				guides.show_origin = part[0] == "1"
				guides.show_grid = part[1] == "1"
			"daylight":
				daylight.apply(JSON.parse_string(tail), world)
			"daylight_nodes":
				_report({"kind": "daylight_nodes", "text": daylight.nodes(part[0] == "1", part[1] == "1", "res://__workbench/daylight.tscn")})
			"guides_probe":
				guides_probe = true
			"pixel_probe":
				pixel_probe = true
				pixel_probe_at = Vector2(float(part[0]), float(part[1])) if part.size() > 1 else Vector2(0.5, 0.5)
			"resource_preview":
				_request_preview(JSON.parse_string(tail))
			"shader_check":
				pending_shader_checks.append(JSON.parse_string(tail))
			"shader_code":
				var saved: Dictionary = JSON.parse_string(tail)
				# The materials of the scene share the loaded shader: they show the new code at once.
				var applied := ResourceLoader.has_cached(saved.path)
				var shader := load(saved.path) as Shader if applied else Shader.new()
				_report({"kind": "shader_applied", "path": saved.path, "applied": applied, "errors": _compile_shader(shader, saved.code)})
			"canvas_place":
				_canvas_place(JSON.parse_string(tail))
			"canvas_preset":
				_canvas_preset(JSON.parse_string(tail))
			"canvas_anchor":
				_canvas_anchor(JSON.parse_string(tail))
			"canvas_snap":
				canvas.snap = JSON.parse_string(tail)
				canvas.queue_redraw()
			"canvas_tool":
				canvas.tool = tail
			"canvas_down":
				_canvas_down(int(part[0]), Vector2(float(part[1]), float(part[2])), part[3] == "1", float(part[4]))
			"canvas_move":
				var place := Vector2(float(part[1]), float(part[2]))
				if canvas_drag_id < 0:
					if not handles.hover(place):
						continue
				elif canvas_drag_id == int(part[0]):
					if handles.drag.is_empty():
						canvas.move_gesture(place, int(part[3]))
					else:
						handles.move(place, 0.0, int(part[3]))
			"canvas_up", "canvas_cancel":
				if canvas_drag_id == int(part[0]):
					var cancelled := kind == "canvas_cancel" or part[4] == "1"
					if not handles.drag.is_empty():
						# A shape may be dragged past the edge of the view: only Escape cancels.
						if kind == "canvas_up":
							handles.move(Vector2(float(part[1]), float(part[2])), 0.0, int(part[3]))
						canvas_drag_id = -1
						canvas.end_handle()
						_handle_end(int(part[0]), kind == "canvas_cancel")
						dirty = true
						continue
					if not cancelled:
						canvas.move_gesture(Vector2(float(part[1]), float(part[2])), int(part[3]))
					_canvas_end(cancelled)
			"particles_pause":
				particles.pause(part[0] == "1")
			"particles_restart":
				var emitter := world.get_node_or_null(NodePath(str(JSON.parse_string(tail)))) if world else null
				if Particles.handles(emitter):
					particles.restart(emitter)
			"particles_area":
				# It answers later, once the particles have gone their way.
				_measure_particles(JSON.parse_string(tail))
			"particles_mask":
				_answer(kind, tail, _mask_particles)
			"change_type":
				_answer(kind, tail, _change_types)
			"particles_convert":
				_answer(kind, tail, _convert_particles)
			"cells_start":
				_start_cells(JSON.parse_string(tail))
			"cells_stop":
				painter.stop()
			"cells_brush":
				painter.set_brush(JSON.parse_string(tail))
			"cells_turn":
				painter.turn_item(int(part[0]))
			"tile_set":
				_describe_tile_set(JSON.parse_string(tail))
			"tile_set_edit":
				_answer(kind, tail, _edit_tile_set)
			"sprite_frames":
				_describe_sprite_frames(JSON.parse_string(tail))
			"sprite_show":
				_show_sprite(JSON.parse_string(tail))
			"picture_files":
				_answer(kind, tail, _describe_picture_files)
			"region":
				_answer(kind, tail, _describe_region)
			"cells_refused":
				if painter.active() and painted_before != null:
					painter.restore(painted_before)
			"cells_down":
				if painter.active():
					var down := Vector2(float(part[1]), float(part[2]))
					_activate_view(_view_at(down))
					painter.camera = camera
					painter.begin(int(part[0]), _local(down), int(part[3]))
				else:
					_report({"kind": "cells_end", "id": int(part[0])})
			"cells_act":
				# What a key asks of the selected cells ends as a stroke does.
				if painter.active():
					painter.act(int(part[0]), str(part[1]))
					_end_cells(int(part[0]), false)
				else:
					_report({"kind": "cells_end", "id": int(part[0])})
			"cells_move":
				if not painter.active():
					continue
				painter.camera = camera
				painter.move(_local(Vector2(float(part[1]), float(part[2]))))
			"cells_up", "cells_cancel":
				if painter.stroke.get("id") == int(part[0]):
					_end_cells(int(part[0]), kind == "cells_cancel")
			"inherit_info":
				_inherit_info(JSON.parse_string(tail))
			"register_scene_uid":
				var entry: Dictionary = JSON.parse_string(tail)
				var uid := ResourceUID.text_to_id(entry.uid)
				if not ResourceUID.has_id(uid):
					ResourceUID.add_id(uid, entry.path)
			"moved_files":
				_follow_moved_files(JSON.parse_string(tail))
			"edit", "restore":
				_edit(kind, JSON.parse_string(tail))
			"tool":
				gizmo_mode = part[0]
				gizmo_enabled = part[1] == "1"
				gizmo_global_axes = part[2] == "global"
			"snap_floor":
				_snap_floor(int(part[0]))
			"vertex_snap":
				vertex.scale_ui = ui_scale
				if part[0] == "0":
					vertex.release()
				elif world is Node3D:
					vertex.hold(int(part[0]), world, camera, _placed_roots(), _local(Vector2(float(part[1]), float(part[2]))))
			"places_probe":
				_refresh_gizmo()
				var places := []
				for place: Array in JSON.parse_string(tail):
					var at := camera.unproject_position(_vector(place)) / Vector2(inner.size)
					places.append([at.x, at.y])
				_report({"kind": "places", "places": places, "marks": [vertex.source != null, vertex.target != null],
					"path": [path_points.drawn.get("points", 0), path_points.drawn.get("handles", 0)],
					"daylight": [daylight.sun.is_inside_tree(), stage.find_world_3d().fallback_environment == daylight.environment],
					"handles": handles.handles.map(func(handle: Dictionary) -> Array: return [handle.spot.x / inner.size.x, handle.spot.y / inner.size.y])})
			"pointer_down":
				var down := Vector2(float(part[1]), float(part[2]))
				_activate_view(_view_at(down))
				if vertex.mode != VertexSnap.Mode.OFF:
					vertex.camera = camera
					_begin_vertex_snap(int(part[0]), _local(down))
					dirty = true
					continue
				_pointer_down(int(part[0]), _local(down), part[3] == "1", float(part[4]))
			"pointer_move":
				var global_point := Vector2(float(part[1]), float(part[2]))
				var point := _local(global_point)
				if vertex.id != 0 and vertex.id == int(part[0]):
					_drag_vertex(point)
					dirty = true
					continue
				if vertex.mode != VertexSnap.Mode.OFF:
					if vertex.id == 0 and _view_at(global_point) == active_view:
						vertex.hover(point)
						dirty = true
					continue
				if handles.drag.get("id") == int(part[0]):
					handles.move(point, float(part[3]), int(part[4]) if part.size() > 4 else 0)
					dirty = true
					continue
				var dragging: bool = gizmo.drag.get("id") == int(part[0]) or (marquee.id != 0 and marquee.id == int(part[0]))
				# Hovering another view leaves the gizmo of the active one alone.
				if not dragging and _view_at(global_point) != active_view:
					continue
				if gizmo.drag.get("id") == int(part[0]):
					_move_gizmo(int(part[0]), point, float(part[3]), true)
				elif marquee.id != 0 and marquee.id == int(part[0]):
					if not marquee.move(point, Vector2(inner.size)):
						continue
				else:
					var lit := handles.hover(point)
					if (not gizmo.drag.is_empty() or not gizmo.hover(point)) and not lit:
						continue
			"pointer_up", "pointer_cancel":
				var id := int(part[0])
				if vertex.id != 0 and vertex.id == id:
					var stopped := kind == "pointer_cancel" or part[4] == "1"
					if not stopped:
						_drag_vertex(_local(Vector2(float(part[1]), float(part[2]))))
					_end_placing(id, stopped)
					var roots := vertex.roots
					vertex.clear()
					vertex.roots = roots
				elif handles.drag.get("id") == id:
					if kind == "pointer_up":
						handles.move(_local(Vector2(float(part[1]), float(part[2]))), float(part[3]), int(part[5]) if part.size() > 5 else 0)
					_handle_end(id, kind == "pointer_cancel")
				elif gizmo.drag.get("id") == id:
					var cancel := kind == "pointer_cancel" or part[4] == "1"
					if not cancel:
						_move_gizmo(id, _local(Vector2(float(part[1]), float(part[2]))), float(part[3]), false)
					gizmo.finish(cancel)
					if not group.snapshots.is_empty():
						if cancel:
							group.cancel()
						_report({"kind": "group_end", "id": id, "poses": _group_poses(),
							"cancelled": cancel, "previewed": group.previewed})
						group.snapshots.clear()
					else:
						_report({"kind": "gizmo_end", "id": id, "pose": _pose(selected), "cancelled": cancel,
							"override_delta": _inherited_transform(selected, gizmo_before) if not cancel else null})
				elif marquee.id != 0 and marquee.id == id:
					if kind == "pointer_cancel":
						marquee.clear()
						_report({"kind": "selection_end", "id": id, "cancelled": true})
					else:
						_finish_selection(id, _local(Vector2(float(part[1]), float(part[2]))), part[4] == "1")
			"handle_mode":
				handles.mode = part[0]
				handles.started.clear()
			"handle_restore":
				handles.restore()
			"handle_close":
				_refresh_gizmo()
				if handles.toggle_closed(int(part[0])):
					_handle_end(int(part[0]), false)
				else:
					_report({"kind": "handle_end", "id": int(part[0])})
			"handle_erase":
				var at := Vector2(float(part[1]), float(part[2]))
				_refresh_gizmo()
				if handles.erase(int(part[0]), at if world is CanvasItem else _local(at)):
					_handle_end(int(part[0]), false)
				else:
					_report({"kind": "handle_end", "id": int(part[0])})
			"modal_begin":
				var at := Vector2(float(part[2]), float(part[3]))
				_activate_view(_view_at(at))
				_modal_begin(int(part[0]), part[1], _local(at))
			"modal_axis":
				if gizmo.drag.get("id") == int(part[0]) and gizmo.constrain_modal(int(part[1])):
					_after_modal_change(int(part[0]))
			"modal_value":
				if gizmo.drag.get("id") == int(part[0]):
					gizmo.type_modal(null if part.size() < 2 or not part[1].is_valid_float() else float(part[1]))
					_after_modal_change(int(part[0]))
			"place_node":
				var at := Vector2(float(part[1]), float(part[2]))
				_activate_view(_view_at(at))
				_place_node(int(part[0]), _local(at), world as Node3D)
			"place_child":
				var placement: Dictionary = JSON.parse_string(tail)
				var at := Vector2(placement.x, placement.y)
				_activate_view(_view_at(at))
				_place_node(int(placement.id), _local(at), world.get_node_or_null(NodePath(placement.parent)) as Node3D)
			"views":
				if part.size() > 1:
					ui_scale = clampf(float(part[1]), 1.0, 4.0)
				_set_views(int(part[0]))
			"instance_target":
				_answer(kind, tail, _instance_target)
			"reparent":
				_answer(kind, tail, _reparent)
			"reload_scene":
				_reload_scene(JSON.parse_string(tail))
			"animation_pose":
				_pose_animation(JSON.parse_string(tail))
			"animation_reset":
				_reset_animation()
			"animation_keys":
				_answer(kind, tail, _edit_animation_keys)
			"animation_key":
				_answer(kind, tail, _describe_animation_key)
			"animation_tracks":
				_answer(kind, tail, _edit_animation_tracks)
			"animation_clip":
				_answer(kind, tail, _edit_animation_clip)
			"animation_methods":
				_list_animation_methods(JSON.parse_string(tail))
			"animation_properties":
				_answer(kind, tail, _list_animation_properties)
			"node_properties":
				_answer(kind, tail, _list_node_properties)
			"node_property":
				_answer(kind, tail, _edit_node_property)
			"action_batch":
				_answer(kind, tail, _action_batch)
			"project_list", "project_edit", "project_action", "project_autoload":
				_answer(kind, tail, _project.bind(kind))
			"audio_buses":
				_answer(kind, tail, func(payload: Variant) -> void:
					_report(audio_buses.answer(payload).merged({"kind": kind, "request": int(payload.get("request", 0))})))
			"audio_hear":
				audio_buses.hear(JSON.parse_string(tail))
			"audio_watch":
				audio_buses.watch(tail == "1")
			"audio_probe":
				audio_buses.probe(tail)
			"import_list", "import_edit":
				_answer(kind, tail, _import.bind(kind))
			"export_list", "export_edit", "export_add", "export_remove":
				_answer(kind, tail, _export.bind(kind))
			"reimported":
				_follow_reimport(JSON.parse_string(tail))
			"changed_files":
				_follow_changed_files(JSON.parse_string(tail))
			"saved_scripts":
				_follow_saved_scripts(JSON.parse_string(tail))
			"node_classes":
				node_classes.list()
			"class_info":
				_answer(kind, tail, node_classes.describe)
			"class_values":
				_answer(kind, tail, node_classes.convert_values)
			"compare":
				comparison.show(JSON.parse_string(tail))
			"property_live":
				_show_live_value(JSON.parse_string(tail))
			"live_end":
				live_value.end()
			"node_resource_new":
				_answer(kind, tail, _new_node_resource)
			"node_resource_file":
				_answer(kind, tail, _set_node_resource_file)
			"node_resource_save":
				_answer(kind, tail, _save_node_resource)
			"restore_view":
				_restore_view(tail)
				dirty = true
			"camera_view":
				var path: Variant = JSON.parse_string(tail)
				if path is String:
					_show_camera(path)
					_report({"kind": "camera_view", "path": camera_view if not camera_view.is_empty() else null})
			"restore_group":
				_restore_group(JSON.parse_string(tail))
			"box_probe":
				_probe_box(tail)
			"selection_probe":
				_probe_selection(tail)
			"gizmo_probe":
				probe_axis = int(part[0])
			"gizmo_views_probe":
				probe_mirrors = true
			"orbit":
				if world is CanvasItem:
					canvas.pan(Vector2(float(part[0]), float(part[1])))
					dirty = true
					continue
				# The view under the pointer turns; an orthographic one becomes a perspective view, as in Blender.
				var previous := active_view
				if part.size() >= 4:
					_use_view(_view_at(Vector2(float(part[2]), float(part[3]))))
				# A view that looks through a scene camera stays where that camera is.
				if not camera_view.is_empty():
					_use_view(previous)
					continue
				if VIEW_AXES.has(axis):
					axis = ""
					_report_views()
				yaw -= float(part[0]) * 0.006
				pitch = clampf(pitch - float(part[1]) * 0.006, -1.5, 1.5)
				_place_camera()
				_use_view(previous)
			"zoom":
				if world is CanvasItem:
					canvas.zoom_at(1.0 / float(part[0]), Vector2(float(part[1]), float(part[2])))
					dirty = true
					continue
				var previous := active_view
				if part.size() >= 3:
					_use_view(_view_at(Vector2(float(part[1]), float(part[2]))))
				if not camera_view.is_empty():
					_use_view(previous)
					continue
				distance = clampf(distance * float(part[0]), 0.1, 100000.0)
				_place_camera()
				_use_view(previous)
			"view_axis":
				if not world is CanvasItem and camera_view.is_empty():
					_turn_view(str(JSON.parse_string(tail)))
			"frame_origin":
				if not world is CanvasItem and camera_view.is_empty():
					pivot = Vector3.ZERO
					_place_camera()
			"frame":
				if world is CanvasItem:
					canvas.frame()
				else:
					_frame_selection()
		dirty = true
		unfinished = _unfinished()
	if comparison.settle():
		dirty = true
	if unfinished > 0 and not draw_queued:
		unfinished -= 1
		dirty = true
	if world is CanvasItem and particles.live():
		dirty = true
		var seen := particles.look(delta)
		if not seen.is_empty():
			seen.kind = "particles_area"
			_report(seen)
	if dirty and targets and world and not draw_queued:
		dirty = false
		draw_queued = true
		_refresh_gizmo()
		if painter.active():
			painter.camera = camera
			painter.refresh()
		canvas.painting = painter.active()
		_draw_frame.call_deferred()

## The images after which nothing changes by itself. Godot fills one reflection
## probe after the other, a face per image, and some effects of the environment
## build up from one image to the next. Without them the light stays wrong until
## the next gesture.
func _unfinished() -> int:
	if not world or world is CanvasItem:
		return 0
	var environment := stage.find_world_3d().environment
	var images := probe_images
	if environment:
		if environment.sdfgi_enabled:
			images = maxi(images, 40)
		if environment.volumetric_fog_enabled and environment.volumetric_fog_temporal_reprojection_enabled:
			images = maxi(images, 30)
	var attributes := stage.find_world_3d().camera_attributes
	if attributes and attributes.auto_exposure_enabled:
		images = maxi(images, 60)
	return images

func _count_probes() -> void:
	probe_images = 0
	if world is CanvasItem:
		return
	# A probe takes one image per face, then one for its blurred copies.
	probe_images = mini(world.find_children("*", "ReflectionProbe", true, false).size() * 8, 240)

func _draw_frame() -> void:
	draw_queued = false
	if targets.is_empty():
		return
	_sync_camera_views()
	if world is CanvasItem:
		comparison.flat.transform = stage.canvas_transform
		canvas.queue_redraw()
	guides.update(_guide_cameras(), world is CanvasItem)
	sequence += 1
	var slot := sequence % targets.size()
	if metal_copy:
		effect.views = views.map(func(view: Dictionary) -> Array:
			var rect: Rect2i = view.rect
			return [(view.viewport as SubViewport).get_texture().get_rid(), rect.position, rect.size])
		effect.target = targets[slot]
	for picture: Dictionary in previews.before_draw():
		_report_preview(picture)
	# Particles of the graphics card move by the time of a draw.
	RenderingServer.force_draw(false, get_process_delta_time() if world is CanvasItem and particles.live() else 0.0)
	if previews.busy():
		RenderingServer.force_sync()
		for picture: Dictionary in previews.after_draw():
			_report_preview(picture)
		# The next request needs a draw of its own.
		dirty = dirty or previews.busy()
	if metal_copy:
		bridge.announce(slot)
	else:
		# Compatibility has no CompositorEffect or RenderingDevice.
		for view in views:
			var viewport: SubViewport = view.viewport
			var image := viewport.get_texture().get_image()
			if image == null or not bridge.copy_image(slot, image, view.rect.position):
				_error("Impossible de copier l’image de l’aperçu.")
				return
		bridge.image_ready(slot)
	if canvas_pixel_probe:
		canvas_pixel_probe = false
		RenderingServer.force_sync()
		var image := stage.get_texture().get_image()
		var pixel := image.get_pixelv(image.get_size() / 2)
		_report({"kind": "canvas_pixels", "red": pixel.r > 0.6 and pixel.r > pixel.g * 1.5})
	# The draw above has drawn the checkers' materials at least once.
	for check: Dictionary in pending_shader_checks:
		_report({"kind": "shader_checked", "path": check.path, "version": int(check.version), "errors": _check_shader(check.path, check.code)})
	pending_shader_checks.clear()
	if pixel_probe:
		pixel_probe = false
		RenderingServer.force_sync()
		var image := stage.get_texture().get_image()
		var pixel := image.get_pixelv(Vector2i(Vector2(image.get_size()) * pixel_probe_at))
		_report({"kind": "pixels", "color": [pixel.r, pixel.g, pixel.b]})
	if guides_probe and unfinished == 0:
		guides_probe = false
		RenderingServer.force_sync()
		var viewports: Array[SubViewport] = []
		var cameras: Array[Camera3D] = []
		for view in views:
			viewports.append(view.viewport)
			cameras.append(view.camera)
		_report({"kind": "guides", "views": guides.probe(viewports, cameras)})
	if probe_axis >= 0:
		_verify_gizmo_pixels()
	if probe_mirrors:
		_verify_mirror_pixels()
	if probe_marquee and marquee.dragged and marquee.bounds.has_area():
		_verify_box_pixels()

## The cameras that show the guides, and null for the views that show the game.
func _guide_cameras() -> Array[Camera3D]:
	var cameras: Array[Camera3D] = []
	for index in views.size():
		cameras.append(views[index].camera if _view_camera_path(index).is_empty() else null)
	return cameras

func _verify_gizmo_pixels() -> void:
	var axis := probe_axis
	probe_axis = -1
	var probe := gizmo.test_handle(axis)
	if probe.is_empty():
		_error("Impossible de trouver la poignée %d du test." % axis)
		return
	RenderingServer.force_sync()
	if _handle_drawn(inner.get_texture().get_image(), probe, axis):
		_report({"kind": "gizmo_probe", "start": _global(_vec(probe.start)), "end": _global(_vec(probe.end)), "size": [full_size.x, full_size.y]})
		return
	_error("La poignée de test n’a pas produit les pixels colorés attendus.")

## Whether the pixels around a handle of the test have the axis's color.
func _handle_drawn(image: Image, probe: Dictionary, axis: int) -> bool:
	var center := Vector2i(int(probe.start[0]), int(probe.start[1]))
	for y in range(center.y - 3, center.y + 4):
		for x in range(center.x - 3, center.x + 4):
			if not Rect2i(Vector2i.ZERO, image.get_size()).has_point(Vector2i(x, y)):
				continue
			var pixel := image.get_pixel(x, y)
			var channels := [pixel.r, pixel.g, pixel.b]
			var dominant: float = channels[axis % 3]
			if dominant > 0.6 and dominant > maxf(channels[(axis + 1) % 3], channels[(axis + 2) % 3]) + 0.13:
				return true
	return false

## Counts the other views whose rendered image shows a handle of the gizmo.
func _verify_mirror_pixels() -> void:
	probe_mirrors = false
	RenderingServer.force_sync()
	var drawn := 0
	for index in views.size():
		if index == active_view:
			continue
		var mirror := views[index].mirror as Gizmo
		var image := (views[index].viewport as SubViewport).get_texture().get_image()
		for axis in 3:
			var probe := mirror.test_handle(axis)
			if not probe.is_empty() and _handle_drawn(image, probe, axis):
				drawn += 1
				break
	_report({"kind": "gizmo_views", "drawn": drawn, "others": views.size() - 1})

func _refresh_gizmo() -> void:
	path_points.scale_ui = ui_scale
	path_points.refresh(canvas.single() if world is CanvasItem else selected, camera)
	var held: Node = canvas.single() if world is CanvasItem else (selected if selected_nodes.size() == 1 else null)
	handles.scale_ui = ui_scale
	handles.refresh(held, camera, canvas if world is CanvasItem else null, held != null and not _locked(held) and (not world is CanvasItem or canvas.tool == "position"))
	canvas.shaped = not handles.handles.is_empty()
	if selected_nodes.size() > 1:
		var ready := not group.snapshots.is_empty() or (gizmo_enabled and group.configure(_unlocked(), group_proxy, gizmo_global_axes))
		gizmo.refresh(camera, group_proxy, gizmo_mode, gizmo_global_axes, ready)
	else:
		var local := selected != null and _properties_editable(selected) and not _locked(selected)
		var compatible := local and (gizmo_global_axes or gizmo_mode == "position" or _orthogonal_basis(selected.basis))
		gizmo.refresh(camera, selected, gizmo_mode, gizmo_global_axes, compatible and gizmo_enabled)
	_refresh_mirrors()

## The other views show the gizmo too, as in Godot, with the dragged axis
## highlighted. Only the active view's gizmo takes the pointer.
func _refresh_mirrors() -> void:
	var multiple := selected_nodes.size() > 1
	var target := group_proxy if multiple else selected
	var shown := not gizmo.handles.is_empty() or not gizmo.plane_handles.is_empty()
	for index in views.size():
		var mirror := views[index].mirror as Gizmo
		mirror.visible = index != active_view and shown
		if not mirror.visible:
			continue
		mirror.active_axis = gizmo.active_axis
		mirror.refresh(views[index].camera, target, gizmo.mode, gizmo.global_axes, true)

func _pointer_down(id: int, point: Vector2, toggle: bool, pixel_scale: float) -> void:
	_refresh_gizmo()
	if _handle_down(id, point, toggle, handles.mode == "add"):
		return
	var multiple := selected_nodes.size() > 1
	var target := group_proxy if multiple else selected
	if target and gizmo.begin(target, point, id):
		if not multiple:
			gizmo_before = selected.transform
			_report({"kind": "gizmo_start", "id": id, "path": str(world.get_path_to(selected)), "pose": _pose(selected)})
			return
		if group.begin(group_proxy):
			_report({"kind": "group_start", "id": id, "poses": _group_poses()})
			return
		gizmo.finish(true)
	# The gizmo stands over the path it moves: its arrows come before a segment.
	if _handle_down(id, point, toggle, true):
		return
	marquee.begin(id, point, toggle, pixel_scale)
	_report({"kind": "gizmo_miss", "id": id})

## Whether the scene may change what this slot of the node holds, or the node itself.
func _handle_allowed(node: Node, slot: String) -> bool:
	return _properties_editable(node) and (slot.is_empty() or not _resolve(node, slot + CHAIN + "handle", true).is_empty())

## Starts a drag on a handle, or creates what a first point needs.
func _handle_down(id: int, point: Vector2, toggle: bool, anywhere: bool) -> bool:
	var subject := handles.subject
	if handles.mode == "add" and handles.ready_to_edit and not subject.is_empty() and subject.object == null and not str(subject["class"]).is_empty():
		_report({"kind": "handle_end", "id": id, "path": str(world.get_path_to(handles.node)), "missing": subject.slot, "class": subject["class"]})
		canvas_drag_id = -1
		return true
	if not handles.begin(id, point, toggle, anywhere):
		return false
	_report({"kind": "handle_start", "id": id})
	return true

## Answers with the lines a handle changed: those of the shape or the curve, and
## the place of the node when one side stayed still.
func _handle_end(id: int, cancelled: bool) -> void:
	var reply := {"kind": "handle_end", "id": id}
	if cancelled:
		handles.restore()
		_report(reply)
		return
	var done := handles.finish()
	var node: Node = done.node
	var object: Object = done.object
	var changes := _handle_changes(object, done.before)
	var moved := false
	reply["path"] = str(world.get_path_to(node))
	if object == node:
		reply["node"] = changes
	elif not changes.is_empty():
		var target := _resolve(node, str(done.subject.slot) + CHAIN + "handle", true)
		reply.merge({"resource": target.resource, "file": target.file, "changes": changes, "order": _stored_order(object, "", null)})
	if node is Node3D and not node.transform.is_equal_approx(done.place):
		moved = true
		var after: Transform3D = node.transform
		reply["override_delta"] = _inherited_transform(node, done.place)
		reply["pose"] = _pose(node)
		node.transform = done.place
		reply["pose_before"] = _pose(node)
		node.transform = after
	elif node is Node2D and node.position != done.place:
		moved = true
		reply["node"] = reply.get("node", []) + _handle_changes(node, {"position": done.place})
	if not changes.is_empty() or moved:
		reply["node_order"] = _stored_order(node, "", null)
	_report(reply)

## What differs from `before`, as the lines of a section: null for a value the scene omits.
func _handle_changes(object: Object, before: Dictionary) -> Array:
	var changes := []
	for name: String in before:
		var value: Variant = object.get(name)
		if value != before[name]:
			changes.append({"name": name, "before": var_to_str(before[name]),
				"after": null if _same_value(value, _property_default(object, name)) else var_to_str(value)})
	return changes

## The nodes that Page Down and B move: the selection, without what follows a
## selected parent. Empty when the scene may not change them.
func _placed_roots() -> Array[Node3D]:
	var none: Array[Node3D] = []
	if selected_nodes.is_empty() or (selected_nodes.size() == 1 and not _properties_editable(selected)):
		return none
	return group.roots.duplicate() if group.configure(_unlocked(), group_proxy, true) else none

## Takes the poses before a move that no handle leads, and tells the host.
func _begin_placing(id: int) -> bool:
	if _placed_roots().is_empty() or not group.begin(group_proxy):
		return false
	if selected_nodes.size() > 1:
		_report({"kind": "group_start", "id": id, "poses": _group_poses()})
	else:
		gizmo_before = selected.transform
		_report({"kind": "gizmo_start", "id": id, "path": str(world.get_path_to(selected)), "pose": _pose(selected)})
	return true

func _end_placing(id: int, cancel: bool) -> void:
	if cancel:
		group.cancel()
	if selected_nodes.size() > 1:
		_report({"kind": "group_end", "id": id, "poses": _group_poses(), "cancelled": cancel, "previewed": true})
	else:
		_report({"kind": "gizmo_end", "id": id, "pose": _pose(selected), "cancelled": cancel,
			"override_delta": _inherited_transform(selected, gizmo_before) if not cancel else null})
	group.snapshots.clear()

func _snap_floor(id: int) -> void:
	var places := Floor.places(_placed_roots())
	if places.is_empty() or not _begin_placing(id):
		_report({"kind": "snap_missed", "id": id})
		return
	for node: Node3D in places:
		node.global_position = places[node]
	_end_placing(id, false)

func _begin_vertex_snap(id: int, point: Vector2) -> void:
	vertex.roots = _placed_roots()
	vertex.hover(point)
	if vertex.source == null or not _begin_placing(id):
		_report({"kind": "selection_end", "id": id, "cancelled": true})
		return
	if vertex.has_vertices():
		vertex.begin(id)
		return
	# Nothing to hold by a vertex: the origins go to the one under the pointer.
	for node in vertex.roots:
		node.global_position = vertex.source
	_end_placing(id, false)

func _drag_vertex(point: Vector2) -> void:
	group_proxy.position = group.anchor.origin + vertex.drag(point)
	group.update(group_proxy)
	if selected_nodes.size() == 1:
		_report({"kind": "gizmo_preview", "id": vertex.id, "pose": _pose(selected)})

## Starts Blender's G, R or S on the selection, from the pointer. It ends
## like a gizmo drag, with pointer_up or pointer_cancel.
func _modal_begin(id: int, component: String, point: Vector2) -> void:
	var multiple := selected_nodes.size() > 1
	var target := group_proxy if multiple else selected
	var editable := multiple or (selected != null and _properties_editable(selected) and not _locked(selected))
	if multiple:
		# The proxy sits at the shared pivot, with the axes the gizmo uses.
		editable = group.configure(_unlocked(), group_proxy, gizmo_global_axes)
	gizmo.global_axes = gizmo_global_axes
	if target and editable and gizmo.begin_modal(target, camera, point, id, component, -1):
		if not multiple:
			gizmo_before = selected.transform
			_report({"kind": "gizmo_start", "id": id, "path": str(world.get_path_to(selected)), "pose": _pose(selected)})
			return
		if group.begin(group_proxy):
			_report({"kind": "group_start", "id": id, "poses": _group_poses()})
			return
		gizmo.finish(true)
	_report({"kind": "gizmo_miss", "id": id})

func _after_modal_change(id: int) -> void:
	if not group.snapshots.is_empty():
		group.update(group_proxy)
	else:
		_report({"kind": "gizmo_preview", "id": id, "pose": _pose(selected)})

func _finish_selection(id: int, point: Vector2, outside: bool) -> void:
	marquee.move(point, Vector2(inner.size))
	var dragged := marquee.dragged
	var toggle := marquee.additive
	var found: Array[Node3D] = []
	if dragged:
		found = marquee.hits(camera, meshes, marquee.bounds)
	marquee.clear()
	if world:
		# The host waits for the click to end: the nodes it hit come with its end.
		ending_click = id
		_select_found(point, outside, dragged, toggle, found)
		ending_click = -1
	_report({"kind": "selection_end", "id": id, "cancelled": false})

func _select_found(point: Vector2, outside: bool, dragged: bool, toggle: bool, found: Array[Node3D]) -> void:
	if dragged:
		var next: Array[Node3D] = []
		if toggle:
			next.assign(selected_nodes)
		var included := {}
		for node in next:
			included[node] = true
		for mesh in found:
			var node := null if _locked(mesh) else _clicked(mesh)
			if node and not included.has(node):
				included[node] = true
				next.append(node)
		_set_selection(next)
	elif not outside:
		var mesh := _pick(point)
		var node := _clicked(mesh)
		# As in Godot, a click on what is locked changes nothing.
		if node or not mesh:
			_select(node, true, toggle)

func _move_gizmo(id: int, point: Vector2, step: float, preview: bool) -> void:
	gizmo.move_drag(point, step)
	if not group.snapshots.is_empty():
		group.update(group_proxy)
	elif preview:
		_report({"kind": "gizmo_preview", "id": id, "pose": _pose(selected)})

func _group_poses() -> Array[Dictionary]:
	var poses: Array[Dictionary] = []
	for snapshot in group.snapshots:
		var node: Node3D = snapshot.node
		poses.append({"path": str(world.get_path_to(node)), "pose": _pose(node)})
	return poses

func _restore_group(payload: Variant) -> void:
	if not world or not payload is Array or payload.is_empty():
		_error("Impossible de restaurer les transformations du groupe.")
		return
	var targets: Array[Node3D] = []
	var transforms: Array[Transform3D] = []
	for item in payload:
		var target := world.get_node_or_null(NodePath(item.path)) as Node3D
		if not target or (target != world and target.owner != world) or targets.has(target):
			_error("Un nœud du groupe ne peut plus être modifié.")
			return
		var transform := _transform_from_pose(item)
		if not transform.is_finite():
			_error("Une transformation du groupe dépasse les limites de Godot.")
			return
		targets.append(target)
		transforms.append(transform)
	for index in targets.size():
		targets[index].transform = transforms[index]
	var poses: Array[Dictionary] = []
	for target in targets:
		poses.append({"path": str(world.get_path_to(target)), "pose": _pose(target)})
	_report({"kind": "group_restored", "poses": poses})

func _transform_from_pose(payload: Dictionary) -> Transform3D:
	var b: Array = payload.basis
	var basis := Basis(Vector3(b[0], b[3], b[6]), Vector3(b[1], b[4], b[7]), Vector3(b[2], b[5], b[8]))
	return Transform3D(basis, _vector(payload.position))

func _edit(kind: String, payload: Variant) -> void:
	if not world or not payload is Dictionary:
		return
	var target := world.get_node_or_null(NodePath(payload.path)) as Node3D
	if not target or not _properties_editable(target):
		_error("Ce nœud ne peut pas être modifié dans la scène ouverte.")
		return
	var before := target.transform
	if kind == "restore":
		target.transform = _transform_from_pose(payload)
	else:
		var value := _vector(payload.value)
		if not value.is_finite():
			_error("La transformation dépasse les limites numériques de Godot.")
			return
		var component: String = payload.component
		if component != "position" and not _orthogonal_basis(before.basis):
			_error("Rotation et échelle indisponibles pour une base cisaillée ou singulière.")
			return
		match component:
			"position":
				target.position = value
			"rotation":
				target.rotation_degrees = value
			"scale":
				if not _valid_scale(value):
					_error("Les trois axes de l’échelle doivent être non nuls et de même signe.")
					return
				target.scale = value
	if not target.transform.is_finite() or (kind == "edit" and payload.component != "position" and not _orthogonal_basis(target.basis)):
		target.transform = before
		_error("Cette transformation ne peut pas être représentée par Godot.")
		return
	_select(target, false)
	_report({"kind": "pose", "path": str(world.get_path_to(target)), "pose": _pose(target),
		"override_delta": _inherited_transform(target, before) if kind == "edit" else null})

## The transform line of a node whose scene only stores what differs from its
## base: an inherited node, or a child of an editable instance.
func _inherited_transform(node: Node3D, before: Transform3D) -> Variant:
	if not node or not (_is_inherited(node) or _editable_child(node)):
		return null
	var base_node := _instance_base(node) as Node3D
	if not base_node:
		return null
	var base := base_node.transform
	var after := node.transform
	return {"before": null if before.is_equal_approx(base) else var_to_str(before),
		"after": null if after.is_equal_approx(base) else var_to_str(after),
		"order": _stored_order(node, "transform", after)}


func _vector(values: Array) -> Vector3:
	return Vector3(values[0], values[1], values[2])

func _valid_scale(value: Vector3) -> bool:
	return (value.x > 0.0 and value.y > 0.0 and value.z > 0.0) or (value.x < 0.0 and value.y < 0.0 and value.z < 0.0)

func _orthogonal_basis(basis: Basis) -> bool:
	if not basis.is_finite() or not basis.get_scale().is_finite():
		return false
	var x := basis.x.normalized()
	var y := basis.y.normalized()
	var z := basis.z.normalized()
	return not x.is_zero_approx() and not y.is_zero_approx() and not z.is_zero_approx() and absf(x.dot(y)) < 0.00001 and absf(x.dot(z)) < 0.00001 and absf(y.dot(z)) < 0.00001

func _error(message: String) -> void:
	_report({"kind": "error", "message": message})

func _resize(size: Vector2i) -> void:
	effect.target = RID()
	RenderingServer.force_sync()
	full_size = size
	_layout_views()
	if world is CanvasItem:
		canvas.resize()
	targets = bridge.make_surfaces(size.x, size.y, metal_copy)

## Places the views in the shared image: one, two side by side, or four in a grid.
func _layout_views() -> void:
	var half := full_size / 2
	for index in views.size():
		var rect := Rect2i(Vector2i.ZERO, full_size)
		if views.size() == 2:
			rect = Rect2i(index * half.x, 0, half.x if index == 0 else full_size.x - half.x, full_size.y)
		elif views.size() == 4:
			var column := index % 2
			var row := index / 2
			rect = Rect2i(column * half.x, row * half.y, half.x if column == 0 else full_size.x - half.x,
				half.y if row == 0 else full_size.y - half.y)
		views[index].rect = rect
		(views[index].viewport as SubViewport).size = rect.size.maxi(1)
	_refresh_view_marks()

## Shows 1, 2 or 4 views of the scene. New views look at the same place as the
## first one, from above, the front and the right, like Godot's.
func _set_views(count: int) -> void:
	if world is CanvasItem:
		count = 1
	if not VIEW_LAYOUTS.has(count) or count == views.size():
		_report_views()
		return
	# The views report once, when they are in place.
	_activate_view(0, false)
	effect.target = RID()
	RenderingServer.force_sync()
	while views.size() > count:
		var view: Dictionary = views.pop_back()
		(view.viewport as SubViewport).queue_free()
	var axes: Array = VIEW_LAYOUTS[count]
	while views.size() < count:
		var viewport := SubViewport.new()
		viewport.world_3d = stage.find_world_3d()
		viewport.render_target_update_mode = SubViewport.UPDATE_ALWAYS
		var view_camera := Camera3D.new()
		view_camera.physics_interpolation_mode = Node.PHYSICS_INTERPOLATION_MODE_OFF
		view_camera.far = camera.far
		viewport.add_child(view_camera)
		outer.add_child(viewport)
		view_camera.make_current()
		var direction: Vector2 = VIEW_AXES[axes[views.size()]]
		views.append(_view_marks({"viewport": viewport, "camera": view_camera, "rect": Rect2i(), "axis": axes[views.size()],
			"yaw": direction.y, "pitch": direction.x, "pivot": pivot, "distance": distance}))
		_use_view(views.size() - 1)
		_place_camera()
		_use_view(0)
	_layout_views()
	_report_views()

## The name of a view in its corner, and the lines to its right and below,
## drawn by Godot: the host's own drawing would sit under the shared image.
func _view_marks(view: Dictionary) -> Dictionary:
	var layer := CanvasLayer.new()
	layer.layer = 99
	var label := Label.new()
	var style := StyleBoxFlat.new()
	style.bg_color = Color("202124")
	style.set_corner_radius_all(3)
	label.add_theme_stylebox_override("normal", style)
	var right := ColorRect.new()
	var bottom := ColorRect.new()
	for line: ColorRect in [right, bottom]:
		line.color = Color("373a40")
		line.mouse_filter = Control.MOUSE_FILTER_IGNORE
		layer.add_child(line)
	layer.add_child(label)
	var mirror := Gizmo.new()
	mirror.visible = false
	layer.add_child(mirror)
	(view.viewport as SubViewport).add_child(layer)
	view.merge({"label": label, "right": right, "bottom": bottom, "mirror": mirror}, true)
	return view

func _refresh_view_marks() -> void:
	for index in views.size():
		var view := views[index]
		var rect: Rect2i = view.rect
		var label := view.label as Label
		var several := views.size() > 1
		label.visible = several
		label.text = VIEW_NAMES.get(axis if index == active_view else str(view.axis), "")
		label.add_theme_font_size_override("font_size", roundi(11 * ui_scale))
		label.add_theme_color_override("font_color", Color("569eff") if index == active_view else Color("b5bac4"))
		(label.get_theme_stylebox("normal") as StyleBoxFlat).content_margin_left = 4 * ui_scale
		(label.get_theme_stylebox("normal") as StyleBoxFlat).content_margin_right = 4 * ui_scale
		label.position = Vector2(6, 6) * ui_scale
		var width := maxf(1.0, roundf(ui_scale))
		var right := view.right as ColorRect
		right.visible = several and rect.end.x < full_size.x
		right.position = Vector2(rect.size.x - width, 0)
		right.size = Vector2(width, rect.size.y)
		var bottom := view.bottom as ColorRect
		bottom.visible = several and rect.end.y < full_size.y
		bottom.position = Vector2(0, rect.size.y - width)
		bottom.size = Vector2(rect.size.x, width)

## Tells the host where the views are and how they look.
func _report_views() -> void:
	_refresh_view_marks()
	var rows := []
	for index in views.size():
		var rect: Rect2i = views[index].rect
		var path := _view_camera_path(index)
		var source := _scene_camera(path)
		var view_camera := views[index].camera as Camera3D
		rows.append({"rect": [rect.position.x, rect.position.y, rect.size.x, rect.size.y],
			"axis": axis if index == active_view else str(views[index].axis), "camera_view": path,
			"look": [-view_camera.global_basis.z.x, -view_camera.global_basis.z.y, -view_camera.global_basis.z.z],
			"orthogonal": view_camera.projection == Camera3D.PROJECTION_ORTHOGONAL,
			"origin": view_camera.unproject_position(Vector3.ZERO).distance_to(Vector2(rect.size) / 2.0),
			# The view shows what the scene camera shows: same place and same lens.
			"copied": source != null and view_camera.global_transform.is_equal_approx(source.global_transform)
				and is_equal_approx(view_camera.fov, source.fov) and view_camera.projection == source.projection})
	_report({"kind": "views", "views": rows, "active": active_view,
		"camera_view": camera_view if not camera_view.is_empty() else null})

## The view under a point of the shared image.
func _view_at(point: Vector2) -> int:
	for index in views.size():
		if Rect2(views[index].rect).has_point(point):
			return index
	return active_view

## A point of the shared image in the active view, and back.
func _local(point: Vector2) -> Vector2:
	return point - Vector2((views[active_view].rect as Rect2i).position)

func _global(point: Vector2) -> Array:
	var shifted := point + Vector2((views[active_view].rect as Rect2i).position)
	return [shifted.x, shifted.y]

func _vec(values: Variant) -> Vector2:
	return Vector2(float(values[0]), float(values[1]))

## Moves the camera variables to another view, without moving the gizmo.
func _use_view(index: int) -> void:
	if index == active_view or index < 0 or index >= views.size():
		return
	views[active_view].merge({"yaw": yaw, "pitch": pitch, "pivot": pivot, "distance": distance, "axis": axis,
		"camera_view": camera_view}, true)
	active_view = index
	var view := views[index]
	inner = view.viewport
	camera = view.camera
	yaw = view.yaw
	pitch = view.pitch
	pivot = view.pivot
	distance = view.distance
	axis = view.axis
	camera_view = view.get("camera_view", "")

## Makes a view the active one: it takes the gizmo and the box selection.
func _activate_view(index: int, report := true) -> void:
	if index == active_view:
		return
	_use_view(index)
	tool_overlay.reparent(inner, false)
	if report:
		_report_views()

func _set_dimension(state: Variant = null) -> void:
	var two_d := world is CanvasItem
	canvas.visible = two_d
	if two_d:
		_set_views(1)
		stage.size_2d_override = Vector2i(
			int(ProjectSettings.get_setting("display/window/size/viewport_width", 1152)),
			int(ProjectSettings.get_setting("display/window/size/viewport_height", 648))) if world is Control else Vector2i.ZERO
		canvas.inherited = inherited_ids
		canvas.inherited_root = not inherited_file.is_empty()
		canvas.open(stage, world, state)
	else:
		canvas.close()
		stage.canvas_transform = Transform2D.IDENTITY
		stage.size_2d_override = Vector2i.ZERO
		_frame_scene()

func _canvas_down(id: int, point: Vector2, toggle: bool, pixel_scale: float) -> void:
	if not world is CanvasItem:
		_report({"kind": "canvas_end", "id": id, "nodes": []})
		return
	canvas_drag_id = id
	canvas.pixel_scale = pixel_scale
	_refresh_gizmo()
	if _handle_down(id, point, toggle, true):
		return
	# ⇧ and ⌥ also change what these handles do.
	var side := canvas.hit_side(point)
	if side >= 0:
		canvas.start_resize(point, side)
		return
	var handle := canvas.hit_handle(point) if not toggle else -1
	if handle >= 0:
		canvas.start_gesture(point, handle)
		return
	var under := canvas.pick(point)
	if toggle or under.is_empty():
		if not toggle:
			_canvas_select("", false)
		canvas.start_box(point, toggle, under)
		return
	# A click on one of several selected nodes keeps them all, to drag them.
	if not canvas.selected.has(under):
		_canvas_select(under, false)
	if canvas.tool == "position":
		canvas.start_gesture(point, handle)

func _canvas_change(id: int, item: CanvasItem, before: Dictionary) -> Dictionary:
	var node := _canvas_node(item, before) if item else {}
	return {"kind": "canvas_end", "id": id, "nodes": [] if node.is_empty() else [node]}

## What a gesture changed on a node, or nothing.
func _canvas_node(item: CanvasItem, before: Dictionary) -> Dictionary:
	var changes := []
	for name: String in before:
		var value: Variant = item.get(name)
		if _same_value(value, before[name]):
			continue
		var fallback: Variant = Vector2.ONE if name == "scale" else type_convert(null, typeof(value))
		changes.append({"name": name, "before": var_to_str(before[name]),
			"after": null if _same_value(value, fallback) else var_to_str(value)})
	return {} if changes.is_empty() else {"path": str(world.get_path_to(item)), "changes": changes, "order": _stored_order(item, "", null)}

func _canvas_end(cancelled: bool) -> void:
	var nodes := []
	if not cancelled:
		for kept: Dictionary in canvas.gesture_items():
			var node := _canvas_node(kept.item, kept.before)
			if not node.is_empty():
				nodes.append(node)
		if canvas.gesture.has("box"):
			_end_canvas_box()
	canvas.restore_gesture()
	_report({"kind": "canvas_end", "id": canvas_drag_id, "nodes": nodes})
	canvas_drag_id = -1

func _end_canvas_box() -> void:
	var box := canvas.gesture
	if not box.moved:
		if box.additive and not str(box.under).is_empty():
			_canvas_select(box.under, true)
		return
	for path in canvas.inside(canvas.marquee):
		if not canvas.selected.has(path):
			canvas.selected.append(path)
	_report_selection(canvas.selected, null)

## Opens the palette of a node. `library` is the one the host has: the same is not sent again.
func _start_cells(payload: Dictionary) -> void:
	painter.camera = camera
	if painter.path != str(payload.path) or not painter.active():
		painter.start(world, str(payload.path))
	var palette := painter.palette(str(payload.signature))
	if not palette.is_empty():
		palette["kind"] = "cells_palette"
		_report(palette)
	# An undo may have brought another selection back.
	_report({"kind": "cells_chosen", "path": painter.path, "count": painter.chosen.size()})

## Shows the TileSet of a layer. `signature` is the one the host has: the same
## is only said to be so, and a picture goes only once.
func _describe_tile_set(payload: Dictionary) -> void:
	var path := str(payload.path)
	var layer := world.get_node_or_null(NodePath(path)) as TileMapLayer if world else null
	var set := layer.tile_set if layer else null
	var found := {"kind": "tile_set", "path": path, "present": set != null, "readonly": "", "set": null, "sources": []}
	if set:
		var place := _tile_set_place(layer, set)
		found.readonly = str(place.error)
		found.set = TileSetEditor.describe(set)
		for index in set.get_source_count():
			var id := set.get_source_id(index)
			var source := set.get_source(id)
			var entry := {"id": id, "name": painter.name_of(id, source), "picture": CellPainter.picture_key(source as TileSetAtlasSource),
				"atlas": null, "scenes": []}
			if source is TileSetAtlasSource:
				entry.atlas = TileSetEditor.describe_atlas(set, source)
			elif source is TileSetScenesCollectionSource:
				entry.scenes = painter.scenes_of(source)
			found.sources.append(entry)
	found.signature = JSON.stringify(found).md5_text()
	if found.signature == str(payload.signature):
		_report({"kind": "tile_set_same"})
		return
	found.pictures = {}
	for entry: Dictionary in found.sources:
		if not entry.picture.is_empty() and not entry.picture in payload.pictures:
			found.pictures[entry.picture] = CellPainter.picture(set.get_source(entry.id))
	_report(found)

## Where a TileSet is written: `file`, or "" for the open scene, and why it cannot change here.
func _tile_set_place(layer: TileMapLayer, set: TileSet) -> Dictionary:
	var file := "" if not _embedded_id(set).is_empty() else _resource_file(set)
	var error := ""
	if _embedded_id(set).is_empty() and file.is_empty():
		error = "Ce TileSet vient d’une scène instanciée ou d’un fichier binaire. Il se lit seulement."
	elif not _properties_editable(layer):
		error = "Ce nœud vient d’une scène instanciée. Son TileSet se lit seulement."
	return {"file": file, "error": error}

func _edit_tile_set(payload: Variant) -> void:
	var reply := {"kind": "tile_set_edit", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var layer := world.get_node_or_null(NodePath(str(payload.path))) as TileMapLayer if world else null
	var set := layer.tile_set if layer else null
	var place := _tile_set_place(layer, set) if set else {"error": "Ce nœud n’a plus de TileSet.", "file": ""}
	if not str(place.error).is_empty():
		reply["error"] = place.error
		_report(reply)
		return
	var id_of := func(resource: Resource) -> String:
		if resource == set and not place.file.is_empty():
			return ""
		return _embedded_id(resource) if place.file.is_empty() else _file_resource_id(resource, place.file)
	reply.merge(TileSetEditor.change(set, payload.change, id_of))
	for step: Dictionary in reply.get("steps", []):
		if step.has("new") and not step.new and str(step.resource).is_empty():
			reply = {"kind": reply.kind, "request": reply.request, "error": "Cette source est enregistrée dans un autre fichier."}
			break
		if step.kind == "file":
			var uid := ResourceLoader.get_resource_uid(step.path)
			step.type = _external_type(ResourceLoader.load(step.path))
			step.uid = ResourceUID.id_to_text(uid) if uid != ResourceUID.INVALID_ID else ""
	reply.merge({"file": place.file, "set": id_of.call(set)})
	_report(reply)

## Shows the SpriteFrames of an animated sprite, in 2D or in 3D. An image goes only once.
func _describe_sprite_frames(payload: Dictionary) -> void:
	var path := str(payload.path)
	var node := world.get_node_or_null(NodePath(path)) if world else null
	var frames := node.get("sprite_frames") as SpriteFrames if node else null
	var found := {"kind": "sprite_frames", "path": path, "present": frames != null, "readonly": "", "file": "", "set": "", "autoplay": "", "clips": []}
	var textures := []
	if frames:
		var id := _embedded_id(frames)
		found.file = _resource_file(frames) if id.is_empty() else ""
		found.set = id
		if id.is_empty() and found.file.is_empty():
			found.readonly = "Ce SpriteFrames vient d’une scène instanciée ou d’un fichier binaire. Il se lit seulement."
		elif not _properties_editable(node):
			found.readonly = "Ce nœud vient d’une scène instanciée. Son SpriteFrames se lit seulement."
		found.autoplay = str(node.get("autoplay"))
		found.clips = SpriteFramesView.describe(frames, textures)
	found.pictures = SpriteFramesView.pictures(textures, payload.pictures)
	_report(found)

## Stops a sprite that played by itself, as in Godot's editor.
func _still_sprite(node: Node, clip: StringName, frame: int, progress: float) -> void:
	if node.call("is_playing"):
		node.call("pause")
		node.set("animation", clip)
		node.call("set_frame_and_progress", frame, progress)

## Shows a frame while the host plays an animation; without one, the node is as its scene has it.
func _show_sprite(payload: Dictionary) -> void:
	var node := world.get_node_or_null(NodePath(str(payload.path))) if world else null
	if not node or not "sprite_frames" in node:
		return
	if not node.has_meta(&"__workbench_sprite"):
		node.set_meta(&"__workbench_sprite", [node.get("animation"), node.get("frame")])
	var shown: Array = node.get_meta(&"__workbench_sprite")
	var clip := StringName(str(payload.clip))
	if clip.is_empty():
		node.remove_meta(&"__workbench_sprite")
	elif node.get("sprite_frames") and (node.get("sprite_frames") as SpriteFrames).has_animation(clip):
		shown = [clip, int(payload.frame)]
	node.set("animation", shown[0])
	node.set("frame", shown[1])
	dirty = true

## The images of the project that go into frames: how a scene names them, and their pixels.
func _describe_picture_files(payload: Variant) -> void:
	var reply := {"kind": "picture_files", "request": int(payload.get("request", 0)) if payload is Dictionary else 0, "files": []}
	var textures := []
	for file: String in payload.files:
		var texture := ResourceLoader.load(file) as Texture2D if ResourceLoader.exists(file) else null
		if not texture:
			reply.error = "%s n’est pas une image du projet." % file.get_file()
			break
		var uid := ResourceLoader.get_resource_uid(file)
		textures.append(texture)
		reply.files.append({"kind": _external_type(texture), "uid": ResourceUID.id_to_text(uid) if uid != ResourceUID.INVALID_ID else "", "path": file,
			"picture": SpriteFramesView.key(texture)})
	reply.pictures = SpriteFramesView.pictures(textures if payload.pixels else [], payload.pictures)
	_report(reply)

## Shows the region of the texture that a property of a node, or of one of its resources, holds.
func _describe_region(payload: Variant) -> void:
	var reply := {"kind": "region", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var node := world.get_node_or_null(NodePath(str(payload.path))) if world else null
	var target := _resolve(node, str(payload.property), true) if node else {}
	var object: Object = target.get("object")
	if object:
		reply.merge(SpriteFramesView.describe_region(object, str(target.property)))
	else:
		reply.error = "Cette région n’est plus dans la scène."
	if reply.has("texture"):
		reply.pictures = SpriteFramesView.pictures([reply.texture], payload.pictures)
		reply.erase("texture")
	_report(reply)

## Finds the particles of a request, which this scene must hold.
func _particles_of(payload: Variant, reply: Dictionary) -> Node2D:
	var node := world.get_node_or_null(NodePath(str(payload.path))) as Node2D if world else null
	if not Particles.handles(node):
		reply.error = "Ces particules ne sont plus dans la scène."
		return null
	return node

## Looks for some seconds where particles go. The answer comes at the end.
func _measure_particles(payload: Variant) -> void:
	var reply := {"kind": "particles_area", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var node := _particles_of(payload, reply) as GPUParticles2D
	if node:
		particles.begin_measure(reply.request, node, clampf(float(payload.seconds), 0.1, 25.0))
	else:
		_report(reply)

## Makes the particles start from the pixels of an image: the lines of the node,
## or a scene whose only node has a material with the new textures.
func _mask_particles(payload: Variant) -> void:
	var reply := {"kind": "particles_mask", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var node := _particles_of(payload, reply)
	var material := (node as GPUParticles2D).process_material as ParticleProcessMaterial if node is GPUParticles2D else null
	if node is GPUParticles2D and not material:
		reply.error = "Ces particules n’ont pas de ParticleProcessMaterial."
	elif node:
		reply.merge(Particles.mask(payload))
	if reply.has("error"):
		_report(reply)
		return
	var changes := Particles.cpu_changes(reply) if not material else Particles.gpu_changes(reply)
	for key: String in ["points", "normals", "colors"]:
		reply.erase(key)
	if not material:
		var copy := node.duplicate(0) as Node2D
		var lines := []
		for name: String in changes:
			var before: Variant = node.get(name)
			copy.set(name, changes[name])
			lines.append({"name": name, "before": _scene_text(before, node),
				"after": null if _same_value(changes[name], _property_default(node, name)) else _scene_text(changes[name], node)})
		reply.node = {"path": str(payload.path), "changes": lines, "order": _stored_order(copy, "", null)}
		copy.free()
	else:
		reply.resource = _embedded_id(material)
		reply.file = _resource_file(material) if str(reply.resource).is_empty() else ""
		if str(reply.resource).is_empty() and str(reply.file).is_empty():
			reply.error = "Ce matériau vient d’une scène instanciée ou d’un fichier binaire. Il se lit seulement."
		else:
			var donor := GPUParticles2D.new()
			donor.process_material = ParticleProcessMaterial.new()
			var whole := material.duplicate() as ParticleProcessMaterial
			for name: String in changes:
				donor.process_material.set(name, changes[name])
				whole.set(name, changes[name])
			reply.donor = Particles.text_of(donor)
			reply.names = changes.keys()
			reply.order = _stored_order(whole, "", null)
			donor.free()
	_report(reply)

## Makes the same nodes in another class, each in a scene of its own.
func _change_types(payload: Variant) -> void:
	var reply := {"kind": "change_type", "request": int(payload.get("request", 0)) if payload is Dictionary else 0, "nodes": []}
	var type := str(payload["class"])
	if not ClassDB.can_instantiate(type) or not ClassDB.is_parent_class(type, "Node"):
		reply.error = "%s ne se crée pas dans une scène." % type
	for path: String in payload.paths:
		if reply.has("error"):
			break
		var node := world.get_node_or_null(NodePath(path)) if world else null
		if not node:
			reply.error = "Un des nœuds n’est plus dans la scène."
			break
		if node == world and not ClassDB.is_parent_class(type, "Node3D") and not ClassDB.is_parent_class(type, "CanvasItem"):
			reply.error = "L’aperçu n’ouvre pas encore une scène dont la racine est un %s." % type
			break
		var script := _detached_script(node)
		var refused := NodeTypes.refusal(script, type)
		if refused.is_empty() and script and not str(payload.script).is_empty():
			refused = "%s a déjà un script : détachez-le d’abord." % node.name
		if not refused.is_empty():
			reply.error = refused
			break
		var copy := ClassDB.instantiate(type) as Node
		NodeTypes.carry(node, copy, _scene_value)
		reply.nodes.append({"path": path, "donor": Particles.text_of(copy), "lost": NodeTypes.lost_signals(node.get_class(), type),
			"kept": node.get_meta(&"__workbench_script_values", {}).keys()})
		copy.free()
	_report(reply)

## The same particles on the other processor, in a scene of their own.
func _convert_particles(payload: Variant) -> void:
	var reply := {"kind": "particles_convert", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var node := _particles_of(payload, reply)
	if node:
		var copy := Particles.converted(node, _scene_value)
		var refused := NodeTypes.refusal(_detached_script(node), copy.get_class())
		if refused.is_empty():
			reply.node = {"path": str(payload.path), "donor": Particles.text_of(copy), "lost": NodeTypes.lost_signals(node.get_class(), copy.get_class()),
				"kept": node.get_meta(&"__workbench_script_values", {}).keys()}
		else:
			reply.error = refused
		copy.free()
	_report(reply)

## Answers a stroke with the line of its cells before and after, for the host to write.
func _end_cells(id: int, cancelled: bool) -> void:
	var result := painter.finish(cancelled)
	var reply := {"kind": "cells_end", "id": id, "path": painter.path, "property": painter.property()}
	for key: String in ["error", "picked", "chosen", "pasting"]:
		if result.has(key):
			reply[key] = result[key]
	if result.has("after"):
		var node := painter.node()
		painted_before = result.before
		reply.order = _stored_order(node, painter.property(), result.after)
		var default: Variant = _property_default(node, painter.property())
		reply.before = _cells_text(result.before, default)
		reply.after = _cells_text(result.after, default)
	_report(reply)

## A value of cells as a scene may hold it: `plain`, and `packed` as Godot
## writes a long array. null for the default, which the scene leaves out.
func _cells_text(value: Variant, default: Variant) -> Variant:
	if value == default:
		return null
	if value is PackedByteArray:
		return {"plain": var_to_str(value) if value.size() <= CellPainter.PLAIN_BYTES else "",
			"packed": 'PackedByteArray("%s")' % Marshalls.raw_to_base64(value)}
	return {"plain": var_to_str(value), "packed": ""}

func _canvas_place(payload: Dictionary) -> void:
	var point: Variant = null
	var parent := world.get_node_or_null(NodePath(str(payload.parent))) as CanvasItem
	if world is CanvasItem and parent and (parent == world or parent.owner == world) and not _is_inherited(parent):
		var transform := parent.get_global_transform_with_canvas()
		if transform.is_finite() and transform.determinant() != 0.0:
			var local := (transform.affine_inverse() * Vector2(float(payload.x), float(payload.y))).round()
			if local.is_finite():
				point = [local.x, local.y, 0.0]
	_report({"kind": "placement", "id": int(payload.id), "position": point})

func _canvas_preset(payload: Dictionary) -> void:
	var id := int(payload.id)
	var item := world.get_node_or_null(NodePath(str(payload.path))) as Control
	var preset := int(payload.preset)
	if not canvas.can_transform(item) or preset < Control.PRESET_TOP_LEFT or preset > Control.PRESET_FULL_RECT:
		var reply := _canvas_change(id, null, {})
		reply["error"] = "Choisissez un préréglage pour un Control local hors conteneur."
		_report(reply)
		return
	var before := {}
	for name: String in CanvasPreview.ANCHORS + CanvasPreview.OFFSETS:
		before[name] = item.get(name)
	item.set_anchors_and_offsets_preset(preset as Control.LayoutPreset, Control.PRESET_MODE_KEEP_SIZE)
	var reply := _canvas_change(id, item, before)
	for side in CanvasPreview.ANCHORS.size():
		item.set_anchor(side, before[CanvasPreview.ANCHORS[side]], true, true)
	for side in CanvasPreview.OFFSETS.size():
		item.set_offset(side, before[CanvasPreview.OFFSETS[side]])
	_report(reply)

func _canvas_anchor(payload: Dictionary) -> void:
	var id := int(payload.id)
	var item := world.get_node_or_null(NodePath(str(payload.path))) as Control
	var name := str(payload.name)
	var side := CanvasPreview.ANCHORS.find(name)
	if side < 0 or not canvas.can_transform(item) or not is_finite(float(payload.value)):
		var reply := _canvas_change(id, null, {})
		reply["error"] = "Cette ancre doit appartenir à un Control local hors conteneur."
		_report(reply)
		return
	var offset := str(CanvasPreview.OFFSETS[side])
	var before := {name: item.get_anchor(side), offset: item.get_offset(side)}
	item.set_anchor(side, float(payload.value), false, false)
	var reply := _canvas_change(id, item, before)
	item.set_anchor(side, before[name], true, false)
	item.set_offset(side, before[offset])
	_report(reply)

func _canvas_select(path: String, toggle: bool) -> void:
	var target := world.get_node_or_null(NodePath(path)) if not path.is_empty() else null
	if not toggle:
		canvas.clear_selection()
	if target:
		if toggle and canvas.selected.has(path):
			canvas.selected.erase(path)
		else:
			canvas.selected.append(path)
	_report_selection(canvas.selected, null)

func _frame_scene() -> void:
	var merged := AABB()
	var found := false
	for node: MeshInstance3D in world.find_children("*", "MeshInstance3D", true, false):
		if not node.mesh or not node.is_visible_in_tree():
			continue
		var box := node.global_transform * node.get_aabb()
		merged = merged.merge(box) if found else box
		found = true
	if not found:
		for map: GridMap in world.find_children("*", "GridMap", true, false):
			merged = merged.merge(_grid_bounds(map)) if found else _grid_bounds(map)
			found = true
	pivot = merged.get_center() if found else (world as Node3D).global_position
	scene_center = pivot
	scene_radius = maxf(1.0, merged.size.length() * 0.5) if found else 50.0
	distance = maxf(2.0, merged.size.length() * 1.25) if found else 8.0
	camera.far = maxf(4000.0, distance * 10.0)
	_place_camera()

## Turns the active view to a side of the world, or changes its projection. The
## view turns on from there when it is dragged, as in Godot.
func _turn_view(to: String) -> void:
	axis = to
	if VIEW_AXES.has(to):
		pitch = VIEW_AXES[to].x
		yaw = VIEW_AXES[to].y
	_place_camera()
	_report_views()

func _place_camera() -> void:
	if axis.is_empty():
		camera.projection = Camera3D.PROJECTION_PERSPECTIVE
		camera.transform = Transform3D(Basis.from_euler(Vector3(pitch, yaw, 0)), pivot).translated_local(Vector3(0, 0, distance))
		return
	# An orthographic view shows as much as the perspective view at this distance. It
	# stands just outside the scene: farther, the scene's fog would hide everything.
	var direction: Vector2 = VIEW_AXES.get(axis, Vector2(pitch, yaw))
	camera.projection = Camera3D.PROJECTION_ORTHOGONAL
	camera.size = 2.0 * distance * tan(deg_to_rad(camera.fov) * 0.5)
	var back := scene_radius + pivot.distance_to(scene_center) + 1.0
	camera.transform = Transform3D(Basis.from_euler(Vector3(direction.x, direction.y, 0)), pivot).translated_local(Vector3(0, 0, back))

func _verify_box_pixels() -> void:
	probe_marquee = false
	RenderingServer.force_sync()
	var image := inner.get_texture().get_image()
	var box := marquee.bounds
	for edge in [Vector2(box.get_center().x, box.position.y), Vector2(box.get_center().x, box.end.y)]:
		for y in range(int(edge.y) - 2, int(edge.y) + 3):
			var x := int(edge.x)
			if not Rect2i(Vector2i.ZERO, image.get_size()).has_point(Vector2i(x, y)):
				continue
			var pixel := image.get_pixel(x, y)
			if absf(pixel.r - BoxSelection.STROKE.r) < 0.09 and absf(pixel.g - BoxSelection.STROKE.g) < 0.09 and pixel.b > 0.9:
				_report({"kind": "box_drawn"})
				return
	_error("Le contour du rectangle de sélection est absent du rendu.")

func _probe_box(kind: String) -> void:
	var first := world.get_node("ExtraFloor1") as MeshInstance3D
	var second := world.get_node("ExtraFloor2") as MeshInstance3D
	var candidates: Array[Rect2] = []
	var expected: Array[Node3D] = []
	match kind:
		"empty":
			for x in [0.05, 0.85]:
				for y in [0.05, 0.85]:
					candidates.append(Rect2(Vector2(inner.size) * Vector2(x, y), Vector2(32, 24)))
		"pair":
			expected.assign([first, second])
			var a := camera.unproject_position(first.to_global(first.get_aabb().get_center()))
			var b := camera.unproject_position(second.to_global(second.get_aabb().get_center()))
			candidates.append(Rect2(a, b - a).abs().grow(12))
		"first", "second":
			var target := first if kind == "first" else second
			expected.append(target)
			var box := target.get_aabb()
			for x in [0.5, 0.22, 0.78]:
				for y in [0.5, 0.22, 0.78]:
					for z in [0.5, 0.22, 0.78]:
						var point := camera.unproject_position(target.to_global(box.position + box.size * Vector3(x, y, z)))
						candidates.append(Rect2(point - Vector2(8, 8), Vector2(16, 16)))
	_refresh_gizmo()
	for rect in candidates:
		var start := rect.end if kind == "pair" else rect.position
		var end := rect.position if kind == "pair" else rect.end
		if not Rect2(Vector2.ZERO, inner.size).has_point(start) or not Rect2(Vector2.ZERO, inner.size).has_point(end):
			continue
		if not gizmo._hit(start).is_empty() or marquee.hits(camera, meshes, rect) != expected:
			continue
		probe_marquee = kind == "pair"
		_report({"kind": "box_probe", "start": _global(start), "end": _global(end), "size": [full_size.x, full_size.y]})
		return
	_error("Aucun rectangle de test disponible pour '%s'." % kind)

func _probe_selection(path: String) -> void:
	for node in selected_nodes:
		if node is MeshInstance3D and node.material_overlay != overlay:
			_error("Surbrillance manquante pour un nœud sélectionné.")
			return
	var target := world.get_node_or_null(NodePath(path)) as MeshInstance3D if not path.is_empty() else null
	var candidates := PackedVector2Array()
	if target:
		var bounds := target.get_aabb()
		for x in [0.5, 0.22, 0.78]:
			for y in [0.5, 0.22, 0.78]:
				for z in [0.5, 0.22, 0.78]:
					var anchor := target.to_global(bounds.position + bounds.size * Vector3(x, y, z))
					if not camera.is_position_behind(anchor):
						candidates.append(camera.unproject_position(anchor))
	else:
		for x in [0.05, 0.95, 0.5]:
			for y in [0.05, 0.95]:
				candidates.append(Vector2(inner.size) * Vector2(x, y))
	_refresh_gizmo()
	for point in candidates:
		if Rect2(Vector2.ZERO, inner.size).has_point(point) and gizmo._hit(point).is_empty() and _pick(point) == target:
			_report({"kind": "selection_probe", "point": _global(point), "size": [full_size.x, full_size.y]})
			return
	_error("Impossible de trouver un point de sélection pour '%s'." % path)

## Where the cells of a GridMap are.
func _grid_bounds(map: GridMap) -> AABB:
	var cells := CellPainter.used_cells(map)
	return map.global_transform * AABB(cells.position * map.cell_size, cells.size.max(Vector3.ONE * 4) * map.cell_size)

func _frame_selection() -> void:
	if selected_nodes.is_empty():
		if world:
			_frame_scene()
		return
	if selected_nodes.size() == 1 and selected is GridMap:
		var cells := _grid_bounds(selected as GridMap)
		pivot = cells.get_center()
		distance = maxf(2.0, cells.size.length() * 1.2)
	elif selected_nodes.size() == 1:
		pivot = selected.global_position
		var mesh := selected as MeshInstance3D
		distance = maxf(2.0, (mesh.global_transform * mesh.get_aabb()).size.length() * 1.8) if mesh else minf(distance, 10.0)
	else:
		var bounds := AABB(selected.global_position, Vector3.ZERO)
		for node in selected_nodes:
			var mesh := node as MeshInstance3D
			bounds = bounds.merge(mesh.global_transform * mesh.get_aabb() if mesh else AABB(node.global_position, Vector3.ZERO))
		pivot = bounds.get_center()
		distance = maxf(2.0, bounds.size.length() * 1.8)
	_place_camera()

func _place_node(id: int, point: Vector2, parent: Node3D) -> void:
	if not parent or not parent.global_transform.is_finite() or parent.global_basis.determinant() == 0.0:
		_report({"kind": "placement", "id": id, "position": null})
		return
	var from := camera.project_ray_origin(point)
	var ray := camera.project_ray_normal(point)
	var hit := _pick_surface(from, ray)
	var position: Vector3
	if not hit.is_empty():
		position = hit.point
	else:
		var ground := Plane(Vector3.UP, world.global_position)
		var on_ground: Variant = ground.intersects_ray(from, ray)
		if on_ground != null and from.distance_squared_to(on_ground) <= camera.far * camera.far:
			position = on_ground
		else:
			var view_plane := Plane(camera.global_basis.z, pivot)
			var at_pivot: Variant = view_plane.intersects_ray(from, ray)
			if at_pivot == null:
				_report({"kind": "placement", "id": id, "position": null})
				return
			position = at_pivot
	var local := parent.to_local(position)
	if not local.is_finite():
		_report({"kind": "placement", "id": id, "position": null})
		return
	_report({"kind": "placement", "id": id, "position": _axes(local)})

func _pick(point: Vector2) -> MeshInstance3D:
	var hit := _pick_surface(camera.project_ray_origin(point), camera.project_ray_normal(point))
	return hit.get("node") as MeshInstance3D

func _pick_surface(from: Vector3, direction: Vector3) -> Dictionary:
	var to := from + direction * camera.far
	var nearest := INF
	var hit := {}
	for id in RenderingServer.instances_cull_ray(from, to, inner.find_world_3d().scenario):
		var item := instance_from_id(id) as MeshInstance3D
		if not item or (item != world and not world.is_ancestor_of(item)) or not item.is_visible_in_tree() or absf(item.global_basis.determinant()) < 0.000001:
			continue
		var inverse := item.global_transform.affine_inverse()
		var at: Variant = item.get_aabb().intersects_segment(inverse * from, inverse * to)
		if at == null:
			continue
		var world_point: Vector3 = item.global_transform * at
		var gap := from.distance_squared_to(world_point)
		if gap < nearest:
			nearest = gap
			hit = {"node": item, "point": world_point}
	return hit

func _select(target: Node3D, report := true, toggle := false) -> void:
	var next: Array[Node3D] = []
	if toggle:
		next.assign(selected_nodes)
	if target:
		if toggle and next.has(target):
			next.erase(target)
		else:
			next.append(target)
	_set_selection(next, report)

func _set_selection(next: Array[Node3D], report := true) -> void:
	gizmo_enabled = false
	selected_nodes = next
	selected = null if next.is_empty() else next.back()
	var highlighted := {}
	for node in next:
		var mesh := node as MeshInstance3D
		if mesh:
			highlighted[mesh] = true
			if not painted.has(mesh):
				painted[mesh] = mesh.material_overlay
				mesh.material_overlay = overlay
	for mesh in painted.keys():
		if not highlighted.has(mesh):
			mesh.material_overlay = painted[mesh]
			painted.erase(mesh)
	if report:
		var paths: Array[String] = []
		for node in next:
			paths.append(str(world.get_path_to(node)))
		_report_selection(paths, _pose(selected))

func _report_selection(paths: Array, pose: Variant) -> void:
	var message := {"kind": "selection", "paths": paths, "pose": pose, "select": last_select}
	if ending_click >= 0:
		message["ends"] = ending_click
	_report(message)

func _axes(value: Vector3) -> Array:
	return [value.x, value.y, value.z]

func _transform_values(transform: Transform3D) -> Dictionary:
	var basis := transform.basis
	return {"position": _axes(transform.origin),
		"basis": [basis.x.x, basis.y.x, basis.z.x, basis.x.y, basis.y.y, basis.z.y, basis.x.z, basis.y.z, basis.z.z]}

func _pose(node: Node3D) -> Variant:
	if not node or not node.transform.is_finite():
		return null
	var can_decompose := _orthogonal_basis(node.basis)
	var values := _transform_values(node.transform)
	values["rotation"] = _axes(node.rotation) if can_decompose else null
	values["rotation_degrees"] = _axes(node.rotation_degrees) if can_decompose else null
	values["scale"] = _axes(node.scale) if can_decompose else null
	return values

## Walk dependencies before loading the scene. The loader also sees inherited
## scenes and binary scenes, and provides a fallback path for unresolved UIDs.
func _depends_on_scene(resource: String, scene: String) -> bool:
	var pending: Array[String] = [resource]
	var visited := {}
	while not pending.is_empty():
		var path: String = pending.pop_back()
		path = path.simplify_path()
		if path == scene:
			return true
		if visited.has(path):
			continue
		visited[path] = true
		for dependency in ResourceLoader.get_dependencies(path):
			var parts := dependency.split("::", true, 2)
			var target := parts[0]
			if target.begins_with("uid://"):
				var uid := ResourceUID.text_to_id(target)
				target = ResourceUID.get_id_path(uid) if ResourceUID.has_id(uid) else parts[parts.size() - 1]
			if target.begins_with("res://"):
				pending.append(target)
	return false

func _instance_target(payload: Dictionary) -> void:
	var reply := {"kind": "instance_target", "request": int(payload.request)}
	var parent := world.get_node_or_null(NodePath(payload.parent))
	if not parent or (parent != world and parent.owner != world):
		reply.error = "Le nœud choisi n’appartient pas à la scène ouverte."
	elif _depends_on_scene(payload.resource, payload.scene):
		reply.error = "Cette scène créerait une boucle d’instances avec la scène ouverte."
	else:
		var packed := ResourceLoader.load(payload.resource, "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
		if packed and packed.get_state().get_node_count() > 0:
			if world is CanvasItem:
				var state := packed.get_state()
				var root_type := state.get_node_type(0)
				while root_type.is_empty() and state.get_base_scene_state():
					state = state.get_base_scene_state()
					root_type = state.get_node_type(0)
				if not parent is CanvasItem or not ClassDB.is_parent_class(root_type, &"CanvasItem") \
						or (parent is Container and not ClassDB.is_parent_class(root_type, &"Control")):
					reply.error = "Cette scène 2D ne convient pas au parent choisi."
					_report(reply)
					return
			# Let Godot choose the name with the project's naming settings.
			var siblings := Node.new()
			for child in parent.get_children(true):
				var existing := Node.new()
				existing.name = child.name
				siblings.add_child(existing)
			var instance := Node.new()
			instance.name = packed.get_state().get_node_name(0)
			siblings.add_child(instance, true)
			reply.name = str(instance.name)
			siblings.free()
		else:
			reply.error = "Godot ne peut pas lire la scène à instancier."
	_report(reply)

func _reparent(payload: Dictionary) -> void:
	var reply := {"kind": "reparent", "request": int(payload.request)}
	var node := world.get_node_or_null(NodePath(payload.source)) as Node3D
	var parent := world.get_node_or_null(NodePath(payload.parent))
	if not node or node == world or node.owner != world or not parent or node == parent or node.is_ancestor_of(parent):
		reply.error = "Seul un nœud 3D local peut être déplacé hors de son sous-arbre."
		_report(reply)
		return

	var global := node.global_transform
	var local := global
	if parent is Node3D and not node.top_level:
		var parent_transform: Transform3D = parent.global_transform
		if not parent_transform.is_finite() or parent_transform.basis.determinant() == 0.0:
			reply.error = "La transformation du nouveau parent ne peut pas être inversée."
			_report(reply)
			return
		local = parent_transform.affine_inverse() * global
	if not local.is_finite() or not global.is_finite():
		reply.error = "La transformation du nœud est hors limites."
		_report(reply)
		return

	# Use the source Euler order and Godot's decomposition without editing the live node.
	var probe := Node3D.new()
	probe.rotation_order = node.rotation_order
	probe.transform = local
	reply.before = _pose(node)
	reply.after = _pose(probe)
	probe.free()
	reply.world_pose = _transform_values(global)
	var tracks: Array[Dictionary] = []
	_collect_reparent_tracks(world, tracks)
	reply.tracks = tracks
	_report(reply)

func _collect_reparent_tracks(node: Node, tracks: Array[Dictionary]) -> void:
	var mixer := node as AnimationMixer
	if mixer:
		var root := mixer.get_node_or_null(mixer.root_node)
		var root_path: Variant = str(world.get_path_to(root)) if root and (root == world or world.is_ancestor_of(root)) else null
		for animation_name in mixer.get_animation_list():
			var animation := mixer.get_animation(animation_name)
			for index in animation.get_track_count():
				tracks.append({"resource": _animation_resource(animation), "root": root_path,
					"index": index, "path": str(animation.track_get_path(index))})
	for child in node.get_children():
		_collect_reparent_tracks(child, tracks)

## Runs a handler the host awaits by request number. A script error stops only
## the handler, so the host still gets an answer instead of waiting forever.
func _answer(kind: String, tail: String, handler: Callable) -> void:
	var payload: Variant = JSON.parse_string(tail)
	var request := int(payload.get("request", 0)) if payload is Dictionary else 0
	answered_request = -1
	handler.call(payload)
	if answered_request != request:
		if kind in ["project_action", "project_autoload"]:
			kind = "project_edit"
		_report({"kind": kind, "request": request,
			"error": "Godot n’a pas pu terminer cette modification. Le détail est dans la Sortie."})

func _add_shader_checkers() -> void:
	var view := SubViewport.new()
	view.size = Vector2i(2, 2)
	view.own_world_3d = true
	view.render_target_update_mode = SubViewport.UPDATE_ONCE
	add_child(view)
	var camera := Camera3D.new()
	view.add_child(camera)
	for mode: String in ["spatial", "canvas_item", "sky"]:
		var shader := Shader.new()
		shader.code = "shader_type %s;\n%s" % [mode, "void sky() {}\n" if mode == "sky" else ""]
		var material := ShaderMaterial.new()
		material.shader = shader
		shader_checkers[mode] = shader
		match mode:
			"spatial":
				var mesh := MeshInstance3D.new()
				mesh.mesh = QuadMesh.new()
				mesh.position = Vector3(0, 0, -1)
				mesh.material_override = material
				view.add_child(mesh)
			"canvas_item":
				var rect := ColorRect.new()
				rect.size = Vector2(2, 2)
				rect.material = material
				view.add_child(rect)
			"sky":
				var environment := Environment.new()
				environment.background_mode = Environment.BG_SKY
				environment.sky = Sky.new()
				environment.sky.sky_material = material
				camera.environment = environment

## The errors Godot finds in a shader's code, for the shader types the
## checkers draw. Other types and includes are not checked.
func _check_shader(path: String, code: String) -> Array:
	var found := RegEx.create_from_string("(?m)^\\s*shader_type\\s+(\\w+)").search(code)
	var mode := found.get_string(1) if found else ""
	if path.ends_with(".gdshaderinc") or not shader_checkers.has(mode):
		return []
	return _compile_shader(shader_checkers[mode], code)

## A picture of a resource: a file of the project, or a property of a node
## of the scene, named as the inspector names it (material_override›albedo_texture).
func _request_preview(payload: Dictionary) -> void:
	var resource: Variant = null
	if payload.has("file"):
		if ResourceLoader.exists(payload.file):
			resource = load(payload.file)
	elif payload.has("item"):
		var library := painter.grid.mesh_library if is_instance_valid(painter.grid) else null
		if library and int(payload.item) in library.get_item_list():
			resource = library.get_item_preview(int(payload.item))
			if not resource:
				resource = library.get_item_mesh(int(payload.item))
	elif world:
		var node := world.get_node_or_null(NodePath(payload.node))
		var found := _resolve(node, payload.property, true) if node else {}
		if not found.is_empty():
			resource = _scene_value(found.object, found.property)
	if resource is Resource:
		previews.request(payload.key, resource)
		dirty = true
	else:
		_report_preview({"key": payload.key, "error": "Rien à montrer."})

func _report_preview(picture: Dictionary) -> void:
	picture["kind"] = "resource_preview"
	_report(picture)

## Gives `shader` the `code`, and returns the errors Godot found compiling it.
func _compile_shader(shader: Shader, code: String) -> Array:
	shader_errors.errors = []
	# What Godot prints while it compiles stays out of the host's Sortie:
	# the panel and Sortie show the errors their own way.
	print("__workbench_quiet_begin")
	printerr("__workbench_quiet_begin")
	shader_errors.collecting = true
	shader.code = code
	shader_errors.collecting = false
	print("__workbench_quiet_end")
	printerr("__workbench_quiet_end")
	return shader_errors.errors

## The settings of the project: the list, or an edit of one entry of its file.
func _project(payload: Variant, kind: String) -> void:
	var reply: Dictionary = {"project_list": project_settings.list, "project_edit": project_settings.edit,
		"project_action": project_settings.edit_action, "project_autoload": project_settings.edit_autoload}[kind].call(payload)
	_report(reply.merged({"kind": "project_list" if kind == "project_list" else "project_edit", "request": int(payload.get("request", 0))}))

## The import settings of a file: the list, or an edit of its `.import`.
func _import(payload: Variant, kind: String) -> void:
	var reply: Dictionary = import_settings.list(payload) if kind == "import_list" else import_settings.edit(payload)
	_report(reply.merged({"kind": kind, "request": int(payload.get("request", 0))}))

## The export presets: the list, or an edit of their file.
func _export(payload: Variant, kind: String) -> void:
	var reply: Dictionary = {"export_list": export_settings.list, "export_edit": export_settings.edit,
		"export_add": export_settings.add, "export_remove": export_settings.remove}[kind].call(payload)
	_report(reply.merged({"kind": "export_list" if kind == "export_list" else "export_edit", "request": int(payload.get("request", 0))}))

func _report(message: Dictionary) -> void:
	if captured != null:
		captured.append(message)
		return
	if message.has("request"):
		answered_request = int(message.request)
	var text := JSON.stringify(message, "", true, true)
	# Godot leaves control characters as they are, which JSON forbids.
	for found in control_characters.search_all(text):
		text = text.replace(found.get_string(), "\\u%04x" % found.get_string().unicode_at(0))
	bridge.send_message(text)

func _animation_rows() -> Array[Dictionary]:
	var players: Array[Dictionary] = []
	if world:
		_collect_players(world, players)
	return players

func _sound_name(stream: AudioStream) -> String:
	if not stream:
		return "Aucun son"
	return stream.get_class() if stream.resource_path.is_empty() or "::" in stream.resource_path else stream.resource_path.get_file()

func _collect_players(node: Node, players: Array[Dictionary]) -> void:
	var player := node as AnimationPlayer
	if player:
		var clips: Array[Dictionary] = []
		for name in player.get_animation_list():
			var animation := player.get_animation(name)
			var tracks: Array[Dictionary] = []
			for track in animation.get_track_count():
				var kind := animation.track_get_type(track)
				var keys: Array[float] = []
				for key in mini(animation.track_get_key_count(track), 1000):
					keys.append(animation.track_get_key_time(track, key))
				var row := {}
				if kind == Animation.TYPE_BEZIER:
					# The curve view draws each key's value and handles, as Godot evaluates them.
					var curve := []
					for key in keys.size():
						var handle_in := animation.bezier_track_get_key_in_handle(track, key)
						var handle_out := animation.bezier_track_get_key_out_handle(track, key)
						curve.append([animation.bezier_track_get_key_value(track, key), handle_in.x, handle_in.y, handle_out.x, handle_out.y])
					var modes: Variant = (animation.get("tracks/%d/keys" % track) as Dictionary).get("handle_modes")
					row["curve"] = curve
					row["modes"] = Array(modes).slice(0, keys.size()) if modes is PackedInt32Array else []
				elif kind == Animation.TYPE_METHOD:
					row["labels"] = range(keys.size()).map(func(key: int) -> String: return str(animation.method_track_get_name(track, key)))
				elif kind == Animation.TYPE_AUDIO:
					row["labels"] = range(keys.size()).map(func(key: int) -> String: return _sound_name(animation.audio_track_get_key_stream(track, key)))
					row["spans"] = range(keys.size()).map(func(key: int) -> float: return AnimationCalls.heard_for(animation, track, key))
					row["blend"] = animation.audio_track_is_use_blend(track)
				row.merge({"path": str(animation.track_get_path(track)), "type": TRACK_KINDS[kind], "keys": keys,
					"enabled": animation.track_is_enabled(track), "interp": animation.track_get_interpolation_type(track),
					"loop_wrap": animation.track_get_interpolation_loop_wrap(track),
					"previewed": animation.track_is_enabled(track) and kind in [Animation.TYPE_VALUE, Animation.TYPE_BEZIER,
						Animation.TYPE_POSITION_3D, Animation.TYPE_ROTATION_3D, Animation.TYPE_SCALE_3D, Animation.TYPE_BLEND_SHAPE, Animation.TYPE_AUDIO]})
				tracks.append(row)
			var library := str(player.find_animation_library(animation))
			clips.append({"name": str(name), "length": animation.length, "loop": animation.loop_mode != Animation.LOOP_NONE,
				"loop_mode": animation.loop_mode, "step": animation.step, "resource": _animation_resource(animation),
				"library": library, "library_resource": _scene_resource(player.get_animation_library(library)), "tracks": tracks})
		var libraries := []
		for library in player.get_animation_library_list():
			libraries.append({"name": str(library), "resource": _scene_resource(player.get_animation_library(library))})
		players.append({"path": str(world.get_path_to(player)), "local": player == world or player.owner == world,
			"autoplay": str(player.get_meta(&"__workbench_autoplay", player.autoplay)), "animations": clips,
			"libraries": libraries})
	for child in node.get_children():
		_collect_players(child, players)

## Samples every previewable track at one time and writes the values, without running the player.
## Method and animation tracks are skipped so the preview has no side effects.
## Sounds are heard only while the preview plays.
func _pose_animation(payload: Variant) -> void:
	if not world or not payload is Dictionary or not payload.get("player") is String or not payload.get("animation") is String:
		_error("Impossible de prévisualiser cette animation.")
		return
	var player := world.get_node_or_null(NodePath(payload.player)) as AnimationPlayer
	if not player or not player.has_animation(payload.animation):
		_error("Cette animation n’existe plus dans la scène ouverte.")
		return
	var animation := player.get_animation(payload.animation)
	var root := player.get_node_or_null(player.root_node)
	var time := clampf(float(payload.get("time", 0.0)), 0.0, animation.length)
	var applied := 0
	for track in animation.get_track_count():
		var path := animation.track_get_path(track)
		var node := root.get_node_or_null(NodePath(path.get_concatenated_names())) if root else null
		if not node or not animation.track_is_enabled(track) or animation.track_get_key_count(track) == 0:
			continue
		var target := str(path.get_concatenated_subnames())
		var value: Variant
		var kind := ""
		match animation.track_get_type(track):
			Animation.TYPE_VALUE:
				kind = "property"
				value = animation.value_track_interpolate(track, time)
			Animation.TYPE_BEZIER:
				kind = "property"
				value = animation.bezier_track_interpolate(track, time)
			Animation.TYPE_POSITION_3D:
				kind = "position"
				value = animation.position_track_interpolate(track, time)
			Animation.TYPE_ROTATION_3D:
				kind = "rotation"
				value = animation.rotation_track_interpolate(track, time)
			Animation.TYPE_SCALE_3D:
				kind = "scale"
				value = animation.scale_track_interpolate(track, time)
			Animation.TYPE_BLEND_SHAPE:
				kind = "blend_shape"
				value = animation.blend_shape_track_interpolate(track, time)
		if kind.is_empty() or not _animated_value_valid(node, kind, target):
			continue
		var key := "%d %s %s" % [node.get_instance_id(), kind, target]
		if not animation_snapshot.has(key):
			animation_snapshot[key] = [node, kind, target, _animated_value(node, kind, target)]
		_set_animated_value(node, kind, target, value)
		applied += 1
	sounds.muted = payload.get("probe", false)
	if payload.get("playing", false):
		sounds.hear(animation, "%s %s" % [payload.player, payload.animation], root, time, self)
	else:
		sounds.stop()
	if payload.get("probe", false):
		var changed := 0
		for entry: Array in animation_snapshot.values():
			changed += int(_animated_value(entry[0], entry[1], entry[2]) != entry[3])
		_report({"kind": "animation_probe", "time": time, "applied": applied, "changed": changed, "heard": sounds.heard})

## Writes back the values from before the preview, oldest last so that it wins.
func _reset_animation() -> void:
	if animation_snapshot.is_empty():
		return
	var entries := animation_snapshot.values()
	entries.reverse()
	var mismatched := 0
	for entry: Array in entries:
		if is_instance_valid(entry[0]):
			_set_animated_value(entry[0], entry[1], entry[2], entry[3])
	for entry: Array in entries:
		if is_instance_valid(entry[0]):
			mismatched += int(_animated_value(entry[0], entry[1], entry[2]) != entry[3])
	animation_snapshot.clear()
	_report({"kind": "animation_reset", "restored": entries.size(), "mismatched": mismatched})

func _animated_value_valid(node: Node, kind: String, target: String) -> bool:
	match kind:
		"property":
			return not target.is_empty()
		"blend_shape":
			return node is MeshInstance3D and (node as MeshInstance3D).find_blend_shape_by_name(target) >= 0
		_:
			if target.is_empty():
				return node is Node3D
			return node is Skeleton3D and (node as Skeleton3D).find_bone(target) >= 0

func _animated_value(node: Node, kind: String, target: String) -> Variant:
	var skeleton := node as Skeleton3D if not target.is_empty() else null
	var bone := skeleton.find_bone(target) if skeleton else -1
	match kind:
		"property":
			return node.get_indexed(NodePath(target))
		"blend_shape":
			var mesh := node as MeshInstance3D
			return mesh.get_blend_shape_value(mesh.find_blend_shape_by_name(target))
		"position":
			return skeleton.get_bone_pose_position(bone) if skeleton else (node as Node3D).position
		"rotation":
			return skeleton.get_bone_pose_rotation(bone) if skeleton else (node as Node3D).quaternion
		_:
			return skeleton.get_bone_pose_scale(bone) if skeleton else (node as Node3D).scale

func _set_animated_value(node: Node, kind: String, target: String, value: Variant) -> void:
	var skeleton := node as Skeleton3D if not target.is_empty() else null
	var bone := skeleton.find_bone(target) if skeleton else -1
	match kind:
		"property":
			node.set_indexed(NodePath(target), value)
		"blend_shape":
			var mesh := node as MeshInstance3D
			mesh.set_blend_shape_value(mesh.find_blend_shape_by_name(target), value)
		"position":
			if skeleton:
				skeleton.set_bone_pose_position(bone, value)
			else:
				(node as Node3D).position = value
		"rotation":
			if skeleton:
				skeleton.set_bone_pose_rotation(bone, value)
			else:
				(node as Node3D).quaternion = value
		_:
			if skeleton:
				skeleton.set_bone_pose_scale(bone, value)
			else:
				(node as Node3D).scale = value

## The id of an Animation saved inside the open scene file, or null.
func _animation_resource(animation: Animation) -> Variant:
	return _scene_resource(animation)

## The id of a resource saved inside the open scene file, or null.
func _scene_resource(resource: Resource) -> Variant:
	if not resource:
		return null
	var path := resource.resource_path
	var id := resource.resource_scene_unique_id
	if id.is_empty() or not path.contains("::") or path.get_slice("::", 0) != scene_file:
		return null
	return id

## Edits a copy of one track and returns its keys before and after, as Godot
## writes them in a .tscn file. The host replaces that text in its document.
## The animation and track a key request names, or null after reporting why not.
func _requested_track(payload: Variant, reply: Dictionary) -> Animation:
	var animation := _requested_animation(payload, reply)
	if not animation:
		return null
	var track := int(payload.get("track", -1))
	if track < 0 or track >= animation.get_track_count():
		reply["error"] = "Cette piste n’existe plus."
		_report(reply)
		return null
	return animation

## The animation a request names, or null after reporting why not.
func _requested_animation(payload: Variant, reply: Dictionary) -> Animation:
	var player := world.get_node_or_null(NodePath(str(payload.get("player", "")))) as AnimationPlayer if world and payload is Dictionary else null
	var name := str(payload.get("animation", "")) if payload is Dictionary else ""
	if not player or not player.has_animation(name):
		reply["error"] = "Cette animation n’existe plus dans la scène ouverte."
		_report(reply)
		return null
	return player.get_animation(name)

## The node a track of the player names, or null.
func _track_node(payload: Dictionary, animation: Animation, track: int) -> Node:
	var player := world.get_node_or_null(NodePath(str(payload.get("player", "")))) as AnimationPlayer
	var root := player.get_node_or_null(player.root_node) if player else null
	return root.get_node_or_null(NodePath(animation.track_get_path(track).get_concatenated_names())) if root else null

## The methods a key of a method track can call.
func _list_animation_methods(payload: Variant) -> void:
	var reply := {"kind": "animation_methods", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var animation := _requested_track(payload, reply)
	if not animation:
		return
	var node := _track_node(payload, animation, int(payload.track))
	if node:
		reply["methods"] = AnimationCalls.methods(node, _detached_script(node))
	else:
		reply["error"] = "Le nœud de cette piste n’est pas dans la scène."
	_report(reply)

## The value of a new key of a method or audio track, or null after saying why in `reply`.
func _new_call(payload: Dictionary, animation: Animation, track: int, reply: Dictionary) -> Variant:
	if animation.track_get_type(track) == Animation.TYPE_AUDIO:
		var stream := _payload_stream(payload, reply)
		return {"stream": stream, "start_offset": 0.0, "end_offset": 0.0} if stream else null
	var node := _track_node(payload, animation, track)
	var name := str(payload.get("method", ""))
	var info := AnimationCalls.method_info(node, _detached_script(node) if node else null, name)
	if info.is_empty():
		reply["error"] = "Ce nœud n’a pas de méthode « %s »." % name
		return null
	return {"method": StringName(name), "args": AnimationCalls.first_arguments(info)}

func _payload_stream(payload: Dictionary, reply: Dictionary) -> AudioStream:
	var file := str(payload.get("stream", ""))
	var stream := ResourceLoader.load(file) as AudioStream if ResourceLoader.exists(file) else null
	if not stream:
		reply["error"] = "Choisissez un fichier de son du projet."
	return stream

func _key_value(animation: Animation, track: int, key: int) -> Variant:
	if animation.track_get_type(track) == Animation.TYPE_BEZIER:
		return animation.bezier_track_get_key_value(track, key)
	return animation.track_get_key_value(track, key)

## Whether a value track holds the radians of a property that Godot shows in degrees.
func _angle_track(payload: Dictionary, animation: Animation, track: int) -> bool:
	var player := world.get_node_or_null(NodePath(str(payload.get("player", "")))) as AnimationPlayer
	var root := player.get_node_or_null(player.root_node) if player else null
	var path := animation.track_get_path(track)
	var node := root.get_node_or_null(NodePath(path.get_concatenated_names())) if root else null
	if not node or animation.track_get_type(track) != Animation.TYPE_VALUE or path.get_subname_count() != 1:
		return false
	var hint := str(_property_info(node, path.get_subname(0)).get("hint_string", "")).split(",")
	return "radians_as_degrees" in hint or "radians" in hint

## One key as numbered fields. Rotations are Euler angles in degrees, as are
## the numbers of an `angle` track.
func _key_fields(value: Variant, angle := false) -> Dictionary:
	if angle and typeof(value) in [TYPE_FLOAT, TYPE_VECTOR3]:
		var fields := _key_fields(value)
		fields.value_kind = "degrees"
		fields["values"] = (fields["values"] as Array).map(func(number: float) -> float: return snappedf(rad_to_deg(number), 0.0001))
		return fields
	match typeof(value):
		TYPE_BOOL:
			return {"value_kind": "bool", "labels": ["Valeur"], "values": [1.0 if value else 0.0]}
		TYPE_INT, TYPE_FLOAT:
			return {"value_kind": "number", "labels": ["Valeur"], "values": [float(value)]}
		TYPE_VECTOR2, TYPE_VECTOR2I:
			return {"value_kind": "number", "labels": ["X", "Y"], "values": [float(value.x), float(value.y)]}
		TYPE_VECTOR3, TYPE_VECTOR3I:
			return {"value_kind": "number", "labels": ["X", "Y", "Z"], "values": [float(value.x), float(value.y), float(value.z)]}
		TYPE_VECTOR4, TYPE_VECTOR4I:
			return {"value_kind": "number", "labels": ["X", "Y", "Z", "W"], "values": [float(value.x), float(value.y), float(value.z), float(value.w)]}
		TYPE_COLOR:
			return {"value_kind": "number", "labels": ["R", "G", "B", "A"], "values": [value.r, value.g, value.b, value.a]}
		TYPE_QUATERNION:
			var euler := (value as Quaternion).get_euler()
			return {"value_kind": "degrees", "labels": ["X", "Y", "Z"], "values": [rad_to_deg(euler.x), rad_to_deg(euler.y), rad_to_deg(euler.z)]}
	return {"value_kind": "text", "labels": [], "values": [], "text": var_to_str(value).replace("\n", " ").left(160)}

## The value with one field replaced, keeping its type, or null.
func _with_field(value: Variant, field: int, number: float) -> Variant:
	var sizes := {TYPE_VECTOR2: 2, TYPE_VECTOR2I: 2, TYPE_VECTOR3: 3, TYPE_VECTOR3I: 3,
		TYPE_VECTOR4: 4, TYPE_VECTOR4I: 4, TYPE_COLOR: 4}
	match typeof(value):
		TYPE_BOOL:
			return number != 0.0 if field == 0 else null
		TYPE_INT:
			return roundi(number) if field == 0 else null
		TYPE_FLOAT:
			return number if field == 0 else null
		TYPE_QUATERNION:
			if field > 2:
				return null
			var euler := (value as Quaternion).get_euler()
			euler[field] = deg_to_rad(number)
			return Quaternion.from_euler(euler)
	if not sizes.has(typeof(value)) or field >= sizes[typeof(value)]:
		return null
	var copy: Variant = value
	copy[field] = roundi(number) if typeof(value) in [TYPE_VECTOR2I, TYPE_VECTOR3I, TYPE_VECTOR4I] else number
	return copy

## A track's value at one time, as Godot interpolates it, or null.
func _interpolated(animation: Animation, track: int, time: float) -> Variant:
	match animation.track_get_type(track):
		Animation.TYPE_VALUE:
			return animation.value_track_interpolate(track, time)
		Animation.TYPE_POSITION_3D:
			return animation.position_track_interpolate(track, time)
		Animation.TYPE_ROTATION_3D:
			return animation.rotation_track_interpolate(track, time)
		Animation.TYPE_SCALE_3D:
			return animation.scale_track_interpolate(track, time)
		Animation.TYPE_BLEND_SHAPE:
			return animation.blend_shape_track_interpolate(track, time)
		Animation.TYPE_BEZIER:
			return animation.bezier_track_interpolate(track, time)
	return null

## The current value of the node property a track animates, for a first key, or null.
func _track_target_value(payload: Dictionary, animation: Animation, track: int) -> Variant:
	var player := world.get_node_or_null(NodePath(str(payload.get("player", "")))) as AnimationPlayer
	var root := player.get_node_or_null(player.root_node) if player else null
	var path := animation.track_get_path(track)
	var node := root.get_node_or_null(NodePath(path.get_concatenated_names())) if root else null
	if not node:
		return null
	var node_3d := node as Node3D
	match animation.track_get_type(track):
		Animation.TYPE_POSITION_3D:
			return node_3d.position if node_3d and path.get_subname_count() == 0 else null
		Animation.TYPE_ROTATION_3D:
			return node_3d.quaternion if node_3d and path.get_subname_count() == 0 else null
		Animation.TYPE_SCALE_3D:
			return node_3d.scale if node_3d and path.get_subname_count() == 0 else null
		Animation.TYPE_VALUE:
			var value: Variant = node.get_indexed(NodePath(str(path.get_concatenated_subnames())))
			return value if path.get_subname_count() > 0 else null
		Animation.TYPE_BEZIER:
			var number: Variant = node.get_indexed(NodePath(str(path.get_concatenated_subnames())))
			return [float(number), -0.25, 0.0, 0.25, 0.0] if typeof(number) in [TYPE_FLOAT, TYPE_INT] else null
	return null

## A value of an animation as the scene writes it, with the files it uses in `files`.
func _animation_text(value: Variant, files: Dictionary) -> String:
	var text := AnimationCalls.text(value, _embedded_id, files)
	if text.is_empty():
		files[""] = null
	return text

## Adds to an answer the files its texts name, or why they cannot be written.
func _with_animation_files(reply: Dictionary, files: Dictionary) -> void:
	if files.has(""):
		reply["error"] = "Cette animation utilise une ressource d’une autre scène. Elle reste intacte."
		return
	var rows := []
	for path: String in files:
		var uid := ResourceLoader.get_resource_uid(path)
		rows.append({"path": path, "type": _external_type(files[path]), "uid": ResourceUID.id_to_text(uid) if uid != ResourceUID.INVALID_ID else ""})
	reply["files"] = rows

## Every stored tracks/* property, as a scene file writes it. Godot rewrites
## this block identically for the 3,492 built-in animations of the test corpus.
func _track_block(animation: Animation, files: Dictionary) -> String:
	var lines := PackedStringArray()
	for property in animation.get_property_list():
		if str(property.name).begins_with("tracks/") and property.usage & PROPERTY_USAGE_STORAGE:
			lines.append("%s = %s" % [property.name, _animation_text(animation.get(property.name), files)])
	return "\n".join(lines)

## Properties the inspector already edits in its own sections, or that a scene never stores.
const INSPECTOR_HIDDEN := ["position", "rotation", "rotation_degrees", "quaternion", "basis", "scale", "transform",
	"global_position", "global_rotation", "global_rotation_degrees", "global_basis", "global_transform",
	"visible", "script", "owner", "name", "scene_file_path", "multiplayer", "unique_name_in_owner"]
func _inspector_hidden(node: Node, name: String) -> bool:
	if node is CanvasItem and name in ["position", "rotation", "scale", "visible"]:
		return false
	return name in INSPECTOR_HIDDEN

const INSPECTOR_KINDS := {TYPE_BOOL: "bool", TYPE_INT: "int", TYPE_FLOAT: "float", TYPE_STRING: "string",
	TYPE_STRING_NAME: "string", TYPE_VECTOR2: "vector2", TYPE_VECTOR3: "vector3", TYPE_COLOR: "color",
	TYPE_VECTOR2I: "vector2", TYPE_VECTOR3I: "vector3", TYPE_VECTOR4: "vector4", TYPE_RECT2: "rect2", TYPE_NODE_PATH: "nodepath"}
## The element type of each packed array.
const PACKED_ELEMENTS := {TYPE_PACKED_BYTE_ARRAY: TYPE_INT, TYPE_PACKED_INT32_ARRAY: TYPE_INT,
	TYPE_PACKED_INT64_ARRAY: TYPE_INT, TYPE_PACKED_FLOAT32_ARRAY: TYPE_FLOAT, TYPE_PACKED_FLOAT64_ARRAY: TYPE_FLOAT,
	TYPE_PACKED_STRING_ARRAY: TYPE_STRING, TYPE_PACKED_VECTOR2_ARRAY: TYPE_VECTOR2,
	TYPE_PACKED_VECTOR3_ARRAY: TYPE_VECTOR3, TYPE_PACKED_COLOR_ARRAY: TYPE_COLOR}
## The last name of an array's size field: waypoints›#size. An index names an element: waypoints›2.
const ARRAY_SIZE := "#size"
## Godot's inspector lets an array grow this long from its size field.
const ARRAY_LIMIT := 1024
## The last name of a dictionary's new key field: stats›#new. @2 names the third key.
const DICTIONARY_NEW := "#new"
## What the pointer is changing in the inspector.
var live_value := LiveValue.new()
## The node whose properties the inspector lists: node values show as paths from it.
var inspected: Node
## The resource file whose properties are being listed, or "" in the scene.
var listed_file := ""

## The class a script variable such as `@export var target: Node3D` takes.
## The scene saves the node as a path and lists the variable in node_paths.
func _node_class(info: Dictionary) -> String:
	return str(info.hint_string) if int(info.type) == TYPE_OBJECT and int(info.hint) == PROPERTY_HINT_NODE_TYPE else ""

## An array of nodes, such as `Array[Node3D]`, which the scene also saves as paths.
func _node_array(info: Dictionary) -> bool:
	return int(info.type) == TYPE_ARRAY and str(info.hint_string).begins_with("%d/%d:" % [TYPE_OBJECT, PROPERTY_HINT_NODE_TYPE])

## A value as the scene writes it: a node becomes its path from the node that holds it.
## An array of nodes is written untyped, each node as its path and an empty slot as null.
func _scene_text(value: Variant, node: Node, node_array := false) -> String:
	if value is Node and node:
		return var_to_str(node.get_path_to(value))
	if value is Array and node and (node_array or (not (value as Array).is_empty() and (value as Array).all(func(item: Variant) -> bool: return item is Node))):
		return var_to_str(Array((value as Array).map(func(item: Variant) -> Variant: return node.get_path_to(item) if item is Node else null)))
	return var_to_str(value)

## The last name of a field inside an array or a dictionary: an index, @n, #size or #new.
func _is_slot(part: String) -> bool:
	return part in [ARRAY_SIZE, DICTIONARY_NEW] or part.is_valid_int() or (part.begins_with("@") and part.substr(1).is_valid_int())

## The class of the nodes an array such as `Array[Node3D]` holds, or "".
func _node_array_class(info: Dictionary) -> String:
	return str(info.hint_string).get_slice(":", 1) if _node_array(info) else ""

## A key typed in for a dictionary: text for String keys, a number for int keys,
## and Godot's own text for the others, such as Vector2i(1, 2) or true.
func _dictionary_key(type: int, raw: Variant, node: Node) -> Variant:
	if type in [TYPE_STRING, TYPE_STRING_NAME, TYPE_INT]:
		return _field_value(type, raw, node)
	if not raw is String:
		return null
	var key: Variant = str_to_var(str(raw).strip_edges())
	if type == TYPE_FLOAT and key is int:
		key = float(key)
	return key if typeof(key) == type else null

## The script variables of a node that the scene saves as node paths, in their order,
## as Godot lists them in node_paths. `changed` and `value` stand for an edit not yet applied.
func _node_paths(node: Node, changed: String, value: Variant) -> Array:
	var names := []
	var script := _detached_script(node)
	if not script:
		return names
	var values: Dictionary = node.get_meta(&"__workbench_script_values", {})
	for info in script.get_script_property_list():
		var name := str(info.name)
		if not _script_variable(info) or not (not _node_class(info).is_empty() or _node_array(info)):
			continue
		var current: Variant = value if name == changed else values.get(name)
		if _is_inherited(node) and _same_value(current, _script_default(node, name)):
			continue
		if current is Node or (current is Array and not (current as Array).is_empty()):
			names.append(name)
	return names

## The value a new dictionary entry starts with.
func _type_default(type: int) -> Variant:
	return "" if type in [TYPE_NIL, TYPE_STRING] else type_convert(null, type)

func _is_array(type: int) -> bool:
	return type == TYPE_ARRAY or PACKED_ELEMENTS.has(type)

## The type every element of this array has, or TYPE_NIL when each element has its own.
func _element_type(type: int, array: Variant) -> int:
	if PACKED_ELEMENTS.has(type):
		return PACKED_ELEMENTS[type]
	return (array as Array).get_typed_builtin() if array is Array and (array as Array).is_typed() else TYPE_NIL

## A value the host sent for a field of this type, or null when it does not fit.
## A node path may come as {"node": path}, a node of the scene dropped on the field.
func _field_value(type: int, raw: Variant, node: Node) -> Variant:
	match type:
		TYPE_BOOL:
			return bool(raw) if raw is bool else null
		TYPE_INT:
			return roundi(float(raw)) if raw is float or raw is int else null
		TYPE_FLOAT:
			return float(raw) if (raw is float or raw is int) and is_finite(float(raw)) else null
		TYPE_STRING:
			return str(raw) if raw is String else null
		TYPE_STRING_NAME:
			return StringName(str(raw)) if raw is String else null
		TYPE_NODE_PATH:
			if raw is Dictionary and node:
				var target := world.get_node_or_null(NodePath(str(raw.get("node", ""))))
				return node.get_path_to(target) if target else null
			return NodePath(str(raw).strip_edges()) if raw is String else null
		TYPE_VECTOR2:
			var vector := Vector2(float(raw[0]), float(raw[1])) if raw is Array and raw.size() == 2 else Vector2.INF
			return vector if vector.is_finite() else null
		TYPE_VECTOR3:
			var vector := Vector3(float(raw[0]), float(raw[1]), float(raw[2])) if raw is Array and raw.size() == 3 else Vector3.INF
			return vector if vector.is_finite() else null
		TYPE_VECTOR2I:
			var vector: Variant = _field_value(TYPE_VECTOR2, raw, node)
			return Vector2i((vector as Vector2).round()) if vector != null else null
		TYPE_VECTOR3I:
			var vector: Variant = _field_value(TYPE_VECTOR3, raw, node)
			return Vector3i((vector as Vector3).round()) if vector != null else null
		TYPE_VECTOR4:
			var vector := Vector4(float(raw[0]), float(raw[1]), float(raw[2]), float(raw[3])) if raw is Array and raw.size() == 4 else Vector4.INF
			return vector if vector.is_finite() else null
		TYPE_RECT2:
			var rect: Variant = _field_value(TYPE_VECTOR4, raw, node)
			return Rect2(rect.x, rect.y, rect.z, rect.w) if rect != null else null
		TYPE_COLOR:
			if not raw is Array or raw.size() != 4:
				return null
			var color := Color(float(raw[0]), float(raw[1]), float(raw[2]), float(raw[3]))
			return color if is_finite(color.r) and is_finite(color.g) and is_finite(color.b) and is_finite(color.a) else null
	return null

## The script the preview took off this node, if any.
func _detached_script(object: Object) -> Script:
	return object.get_meta(&"__workbench_script") as Script if object.has_meta(&"__workbench_script") else null

## An exported variable that a scene stores, not a category or a group heading.
func _script_variable(info: Dictionary) -> bool:
	var usage := int(info.usage)
	return usage & PROPERTY_USAGE_EDITOR and usage & PROPERTY_USAGE_STORAGE \
		and not usage & (PROPERTY_USAGE_CATEGORY | PROPERTY_USAGE_GROUP | PROPERTY_USAGE_SUBGROUP)

func _script_property_info(node: Node, property: String) -> Dictionary:
	var script := _detached_script(node)
	if script:
		for info in script.get_script_property_list():
			if str(info.name) == property and _script_variable(info):
				return info
	return {}

## The stored properties, in Godot's order: the class first, then `script` and
## the exported variables. `changed` and `value` stand for an edit not yet applied.
func _stored_order(node: Object, changed: String, value: Variant) -> Array:
	var order := []
	for entry in node.get_property_list():
		var name := str(entry.name)
		if int(entry.usage) & PROPERTY_USAGE_STORAGE == 0 or name.begins_with("metadata/"):
			continue
		var current: Variant = value if name == changed else _scene_value(node, name)
		if name == changed or not _same_value(current, _property_default(node, name)) or (current != null and _always_saved(node, name)):
			order.append(name)
	var script := _detached_script(node)
	if script:
		order.append("script")
		var values: Dictionary = node.get_meta(&"__workbench_script_values", {})
		for info in script.get_script_property_list():
			var name := str(info.name)
			if not _script_variable(info) or not values.has(name) or name in order:
				continue
			var current: Variant = value if name == changed else values[name]
			if name == changed or not _same_value(current, _script_default(node, name)):
				order.append(name)
	return order

## The root of an instance in the open scene: its section holds its overrides.
func _instance_root(object: Object) -> bool:
	var node := object as Node
	return node != null and node != world and node.owner == world and not node.scene_file_path.is_empty()

## The instanced scene as its file has it, scripts detached like the preview's.
func _instance_base(object: Object) -> Node:
	var node := object as Node
	var inherited := node != null and _is_inherited(node)
	# A child of an editable instance compares with the same node of the instanced scene.
	if node != null and not inherited and _editable_child(node):
		var root_base := _instance_base(node.owner)
		return root_base.get_node_or_null(node.owner.get_path_to(node)) if root_base else null
	if not inherited and not _instance_root(object):
		return null
	var path := inherited_file if inherited else node.scene_file_path
	if not instance_bases.has(path):
		var packed := ResourceLoader.load(path, "PackedScene") as PackedScene
		var base := packed.instantiate() if packed else null
		if base:
			_detach_scripts(base)
		instance_bases[path] = base
	var base_root: Node = instance_bases[path]
	if inherited and base_root:
		return base_root.get_node_or_null(world.get_path_to(node))
	return base_root

## The value an exported variable takes when the scene omits it.
func _script_default(node: Object, name: String) -> Variant:
	var base := _instance_base(node)
	if base:
		var values: Dictionary = base.get_meta(&"__workbench_script_values", {})
		if values.has(name):
			return values[name]
	return _detached_script(node).get_property_default_value(name)

## A node whose properties this scene stores itself: not a node of an instanced scene.
func _properties_editable(node: Node) -> bool:
	return node == world or node.owner == world or _is_inherited(node) or _editable_child(node)

## A node of an instance whose children the open scene makes editable: the
## scene stores what differs from the instanced scene in an override section.
func _editable_child(node: Node) -> bool:
	var root := node.owner if node else null
	return root != null and root != world and _instance_root(root) and world.is_editable_instance(root)

func _property_info(object: Object, property: String) -> Dictionary:
	for info in object.get_property_list():
		if str(info.name) == property:
			return info
	return {}

## A parameter of a material's shader.
func _shader_parameter(object: Object, property: String) -> bool:
	return object is ShaderMaterial and property.begins_with("shader_parameter/")

## What Godot saves for every shader material, even at its default.
func _always_saved(object: Object, property: String) -> bool:
	return _shader_parameter(object, property) or (object is ShaderMaterial and property == "render_priority")

## The value a scene omits, as PackedScene compares it.
func _property_default(object: Object, property: String) -> Variant:
	# An instance stores only what differs from its scene, as PackedScene does.
	var base := _instance_base(object)
	if base:
		return _scene_value(base, property)
	if object.property_can_revert(property):
		return object.property_get_revert(property)
	return ClassDB.class_get_property_default_value(object.get_class(), property)

## What the scene gives a property: the selection highlight is the preview's, not the scene's.
func _scene_value(object: Object, property: String) -> Variant:
	var mesh := object as MeshInstance3D
	if property == "material_overlay" and mesh and painted.has(mesh):
		return painted[mesh]
	if property == "enabled" and object is Camera2D and object.has_meta(&"__workbench_camera_enabled"):
		return object.get_meta(&"__workbench_camera_enabled")
	# What the preview turned off, or what ended by itself.
	if property in ["active", "autoplay", "emitting"] and object.has_meta(&"__workbench_held"):
		var held: Dictionary = object.get_meta(&"__workbench_held")
		if held.has(property):
			return held[property]
	return object.get(property)

## Inspector names reach into embedded resources: material_override›albedo_color.
const CHAIN := "›"

## The scene id of a resource saved inside the scene, or "" for a file of its own.
## A resource of an instanced scene lives in that scene's file: it is not one of these.
func _embedded_id(value: Variant) -> String:
	var id: Variant = _scene_resource(value as Resource)
	return id if id is String else ""

## The text resource file of the project a value is, res://….tres, or "" for
## anything else: an embedded resource, an imported file, a binary resource.
func _resource_file(value: Variant) -> String:
	var resource := value as Resource
	if not resource:
		return ""
	var path := resource.resource_path
	if not path.begins_with("res://") or "::" in path or path.get_extension() != "tres" \
			or path.get_file().begins_with("__workbench"):
		return ""
	return path if FileAccess.file_exists(path) else ""

## The id of a resource saved inside a resource file, or "".
func _file_resource_id(value: Variant, file: String) -> String:
	var resource := value as Resource
	if not resource or file.is_empty():
		return ""
	var path := resource.resource_path
	var id := resource.resource_scene_unique_id
	if id.is_empty() or not "::" in path or path.get_slice("::", 0) != file:
		return ""
	return id

## The object a chained name points into, the last property, and the scene id of
## that object when it is an embedded resource. Empty when the chain leaves the scene.
## With `files`, the chain may go on into a resource file of the project: then
## `file` names it and `resource` one of its sub-resources, or "" for the file's own.
func _resolve(node: Node, name: String, files := false) -> Dictionary:
	var parts := name.split(CHAIN)
	var object: Object = node
	var resource := ""
	var file := ""
	for index in parts.size() - 1:
		var value: Variant = _scene_value(object, parts[index])
		if not file.is_empty():
			resource = _file_resource_id(value, file)
			if resource.is_empty():
				return {}
		else:
			resource = _embedded_id(value)
			if resource.is_empty():
				file = _resource_file(value) if files else ""
				if file.is_empty():
					return {}
		object = value
	return {"object": object, "property": parts[-1], "resource": resource, "file": file}

## Resources that make no sense empty and inside a scene: Godot makes them when it
## imports a file, or code fills them. A visual shader has no editor here.
const NOT_CREATED := ["CompressedTexture2D", "PortableCompressedTexture2D", "PlaceholderTexture2D", "ImageTexture",
	"ExternalTexture", "Texture2DRD", "VisualShader"]

## The classes a new resource of this property can have, as Godot's inspector offers them.
func _resource_choices(info: Dictionary, short := true) -> Array:
	var classes := []
	if int(info.hint) != PROPERTY_HINT_RESOURCE_TYPE:
		return classes
	for base: String in str(info.hint_string).split(","):
		if not ClassDB.class_exists(base):
			continue
		for name: String in [base] + Array(ClassDB.get_inheriters_from_class(base)):
			if ClassDB.can_instantiate(name) and ClassDB.is_class_enabled(name) and not name.begins_with("Editor") and not name in NOT_CREATED \
					and ClassDB.is_parent_class(name, "Resource") and not name in classes:
				classes.append(name)
	classes.sort()
	# A long list would hide the useful classes: Godot's own menu groups them.
	return classes if classes.size() <= 16 or not short else []

## The type a new shader starts with, from the slot its material is in.
func _shader_type(chain: String) -> String:
	var slots := chain.trim_suffix(CHAIN).split(CHAIN)
	if "sky_material" in slots:
		return "sky"
	if "process_material" in slots:
		return "particles"
	if inspected is FogVolume:
		return "fog"
	return "canvas_item" if inspected is CanvasItem else "spatial"

## The properties of an embedded resource, under the name that leads to it.
func _resource_entries(resource: Resource, editable: bool, chain: String, open: Array) -> Array:
	var entries := []
	var prefix := ""
	var group := ""
	for info in resource.get_property_list():
		var usage := int(info.usage)
		var name := str(info.name)
		if usage & PROPERTY_USAGE_CATEGORY:
			continue
		if usage & PROPERTY_USAGE_GROUP:
			prefix = str(info.hint_string)
			group = name
			continue
		if usage & PROPERTY_USAGE_SUBGROUP or not usage & PROPERTY_USAGE_EDITOR \
				or name.begins_with("resource_") or name == "script" or name.begins_with("metadata/"):
			continue
		var value: Variant = resource.get(name)
		if value == null and _shader_parameter(resource, name) and int(info.type) != TYPE_OBJECT:
			# The shader gives no default: Godot shows an empty value.
			value = type_convert(null, int(info.type))
		var entry := _inspector_entry(info, value, editable, prefix, group, chain, open)
		if resource is Curve:
			# Godot saves these under other names, which `Ramps` finds.
			entry.editable = editable and entry.kind != "other"
			if name.begins_with("point_") and "/" in name:
				_name_point(entry, name)
		_offer_default(entry, resource, info, value, editable)
		entries.append(entry)
	if resource is Gradient:
		for info: Dictionary in Ramps.point_infos(resource):
			var entry := _inspector_entry(info, info.value, editable, "", "", chain, open)
			_name_point(entry, info.name)
			entries.append(entry)
	return entries

## A point's row, named point_2/color: the host shows those of the selected point.
func _name_point(entry: Dictionary, name: String) -> void:
	entry.label = name.get_slice("/", 1).capitalize()
	entry.group = "Point %s" % name.get_slice("/", 0).trim_prefix("point_")

## The size field of an open array, then one row per element named by its index.
## The elements of an array of nodes are node fields, and a nested array or
## dictionary opens in place too.
func _array_entries(type: int, array: Variant, editable: bool, chain: String, open: Array, node_class := "") -> Array:
	var element := _element_type(type, array)
	var entries := [{"name": chain + ARRAY_SIZE, "label": "Taille", "group": "", "kind": "int", "value": array.size(),
		"text": "", "options": [], "editable": editable}]
	for index in array.size():
		var value: Variant = array[index]
		var info := {"name": str(index), "type": element if element != TYPE_NIL else typeof(value),
			"usage": PROPERTY_USAGE_DEFAULT, "hint": PROPERTY_HINT_NONE, "hint_string": ""}
		if not node_class.is_empty():
			info.merge({"type": TYPE_OBJECT, "hint": PROPERTY_HINT_NODE_TYPE, "hint_string": node_class}, true)
		var entry := _inspector_entry(info, value, editable, "", "", chain, open)
		entry.label = str(index)
		# A resource in an array stays a summary for now.
		if entry.kind == "resource":
			entry.kind = "other"
			entry.editable = false
			entry.erase("children")
		# Like Godot's inspector, an element can move up or go.
		entry.removable = editable
		entry.movable = editable and index > 0
		entries.append(entry)
	return entries

## One row per entry of an open dictionary, named by the key's position, then a field for a new key.
func _dictionary_entries(dictionary: Dictionary, editable: bool, chain: String, open: Array) -> Array:
	var entries := []
	var keys := dictionary.keys()
	for index in keys.size():
		var key: Variant = keys[index]
		var value: Variant = dictionary[key]
		var type := dictionary.get_typed_value_builtin() if dictionary.is_typed_value() else typeof(value)
		var info := {"name": "@%d" % index, "type": type, "usage": PROPERTY_USAGE_DEFAULT, "hint": PROPERTY_HINT_NONE, "hint_string": ""}
		var entry := _inspector_entry(info, value, editable, "", "", chain, open)
		entry.label = str(key) if key is String or key is StringName else var_to_str(key)
		if entry.kind == "resource":
			entry.kind = "other"
			entry.editable = false
			entry.erase("children")
		entry.removable = editable
		entries.append(entry)
	var key_type := dictionary.get_typed_key_builtin() if dictionary.is_typed_key() else TYPE_STRING
	# Other keys are typed as Godot writes them, such as Vector2i(1, 2).
	var typed_text := not key_type in [TYPE_STRING, TYPE_STRING_NAME, TYPE_INT]
	if editable and not key_type in [TYPE_NIL, TYPE_OBJECT, TYPE_CALLABLE, TYPE_SIGNAL, TYPE_RID]:
		entries.append({"name": chain + DICTIONARY_NEW, "label": "Nouvelle clé (%s)" % type_string(key_type) if typed_text else "Nouvelle clé",
			"group": "", "kind": "int" if key_type == TYPE_INT else "string", "value": 0 if key_type == TYPE_INT else "",
			"text": "", "options": [], "editable": true})
	return entries

func _same_value(a: Variant, b: Variant) -> bool:
	if typeof(a) != typeof(b):
		return a == b if typeof(a) in [TYPE_INT, TYPE_FLOAT] and typeof(b) in [TYPE_INT, TYPE_FLOAT] else false
	if typeof(a) in [TYPE_FLOAT, TYPE_VECTOR2, TYPE_VECTOR3, TYPE_VECTOR4, TYPE_COLOR, TYPE_QUATERNION]:
		return is_equal_approx(a, b) if typeof(a) == TYPE_FLOAT else a.is_equal_approx(b)
	return a == b

func _inspector_value(value: Variant) -> Variant:
	match typeof(value):
		TYPE_VECTOR2, TYPE_VECTOR2I:
			return [value.x, value.y]
		TYPE_VECTOR3, TYPE_VECTOR3I:
			return [value.x, value.y, value.z]
		TYPE_VECTOR4:
			return [value.x, value.y, value.z, value.w]
		TYPE_RECT2:
			return [value.position.x, value.position.y, value.size.x, value.size.y]
		TYPE_COLOR:
			return [value.r, value.g, value.b, value.a]
		TYPE_STRING_NAME, TYPE_NODE_PATH:
			return str(value)
	return value

## Tells the host the value that goes back to the default, when this one differs.
## Resource slots have their own button, and a gradient's points go together.
func _offer_default(entry: Dictionary, object: Object, info: Dictionary, value: Variant, editable: bool, script := false) -> void:
	var name := str(info.name)
	var type := int(info.type)
	if not editable or entry.kind in ["other", "resource"] or not int(info.usage) & PROPERTY_USAGE_STORAGE or int(info.usage) & PROPERTY_USAGE_READ_ONLY \
			or (object is Gradient and _is_array(type)):
		return
	var default: Variant = _script_default(object, name) if script else _property_default(object, name)
	if not _node_class(info).is_empty():
		if value is Node and default == null:
			entry.revert = ""
		return
	if default == null:
		# A shader may give no default: Godot then starts from zero.
		if not _shader_parameter(object, name):
			return
		default = type_convert(null, type)
	if not _same_value(value, default):
		entry.revert = {"default": true} if entry.kind in ["array", "dictionary"] else _inspector_value(default)

## Lists a node's editor properties by class, in the order of Godot's inspector.
func _list_node_properties(payload: Variant) -> void:
	var reply := {"kind": "node_properties", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var path := str(payload.get("path", "")) if payload is Dictionary else ""
	var node := world.get_node_or_null(NodePath(path)) if world and not path.is_empty() else null
	if not node:
		reply["error"] = "Ce nœud n’existe plus dans la scène ouverte."
		_report(reply)
		return
	var editable := _properties_editable(node)
	inspected = node
	listed_file = ""
	# Resources the host has expanded, by chained name.
	var open: Array = payload.get("open", []) if payload.get("open") is Array else []
	var groups: Array[Dictionary] = []
	var prefix := ""
	var group := ""
	for info in node.get_property_list():
		var usage := int(info.usage)
		var name := str(info.name)
		if usage & PROPERTY_USAGE_CATEGORY:
			groups.append({"name": name, "properties": []})
			prefix = ""
			group = ""
			continue
		if usage & PROPERTY_USAGE_GROUP:
			prefix = str(info.hint_string)
			group = name
			continue
		if usage & PROPERTY_USAGE_SUBGROUP or not usage & PROPERTY_USAGE_EDITOR \
				or _inspector_hidden(node, name) or name.begins_with("metadata/"):
			continue
		if groups.is_empty():
			groups.append({"name": node.get_class(), "properties": []})
		var entry := _inspector_entry(info, _scene_value(node, name), editable, prefix, group, "", open)
		_offer_default(entry, node, info, _scene_value(node, name), editable)
		groups[-1].properties.append(entry)
	# Exported variables of the detached script, in a section named after its file.
	var script := _detached_script(node)
	if script:
		var values: Dictionary = node.get_meta(&"__workbench_script_values", {})
		var file := script.resource_path.get_file()
		var section := {"name": file if not file.is_empty() and not "::" in file else "Script", "script": true, "properties": []}
		prefix = ""
		group = ""
		for info in script.get_script_property_list():
			var usage := int(info.usage)
			if usage & PROPERTY_USAGE_GROUP:
				prefix = str(info.hint_string)
				group = str(info.name)
			elif _script_variable(info) and values.has(str(info.name)):
				var entry := _inspector_entry(info, values[str(info.name)], editable, prefix, group, "", open)
				_offer_default(entry, node, info, values[str(info.name)], editable, true)
				section.properties.append(entry)
		groups.append(section)
	reply.merge({"path": path, "editable": editable, "groups": groups.filter(func(entry: Dictionary) -> bool: return not entry.properties.is_empty())})
	_report(reply)

## The names of each kind of layers in the settings of the project.
const LAYER_KINDS := {PROPERTY_HINT_LAYERS_2D_RENDER: "2d_render", PROPERTY_HINT_LAYERS_2D_PHYSICS: "2d_physics",
	PROPERTY_HINT_LAYERS_2D_NAVIGATION: "2d_navigation", PROPERTY_HINT_LAYERS_3D_RENDER: "3d_render", PROPERTY_HINT_LAYERS_3D_PHYSICS: "3d_physics",
	PROPERTY_HINT_LAYERS_3D_NAVIGATION: "3d_navigation", PROPERTY_HINT_LAYERS_AVOIDANCE: "avoidance"}

## One inspector row: how to show the value, and whether the host may edit it.
func _inspector_entry(info: Dictionary, value: Variant, editable: bool, prefix: String, group: String,
		chain := "", open := []) -> Dictionary:
	var usage := int(info.usage)
	var name := str(info.name)
	var type := int(info.type)
	var kind: String = INSPECTOR_KINDS.get(type, "other")
	var options := []
	if type == TYPE_INT and int(info.hint) == PROPERTY_HINT_ENUM:
		kind = "enum"
		var next := 0
		for option: String in str(info.hint_string).split(","):
			var parts := option.split(":")
			if parts.size() > 1:
				next = int(parts[1])
			options.append({"label": parts[0], "value": next})
			next += 1
	var text := ""
	var node_class := _node_class(info)
	if not node_class.is_empty():
		kind = "nodepath"
	elif value is Object:
		text = (value as Object).get_class() if value else "Vide"
	elif type == TYPE_DICTIONARY:
		kind = "dictionary"
		var dictionary := value as Dictionary if value is Dictionary else {}
		text = "Dictionary (%d)" % dictionary.size()
		if dictionary.is_typed():
			text = "Dictionary[%s, %s] (%d)" % [type_string(dictionary.get_typed_key_builtin()) if dictionary.is_typed_key() else "Variant",
				type_string(dictionary.get_typed_value_builtin()) if dictionary.is_typed_value() else "Variant", dictionary.size()]
	elif _is_array(type):
		kind = "array"
		var element := _element_type(type, value)
		var size: int = value.size() if value != null else 0
		if type != TYPE_ARRAY:
			text = "%s (%d)" % [type_string(type), size]
		elif element == TYPE_OBJECT:
			# An array of objects names their class, as Godot does: Array[Node3D].
			var typed := (value as Array).get_typed_class_name() if value is Array else &""
			text = "Array[%s] (%d)" % [typed if not typed.is_empty() else _node_array_class(info), size]
		elif element != TYPE_NIL:
			text = "Array[%s] (%d)" % [type_string(element), size]
		else:
			text = "Array (%d)" % size
	elif kind == "other":
		text = var_to_str(value).replace("\n", " ").left(80)
	var label := name.trim_prefix(prefix) if not prefix.is_empty() and name.begins_with(prefix) else name
	var stored := usage & PROPERTY_USAGE_STORAGE != 0 and usage & PROPERTY_USAGE_READ_ONLY == 0
	var entry := {"name": chain + name, "label": label.capitalize(), "group": group.capitalize(),
		"kind": kind, "value": _inspector_value(value) if not kind in ["other", "array", "dictionary"] else null, "text": text,
		"options": options, "editable": editable and not kind in ["other", "array", "dictionary"] and stored}
	if type == TYPE_INT and LAYER_KINDS.has(int(info.hint)):
		entry.layers = LAYER_KINDS[int(info.hint)]
	var number_range: Variant = NumberRange.describe(info) if kind in ["int", "float", "vector2", "vector3", "vector4"] and not entry.has("layers") else null
	if number_range != null:
		entry.range = number_range
	if type == TYPE_COLOR and int(info.hint) == PROPERTY_HINT_COLOR_NO_ALPHA:
		entry.opaque = true
	if not node_class.is_empty():
		entry.value = str(inspected.get_path_to(value)) if value is Node and inspected else ""
	if kind == "array" and (chain + name) in open:
		entry.children = _array_entries(type, value if value != null else [], editable and stored, chain + name + CHAIN, open, _node_array_class(info))
	if kind == "dictionary" and (chain + name) in open:
		entry.children = _dictionary_entries(value if value is Dictionary else {}, editable and stored, chain + name + CHAIN, open)
	if type == TYPE_OBJECT and int(info.hint) == PROPERTY_HINT_RESOURCE_TYPE:
		entry.kind = "resource"
		var resource := value as Resource
		var in_scene := listed_file.is_empty()
		var embedded := not (_embedded_id(resource) if in_scene else _file_resource_id(resource, listed_file)).is_empty()
		# A text resource file of the project opens in place too; its edits go to the file.
		var file := _resource_file(resource) if in_scene and not embedded else ""
		entry.embedded = embedded
		entry.file = file
		entry.text = "Vide" if not resource else resource.get_class()
		if resource and not embedded:
			entry.text = resource.resource_path.get_file() if not resource.resource_path.is_empty() else resource.get_class()
		# An empty slot offers new resources. An embedded one opens in place, like Godot's inspector.
		entry.choices = _resource_choices(info) if editable and stored and not resource else []
		entry.editable = not entry.choices.is_empty()
		# A file of the project may go in, from Fichiers, and a value may go.
		entry.droppable = editable and stored
		# The scene id, so the host can tell a resource several properties share.
		entry.resource_id = _embedded_id(resource) if in_scene else ""
		if (embedded or not file.is_empty()) and (chain + name) in open:
			var outer := listed_file
			if not file.is_empty():
				listed_file = file
			entry.children = _resource_entries(resource, editable, chain + name + CHAIN, open)
			listed_file = outer
			entry.ramp = Ramps.describe(resource)
		if resource is Shader and resource.resource_path.get_extension() == "gdshader":
			entry.script = resource.resource_path
		if str(info.hint_string) == "Shader":
			entry.shader_type = _shader_type(chain)
	return entry

## Shows a value the pointer is choosing, without an edit. An exported variable
## of a detached script and an element of an array have nothing to show live.
func _show_live_value(payload: Variant) -> void:
	if not payload is Dictionary or not world:
		return
	var node := world.get_node_or_null(NodePath(str(payload.get("path", ""))))
	var property := str(payload.get("property", ""))
	if not node or not _properties_editable(node) or (CHAIN in property and _is_slot(property.get_slice(CHAIN, property.get_slice_count(CHAIN) - 1))):
		return
	var target := _resolve(node, property, true)
	var object: Object = target.get("object")
	var name: String = target.get("property", "")
	if not object:
		return
	var key := str(payload.path) + CHAIN + property
	if Ramps.handles(object, name):
		var stored := object.get_property_list().filter(func(info: Dictionary) -> bool:
			return int(info.usage) & PROPERTY_USAGE_STORAGE and not str(info.name).begins_with("resource_")).map(func(info: Dictionary) -> String: return str(info.name))
		live_value.begin(object, key, stored)
		# A moved point may change place: each step starts from the first points.
		live_value.pause()
		var copy := Ramps.changed(object, name, payload.get("value"), _field_value.bind(node))
		if copy:
			var values := {}
			for stored_name: String in stored:
				values[stored_name] = copy.get(stored_name)
			live_value.show(values)
		return
	var info := _property_info(object, name)
	# Moving a Control's anchor also moves its offsets: the edit does both.
	if info.is_empty() or not int(info.usage) & PROPERTY_USAGE_STORAGE or (object is Control and name.begins_with("anchor_")):
		return
	var value: Variant = _field_value(int(info.type), payload.get("value"), node)
	if value != null:
		live_value.begin(object, key, [name])
		live_value.show({name: value})

## Answers an edit from the scene's own values, then shows the dragged one again
## until the new scene is loaded.
func _edit_node_property(payload: Variant) -> void:
	live_value.pause()
	_compute_property_edit(payload)
	live_value.resume()

## Sets one property on the live node, reads back what Godot kept, restores it,
## and answers with the scene line before and after: null when the scene omits it.
func _compute_property_edit(payload: Variant) -> void:
	var reply := {"kind": "node_property", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var path := str(payload.get("path", "")) if payload is Dictionary else ""
	var property := str(payload.get("property", "")) if payload is Dictionary else ""
	var node := world.get_node_or_null(NodePath(path)) if world and not path.is_empty() else null
	# A field inside an array or a dictionary, maybe nested: the edit rewrites the whole value.
	var parts := Array(property.split(CHAIN))
	var slots := []
	while parts.size() > 1 and _is_slot(parts[-1]):
		slots.push_front(parts.pop_back())
	property = CHAIN.join(parts)
	# The node itself, or a resource the scene embeds.
	var target := _resolve(node, property, true) if node else {}
	var object: Object = target.get("object")
	var resource: String = target.get("resource", "")
	var file: String = target.get("file", "")
	var name: String = target.get("property", "")
	if object and slots.is_empty() and Ramps.handles(object, name) and _properties_editable(node):
		var copy := Ramps.changed(object, name, payload.get("value"), _field_value.bind(node))
		if copy:
			reply.merge({"path": path, "property": name, "resource": resource, "file": file,
				"changes": _storage_changes(object, copy), "order": _stored_order(copy, "", null)})
		else:
			reply["error"] = "Valeur invalide pour cette propriété."
		_report(reply)
		return
	var info := _property_info(object, name) if object else {}
	# An exported variable of the detached script: Godot cannot set it on the live node.
	var script_info := _script_property_info(node, name) if object == node and node and info.is_empty() else {}
	if not script_info.is_empty():
		info = script_info
	var type := int(info.get("type", TYPE_NIL))
	if not object or info.is_empty() or (object == node and _inspector_hidden(node, name) and (name != "visible" or not _is_inherited(node))) or not _properties_editable(node) \
			or int(info.usage) & PROPERTY_USAGE_STORAGE == 0 \
			or not ((_is_array(type) or type == TYPE_DICTIONARY) if not slots.is_empty() or _wants_default(payload.get("value")) \
				else INSPECTOR_KINDS.has(type) or not _node_class(info).is_empty()):
		reply["error"] = "Cette propriété ne se modifie pas ici."
		_report(reply)
		return
	var values: Dictionary = node.get_meta(&"__workbench_script_values", {})
	var old: Variant = values.get(name) if not script_info.is_empty() else _scene_value(object, name)
	var raw: Variant = payload.get("value")
	var wanted: Variant = null
	# A node variable may be emptied: the scene then omits it.
	var cleared := false
	var node_class := _node_class(info) if slots.is_empty() else ""
	if not node_class.is_empty():
		var target_path: Variant = _field_value(TYPE_NODE_PATH, raw, node)
		if target_path is NodePath and (target_path as NodePath).is_empty():
			cleared = true
		elif target_path is NodePath:
			var picked := node.get_node_or_null(target_path)
			if picked and picked.owner == world or picked == world:
				if not ClassDB.class_exists(node_class) or picked.is_class(node_class):
					wanted = picked
	elif slots.is_empty() and _wants_default(raw):
		var original: Variant = _property_default(object, name) if script_info.is_empty() else _script_default(node, name)
		wanted = original.duplicate() if original != null else type_convert(null, type)
	elif slots.is_empty():
		wanted = _field_value(type, raw, node)
	else:
		wanted = _edit_collection(old, type, slots, raw, node, _node_array_class(info))
	if wanted == null and not cleared:
		reply["error"] = "Valeur invalide pour cette propriété."
		_report(reply)
		return
	var applied: Variant = wanted
	var default: Variant = null
	if name == "autoplay" and (object is AnimatedSprite2D or object is AnimatedSprite3D):
		# Godot takes it as it is, and warns when it changes in a running scene.
		applied = str(wanted)
		default = ""
	elif script_info.is_empty():
		var live: Variant = object.get(name)
		object.set(name, wanted)
		applied = object.get(name)
		object.set(name, live)
		batch_value = [object, name, applied]
		default = _property_default(object, name)
	else:
		default = _script_default(node, name)
	# The stored properties after the edit, in Godot's order, so a new line goes where Godot writes it.
	var order := _stored_order(object, name, applied)
	reply.merge({"path": path, "property": name, "resource": resource, "file": file,
		"before": null if _same_value(old, default) else _scene_text(old, node, _node_array(info)),
		"after": null if _same_value(applied, default) else _scene_text(applied, node, _node_array(info)), "order": order})
	if _always_saved(object, name):
		# The file may hold the default or leave it out: the host accepts both.
		reply["changes"] = [{"name": name, "before": _scene_text(old, node), "after": _scene_text(applied, node)}]
	# Node variables of the script are listed in the node's header, as Godot writes it.
	if object == node and _detached_script(node):
		reply["node_paths"] = _node_paths(node, name, applied)
	_report(reply)

## Whether an array or a dictionary goes back to its default, as `_offer_default` asks.
func _wants_default(raw: Variant) -> bool:
	return raw is Dictionary and raw.get("default") == true

## The lines of a resource's section that change to make it like `copy`.
func _storage_changes(object: Object, copy: Object) -> Array:
	var changes := []
	for info in object.get_property_list():
		var name := str(info.name)
		if int(info.usage) & PROPERTY_USAGE_STORAGE == 0 or name.begins_with("resource_"):
			continue
		var before: Variant = object.get(name)
		var after: Variant = copy.get(name)
		if before != after:
			changes.append({"name": name, "before": var_to_str(before),
				"after": null if _same_value(after, _property_default(object, name)) else var_to_str(after)})
	return changes

## An array or dictionary with one field changed, or null when the edit does
## not fit. `slots` leads to the field through nested values: grille›1›0.
## `node_class` is the class of an array of nodes, whose elements are node fields.
func _edit_collection(old: Variant, type: int, slots: Array, raw: Variant, node: Node, node_class := "") -> Variant:
	var slot: String = slots[0]
	var remove: bool = raw is Dictionary and raw.get("remove") == true
	var up: bool = raw is Dictionary and raw.get("up") == true
	if type == TYPE_DICTIONARY:
		var dictionary: Dictionary = old.duplicate() if old is Dictionary else {}
		if slot == DICTIONARY_NEW:
			if slots.size() > 1:
				return null
			var key_type := dictionary.get_typed_key_builtin() if dictionary.is_typed_key() else TYPE_STRING
			var key: Variant = _dictionary_key(key_type, raw, node)
			if key == null or (key is String and key == "") or dictionary.has(key):
				return null
			var value_type := dictionary.get_typed_value_builtin() if dictionary.is_typed_value() else TYPE_NIL
			dictionary[key] = _type_default(value_type)
			return dictionary
		if not slot.begins_with("@") or int(slot.substr(1)) < 0 or int(slot.substr(1)) >= dictionary.size():
			return null
		var key: Variant = dictionary.keys()[int(slot.substr(1))]
		if slots.size() > 1:
			var inner: Variant = _edit_collection(dictionary[key], typeof(dictionary[key]), slots.slice(1), raw, node)
			if inner == null:
				return null
			dictionary[key] = inner
			return dictionary
		if remove:
			dictionary.erase(key)
			return dictionary
		var value_type := dictionary.get_typed_value_builtin() if dictionary.is_typed_value() else typeof(dictionary[key])
		var value: Variant = _field_value(value_type, raw, node)
		if value == null:
			return null
		dictionary[key] = value
		return dictionary
	if not _is_array(type):
		return null
	var array: Variant = old.duplicate() if old != null else []
	if slot == ARRAY_SIZE:
		var size := roundi(float(raw)) if raw is float or raw is int else -1
		if slots.size() > 1 or size < 0 or size > ARRAY_LIMIT:
			return null
		array.resize(size)
		return array
	if not slot.is_valid_int() or int(slot) < 0 or int(slot) >= array.size():
		return null
	var index := int(slot)
	if slots.size() > 1:
		var inner: Variant = _edit_collection(array[index], typeof(array[index]), slots.slice(1), raw, node)
		if inner == null:
			return null
		array[index] = inner
		return array
	if remove:
		array.remove_at(index)
		return array
	if up:
		if index == 0:
			return null
		var moved: Variant = array[index]
		array[index] = array[index - 1]
		array[index - 1] = moved
		return array
	if not node_class.is_empty():
		# A node typed as a path or dropped from the tree; an empty path empties the slot.
		var path: Variant = _field_value(TYPE_NODE_PATH, raw, node)
		if not path is NodePath:
			return null
		if (path as NodePath).is_empty():
			array[index] = null
			return array
		var picked := node.get_node_or_null(path)
		if not picked or not (picked.owner == world or picked == world) \
				or (ClassDB.class_exists(node_class) and not picked.is_class(node_class)):
			return null
		array[index] = picked
		return array
	var element := _element_type(type, array)
	var value: Variant = _field_value(element if element != TYPE_NIL else typeof(array[index]), raw, node)
	if value == null:
		return null
	array[index] = value
	return array

## Checks that an empty resource slot can take a new resource of this class,
## and answers where the host writes it: the node or embedded resource, and
## the stored properties in Godot's order.
func _new_node_resource(payload: Variant) -> void:
	var reply := {"kind": "node_resource_new", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var path := str(payload.get("path", "")) if payload is Dictionary else ""
	var property := str(payload.get("property", "")) if payload is Dictionary else ""
	var type := str(payload.get("class", "")) if payload is Dictionary else ""
	var node := world.get_node_or_null(NodePath(path)) if world and not path.is_empty() else null
	var target := _resolve(node, property, true) if node else {}
	var object: Object = target.get("object")
	var name: String = target.get("property", "")
	var info := _property_info(object, name) if object else {}
	if not object or info.is_empty() or not _properties_editable(node) or int(info.usage) & PROPERTY_USAGE_STORAGE == 0 \
			or _scene_value(object, name) != null or not type in _resource_choices(info, false):
		reply["error"] = "Cette ressource ne se crée pas ici."
		_report(reply)
		return
	reply.merge({"path": path, "property": name, "resource": target.resource, "holder": target.file, "class": type,
		"order": _stored_order(object, name, ClassDB.instantiate(type))})
	_report(reply)

## The ext_resource type Godot writes for each resource file, such as Texture2D for an image.
var external_types := {}

## The type Godot writes in `[ext_resource type=…]`: Godot saves a probe scene that
## uses the resource, so the answer is the engine's own.
func _external_type(resource: Resource) -> String:
	var file := resource.resource_path
	if not external_types.has(file):
		var holder := Node.new()
		holder.set_meta(&"workbench_probe", resource)
		var packed := PackedScene.new()
		packed.pack(holder)
		holder.free()
		var probe := "user://__workbench_probe.tscn"
		var type := ""
		if ResourceSaver.save(packed, probe) == OK:
			var found := RegEx.create_from_string('\\[ext_resource type="([^"]+)"').search(FileAccess.get_file_as_string(probe))
			type = found.get_string(1) if found else ""
			DirAccess.remove_absolute(ProjectSettings.globalize_path(probe))
		external_types[file] = type
	return external_types[file]

## Checks that a resource file of the project fits this property, or that the
## property may go empty, and answers what the host writes: the ext_resource
## type, uid and path, whether the scene stores a value now, and Godot's order.
func _set_node_resource_file(payload: Variant) -> void:
	var reply := {"kind": "node_resource_file", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var path := str(payload.get("path", "")) if payload is Dictionary else ""
	var property := str(payload.get("property", "")) if payload is Dictionary else ""
	var file := str(payload.get("file", "")) if payload is Dictionary else ""
	var node := world.get_node_or_null(NodePath(path)) if world and not path.is_empty() else null
	var target := _resolve(node, property, true) if node else {}
	var object: Object = target.get("object")
	var name: String = target.get("property", "")
	var info := _property_info(object, name) if object else {}
	if not object or info.is_empty() or not _properties_editable(node) or int(info.usage) & PROPERTY_USAGE_STORAGE == 0 \
			or int(info.type) != TYPE_OBJECT or int(info.hint) != PROPERTY_HINT_RESOURCE_TYPE:
		reply["error"] = "Cette propriété ne prend pas de ressource ici."
		_report(reply)
		return
	var default: Variant = _property_default(object, name)
	var stored := not _same_value(_scene_value(object, name), default)
	var resource: Resource = null
	if file.is_empty():
		if default != null:
			reply["error"] = "Cette propriété ne peut pas rester vide."
			_report(reply)
			return
	else:
		resource = ResourceLoader.load(file) if file.begins_with("res://") and ResourceLoader.exists(file) else null
		var fits := false
		for base: String in str(info.hint_string).split(","):
			fits = fits or (resource != null and resource.is_class(base))
		if not fits:
			reply["error"] = "Ce fichier ne convient pas à cette propriété."
			_report(reply)
			return
		var uid := ResourceLoader.get_resource_uid(file)
		reply.merge({"type": _external_type(resource), "uid": ResourceUID.id_to_text(uid) if uid != ResourceUID.INVALID_ID else ""})
		if reply.type.is_empty():
			reply.erase("type")
			reply["error"] = "Godot n’enregistre pas ce fichier comme ressource externe."
			_report(reply)
			return
	# A file cannot hold itself.
	if not file.is_empty() and file == target.file:
		reply["error"] = "Un fichier ne peut pas se contenir lui-même."
		_report(reply)
		return
	reply.merge({"path": path, "property": name, "resource": target.resource, "file": file, "holder": target.file, "stored": stored,
		"order": _stored_order(object, name, resource)})
	_report(reply)

## Saves a resource the scene embeds as a file of the project, as Godot's
## "Save As" does: Godot writes the file in the preview's copy, gives it a uid,
## and answers its text and what the scene writes instead of the sub-resource.
func _save_node_resource(payload: Variant) -> void:
	var reply := {"kind": "node_resource_save", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var path := str(payload.get("path", "")) if payload is Dictionary else ""
	var property := str(payload.get("property", "")) if payload is Dictionary else ""
	var file := str(payload.get("file", "")) if payload is Dictionary else ""
	var node := world.get_node_or_null(NodePath(path)) if world and not path.is_empty() else null
	var target := _resolve(node, property) if node else {}
	var object: Object = target.get("object")
	var name: String = target.get("property", "")
	var resource := _scene_value(object, name) as Resource if object else null
	var embedded := _embedded_id(resource)
	if embedded.is_empty() or not _properties_editable(node):
		reply["error"] = "Seule une ressource intégrée à la scène s’enregistre dans un fichier."
		_report(reply)
		return
	if not file.begins_with("res://") or file.get_extension() != "tres" or file.get_file().get_basename().is_empty() \
			or ".." in file or FileAccess.file_exists(file) or not DirAccess.dir_exists_absolute(file.get_base_dir()):
		reply["error"] = "Choisissez un nouveau fichier .tres dans un dossier existant du projet."
		_report(reply)
		return
	# A copy, so the live resource keeps its place in the open scene until the host writes it.
	var copy := resource.duplicate(false)
	if ResourceSaver.save(copy, file) != OK:
		reply["error"] = "Godot n’a pas pu enregistrer ce fichier."
		_report(reply)
		return
	var uid := ResourceUID.create_id()
	ResourceSaver.set_uid(file, uid)
	# The editor would register it when it scans the file: the scene's reference then resolves by uid.
	ResourceUID.add_id(uid, file)
	var saved := ResourceLoader.load(file, "", ResourceLoader.CACHE_MODE_IGNORE)
	reply.merge({"path": path, "property": name, "embedded": embedded, "file": file,
		"text": FileAccess.get_file_as_string(file), "uid": ResourceUID.id_to_text(uid),
		"type": _external_type(saved) if saved else ""})
	_report(reply)

const ANIMATABLE_TYPES := [TYPE_BOOL, TYPE_INT, TYPE_FLOAT, TYPE_STRING, TYPE_STRING_NAME, TYPE_VECTOR2,
	TYPE_VECTOR2I, TYPE_VECTOR3, TYPE_VECTOR3I, TYPE_VECTOR4, TYPE_QUATERNION, TYPE_COLOR, TYPE_RECT2]

## Lists the editor-visible properties of a node that a value track can animate,
## in the order of Godot's inspector. Position, rotation and scale are not
## stored themselves (the transform is), so storage is not required.
func _list_animation_properties(payload: Variant) -> void:
	var reply := {"kind": "animation_properties", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var path := str(payload.get("node", "")) if payload is Dictionary else ""
	var node := world.get_node_or_null(NodePath(path)) if world and not path.is_empty() else null
	if not node:
		reply["error"] = "Choisissez un nœud de la scène pour ajouter une piste."
		_report(reply)
		return
	var wanted := PROPERTY_USAGE_EDITOR
	var properties: Array[Dictionary] = []
	var seen := {}
	for info in node.get_property_list():
		var name := str(info.name)
		if int(info.usage) & wanted != wanted or not int(info.type) in ANIMATABLE_TYPES \
				or name.begins_with("metadata/") or seen.has(name):
			continue
		seen[name] = true
		var type := int(info.type)
		# A Bézier curve animates one number: vectors and colours offer each component.
		properties.append({"name": name, "type": type_string(type), "value": true, "curve": type in [TYPE_INT, TYPE_FLOAT]})
		for component: String in CURVE_COMPONENTS.get(type, []):
			properties.append({"name": "%s:%s" % [name, component], "type": "float", "value": false, "curve": true})
	reply["node"] = path
	reply["properties"] = properties
	_report(reply)

const NEW_TRACK_KINDS := {"position": Animation.TYPE_POSITION_3D, "rotation": Animation.TYPE_ROTATION_3D,
	"scale": Animation.TYPE_SCALE_3D, "value": Animation.TYPE_VALUE, "bezier": Animation.TYPE_BEZIER,
	"method": Animation.TYPE_METHOD, "audio": Animation.TYPE_AUDIO}
const CURVE_COMPONENTS := {TYPE_VECTOR2: ["x", "y"], TYPE_VECTOR3: ["x", "y", "z"], TYPE_VECTOR4: ["x", "y", "z", "w"],
	TYPE_COLOR: ["r", "g", "b", "a"]}
const BEZIER_LABELS := ["Valeur", "← t", "← v", "→ t", "→ v"]
## Free, linear, balanced and mirrored, as an editor build of Godot numbers them.
const BEZIER_HANDLE_MODES := 4

## A handle sent as [time, value], or the fallback.
func _handle(value: Variant, fallback: Vector2) -> Vector2:
	return Vector2(float(value[0]), float(value[1])) if value is Array and value.size() == 2 else fallback

## Scripts cannot read a key's handle mode, but the editor build stores it in
## the track's keys as handle_modes.
func _bezier_handle_mode(animation: Animation, track: int, key: int) -> int:
	var modes: Variant = (animation.get("tracks/%d/keys" % track) as Dictionary).get("handle_modes")
	return int(modes[key]) if modes is PackedInt32Array and key < modes.size() else 0

## Sets a key's handle mode, then lets Godot reshape its handles as the editor
## does: linear handles vanish, balanced and mirrored ones follow the out handle.
func _set_bezier_handle_mode(animation: Animation, track: int, key: int, mode: int) -> void:
	var property := "tracks/%d/keys" % track
	var keys := (animation.get(property) as Dictionary).duplicate(true)
	var modes: PackedInt32Array = keys.get("handle_modes", PackedInt32Array())
	modes.resize(animation.track_get_key_count(track))
	modes[key] = mode
	keys["handle_modes"] = modes
	animation.set(property, keys)
	if mode == 1:
		animation.bezier_track_set_key_in_handle(track, key, Vector2.ZERO)
		animation.bezier_track_set_key_out_handle(track, key, Vector2.ZERO)
	elif mode > 1:
		animation.bezier_track_set_key_out_handle(track, key, animation.bezier_track_get_key_out_handle(track, key))

## Adds, removes, reorders or configures a track on a copy of the animation and
## answers with the whole track block before and after.
func _edit_animation_tracks(payload: Variant) -> void:
	var reply := {"kind": "animation_tracks", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var op := str(payload.get("op", "")) if payload is Dictionary else ""
	# A new track goes last, so an added track has no index yet.
	var animation := _requested_track(payload, reply) if op != "add" else _requested_animation(payload, reply)
	if not animation:
		return
	var edited := animation.duplicate() as Animation
	var track := int(payload.track) if payload.get("track") is float else -1
	var selected := track
	match op:
		"add":
			var player := world.get_node_or_null(NodePath(str(payload.get("player", "")))) as AnimationPlayer
			var root := player.get_node_or_null(player.root_node)
			var node := world.get_node_or_null(NodePath(str(payload.get("node", ""))))
			var kind := str(payload.get("type", ""))
			if not root or not node or not NEW_TRACK_KINDS.has(kind):
				reply["error"] = "Choisissez un nœud de la scène pour ajouter une piste."
				_report(reply)
				return
			if kind == "audio" and not AnimationCalls.plays(node):
				reply["error"] = "Une piste de son demande un AudioStreamPlayer."
				_report(reply)
				return
			if not kind in ["value", "bezier", "method", "audio"] and not node is Node3D:
				reply["error"] = "Les pistes de position, de rotation et d’échelle demandent un nœud 3D."
				_report(reply)
				return
			var target := str(root.get_path_to(node))
			var property := str(payload.get("property", ""))
			if kind in ["value", "bezier"]:
				var current: Variant = node.get_indexed(NodePath(property)) if not property.is_empty() else null
				if current == null or current is Object:
					reply["error"] = "Cette propriété n’existe pas sur le nœud choisi."
					_report(reply)
					return
				if kind == "bezier" and not typeof(current) in [TYPE_INT, TYPE_FLOAT]:
					reply["error"] = "Une courbe de Bézier anime un seul nombre. Choisissez une composante, comme position:y."
					_report(reply)
					return
				target += ":" + property
			var type: int = NEW_TRACK_KINDS[kind]
			# Two calls or two sounds at once need a track each.
			if not kind in ["method", "audio"] and animation.find_track(NodePath(target), type) >= 0:
				reply["error"] = "Cette piste existe déjà dans l’animation."
				_report(reply)
				return
			selected = edited.add_track(type)
			edited.track_set_path(selected, NodePath(target))
		"remove":
			edited.remove_track(track)
			selected = mini(track, edited.get_track_count() - 1)
		"move":
			var other := track + (1 if int(payload.get("direction", 1)) > 0 else -1)
			if other < 0 or other >= animation.get_track_count():
				reply["error"] = "Cette piste est déjà à l’extrémité de la liste."
				_report(reply)
				return
			edited.track_swap(track, other)
			selected = other
		"interp":
			var mode := int(payload.get("value", 1))
			if mode < Animation.INTERPOLATION_NEAREST or mode > Animation.INTERPOLATION_CUBIC_ANGLE:
				reply["error"] = "Mode d’interpolation inconnu."
				_report(reply)
				return
			edited.track_set_interpolation_type(track, mode)
		"loop_wrap":
			edited.track_set_interpolation_loop_wrap(track, bool(payload.get("value", true)))
		"use_blend":
			if animation.track_get_type(track) == Animation.TYPE_AUDIO:
				edited.audio_track_set_use_blend(track, bool(payload.get("value", true)))
		"enabled":
			edited.track_set_enabled(track, bool(payload.get("value", true)))
		_:
			reply["error"] = "Opération de piste inconnue."
			_report(reply)
			return
	var files := {}
	reply.merge({"resource": _animation_resource(animation), "before": _track_block(animation, files),
		"after": _track_block(edited, files), "track": selected})
	_with_animation_files(reply, files)
	_report(reply)

## Every stored property of an animation, skipping default values, as a scene
## file writes its section body. Godot rewrites this body identically for the
## 3,492 built-in animations of the test corpus.
func _animation_body(animation: Animation, files: Dictionary) -> String:
	var lines := PackedStringArray()
	for property in animation.get_property_list():
		if not property.usage & PROPERTY_USAGE_STORAGE:
			continue
		var value: Variant = animation.get(property.name)
		if not str(property.name).begins_with("tracks/"):
			var fallback: Variant = ClassDB.class_get_property_default_value("Animation", property.name)
			if typeof(value) == typeof(fallback) and value == fallback:
				continue
		lines.append("%s = %s" % [property.name, _animation_text(value, files)])
	return "\n".join(lines)

## Changes an animation's settings or name, or prepares a new or duplicated
## animation. The host edits the scene's library and sections from the reply.
func _edit_animation_clip(payload: Variant) -> void:
	var reply := {"kind": "animation_clip", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var op := str(payload.get("op", "")) if payload is Dictionary else ""
	var player := world.get_node_or_null(NodePath(str(payload.get("player", "")))) as AnimationPlayer if world and payload is Dictionary else null
	if not player:
		reply["error"] = "Ce lecteur n’existe plus dans la scène ouverte."
		_report(reply)
		return
	var library_name := StringName(str(payload.get("library", "")))
	var name := str(payload.get("animation", ""))
	var animation: Animation = null
	if op != "new":
		animation = _requested_animation(payload, reply)
		if not animation:
			return
		library_name = player.find_animation_library(animation)
	var library := player.get_animation_library(library_name) if player.has_animation_library(library_name) else null
	# The first animation of a player without libraries also creates the default one.
	var first := op == "new" and str(library_name).is_empty() and player.get_animation_library_list().is_empty()
	if not library and not first:
		reply["error"] = "Cette bibliothèque d’animations n’existe plus."
		_report(reply)
		return
	# A player names an animation "library/key", or "key" in the default library.
	var key := "" if not animation else name if str(library_name).is_empty() else name.trim_prefix(str(library_name) + "/")
	var new_key := str(payload.get("name", "")).strip_edges()
	if op in ["new", "duplicate", "rename"]:
		if new_key.is_empty() or ["/", ":", ",", "["].any(func(character: String) -> bool: return new_key.contains(character)):
			reply["error"] = "Ce nom d’animation n’est pas valide. Les caractères / : , [ sont interdits."
			_report(reply)
			return
		if library and library.has_animation(new_key) and new_key != key:
			reply["error"] = "Une animation porte déjà ce nom."
			_report(reply)
			return
	var files := {}
	var before := _animation_body(animation, files) if animation else ""
	var after := before
	match op:
		"settings":
			var edited := animation.duplicate() as Animation
			var value := float(payload.get("value", 0.0))
			match str(payload.get("field", "")):
				"length":
					if not is_finite(value) or value < 0.001:
						reply["error"] = "La durée doit être positive."
						_report(reply)
						return
					edited.length = value
				"step":
					if not is_finite(value) or value < 0.0:
						reply["error"] = "Le pas ne peut pas être négatif."
						_report(reply)
						return
					edited.step = value
				"loop_mode":
					edited.loop_mode = clampi(int(value), Animation.LOOP_NONE, Animation.LOOP_PINGPONG) as Animation.LoopMode
				_:
					reply["error"] = "Réglage d’animation inconnu."
					_report(reply)
					return
			after = _animation_body(edited, files)
		"rename":
			var edited := animation.duplicate() as Animation
			if animation.resource_name == key:
				edited.resource_name = new_key
			after = _animation_body(edited, files)
		"new", "duplicate":
			var created := Animation.new() if op == "new" else animation.duplicate() as Animation
			created.resource_name = new_key
			before = ""
			after = _animation_body(created, files)
		"delete":
			pass
		_:
			reply["error"] = "Opération d’animation inconnue."
			_report(reply)
			return
	reply.merge({"op": op, "first": first, "resource": _scene_resource(animation), "library_resource": _scene_resource(library),
		"library": str(library_name), "key": key, "new_key": new_key, "before": before, "after": after})
	_with_animation_files(reply, files)
	_report(reply)

func _describe_animation_key(payload: Variant) -> void:
	var reply := {"kind": "animation_key", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var animation := _requested_track(payload, reply)
	if not animation:
		return
	var track := int(payload.get("track", -1))
	var key := int(payload.get("key", -1))
	if key < 0 or key >= animation.track_get_key_count(track):
		reply["error"] = "Cette clé n’existe plus."
		_report(reply)
		return
	if animation.track_get_type(track) == Animation.TYPE_BEZIER:
		var handle_in := animation.bezier_track_get_key_in_handle(track, key)
		var handle_out := animation.bezier_track_get_key_out_handle(track, key)
		reply.merge({"value_kind": "bezier", "labels": BEZIER_LABELS,
			"values": [animation.bezier_track_get_key_value(track, key), handle_in.x, handle_in.y, handle_out.x, handle_out.y],
			"handle_mode": _bezier_handle_mode(animation, track, key)})
	elif animation.track_get_type(track) == Animation.TYPE_METHOD:
		var node := _track_node(payload, animation, track)
		var name := str(animation.method_track_get_name(track, key))
		var info := AnimationCalls.method_info(node, _detached_script(node) if node else null, name)
		var hint := ", ".join((info.get("args", []) as Array).map(func(argument: Dictionary) -> String: return str(argument.name)))
		reply.merge({"value_kind": "method", "text": name, "arguments": AnimationCalls.arguments_text(animation.method_track_get_params(track, key)),
			"hint": hint if not info.is_empty() else "méthode introuvable"})
	elif animation.track_get_type(track) == Animation.TYPE_AUDIO:
		var stream := animation.audio_track_get_key_stream(track, key) as AudioStream
		reply.merge({"value_kind": "audio", "text": _sound_name(stream), "labels": ["Coupe au début", "Coupe à la fin"],
			"values": [animation.audio_track_get_key_start_offset(track, key), animation.audio_track_get_key_end_offset(track, key)]})
	else:
		reply.merge(_key_fields(_key_value(animation, track, key), _angle_track(payload, animation, track)))
	reply.merge({"track": track, "key": key, "time": animation.track_get_key_time(track, key)})
	_report(reply)

func _edit_animation_keys(payload: Variant) -> void:
	# JSON numbers arrive as floats. The host matches the request as an integer.
	var reply := {"kind": "animation_keys", "request": int(payload.get("request", 0)) if payload is Dictionary else 0}
	var animation := _requested_track(payload, reply)
	if not animation:
		return
	var track := int(payload.get("track", -1))
	var edited := animation.duplicate() as Animation
	# Selected keys come as [track, key] pairs, possibly on several tracks.
	var by_track := {}
	for pair: Variant in payload.get("keys", []):
		if not pair is Array or pair.size() != 2:
			continue
		var pair_track := int(pair[0])
		var key := int(pair[1])
		if pair_track < 0 or pair_track >= animation.get_track_count() or key < 0 or key >= animation.track_get_key_count(pair_track):
			continue
		var keys: Array = by_track.get_or_add(pair_track, [])
		if not key in keys:
			keys.append(key)
	for keys: Array in by_track.values():
		keys.sort()
	var indices: Array = by_track.get(track, [])
	var touched: Array = [track]
	# The [track, time] of each key to keep selected after the edit.
	var select := []
	match str(payload.get("op", "")):
		"move":
			var delta := float(payload.get("delta", 0.0))
			touched = by_track.keys()
			for edited_track: int in touched:
				var keys: Array = by_track[edited_track]
				var moved := []
				for key: int in keys:
					var time := clampf(animation.track_get_key_time(edited_track, key) + delta, 0.0, animation.length)
					if animation.step > 0.0:
						time = clampf(snappedf(time, animation.step), 0.0, animation.length)
					moved.append([time, animation.track_get_key_value(edited_track, key), animation.track_get_key_transition(edited_track, key)])
					select.append([edited_track, time])
				for index in range(keys.size() - 1, -1, -1):
					edited.track_remove_key(edited_track, keys[index])
				for key: Array in moved:
					edited.track_insert_key(edited_track, key[0], key[1], key[2])
		"delete":
			touched = by_track.keys()
			for edited_track: int in touched:
				var keys: Array = by_track[edited_track]
				for index in range(keys.size() - 1, -1, -1):
					edited.track_remove_key(edited_track, keys[index])
		"insert":
			var time := clampf(float(payload.get("time", 0.0)), 0.0, animation.length)
			if animation.step > 0.0:
				time = clampf(snappedf(time, animation.step), 0.0, animation.length)
			var value: Variant = null
			if animation.track_get_type(track) in [Animation.TYPE_METHOD, Animation.TYPE_AUDIO]:
				value = _new_call(payload, animation, track, reply)
				if value == null:
					_report(reply)
					return
			elif animation.track_get_key_count(track) == 0:
				value = _track_target_value(payload, animation, track)
			else:
				value = _interpolated(animation, track, time)
			if value == null:
				reply["error"] = "L’insertion de clé n’est pas encore disponible pour ce type de piste."
				_report(reply)
				return
			if animation.track_get_type(track) == Animation.TYPE_BEZIER and typeof(value) in [TYPE_INT, TYPE_FLOAT]:
				value = [float(value), -0.25, 0.0, 0.25, 0.0]
			if animation.track_find_key(track, time, Animation.FIND_MODE_APPROX) >= 0:
				reply["error"] = "Une clé existe déjà à cet instant."
				_report(reply)
				return
			edited.track_insert_key(track, time, value)
			select.append([track, time])
		"set":
			var number := float(payload.get("number", 0.0))
			var field := int(payload.get("field", -1))
			if by_track.size() != 1 or indices.size() != 1 or not is_finite(number):
				reply["error"] = "Choisissez une seule clé et une valeur numérique."
				_report(reply)
				return
			var key: int = indices[0]
			if field < 0:
				var time := clampf(number, 0.0, animation.length)
				edited.track_remove_key(track, key)
				edited.track_insert_key(track, time, animation.track_get_key_value(track, key), animation.track_get_key_transition(track, key))
				select.append([track, time])
			elif animation.track_get_type(track) == Animation.TYPE_BEZIER and field in [1, 2, 3, 4]:
				# Godot keeps the other handle balanced or mirrored, as its key's mode says.
				var handle := animation.bezier_track_get_key_in_handle(track, key) if field < 3 else animation.bezier_track_get_key_out_handle(track, key)
				handle[(field - 1) % 2] = number
				if field < 3:
					edited.bezier_track_set_key_in_handle(track, key, handle)
				else:
					edited.bezier_track_set_key_out_handle(track, key, handle)
				select.append([track, animation.track_get_key_time(track, key)])
			elif animation.track_get_type(track) == Animation.TYPE_AUDIO:
				var stream := animation.audio_track_get_key_stream(track, key) as AudioStream
				var other := animation.audio_track_get_key_end_offset(track, key) if field == 0 else animation.audio_track_get_key_start_offset(track, key)
				if number < 0.0 or (stream and stream.get_length() > 0.0 and number + other >= stream.get_length()):
					reply["error"] = "Il ne resterait rien de ce son."
					_report(reply)
					return
				if field == 0:
					edited.audio_track_set_key_start_offset(track, key, number)
				else:
					edited.audio_track_set_key_end_offset(track, key, number)
				select.append([track, animation.track_get_key_time(track, key)])
			else:
				if _angle_track(payload, animation, track):
					number = deg_to_rad(number)
				var value: Variant = _with_field(_key_value(animation, track, key), field, number)
				if value == null:
					reply["error"] = "Cette valeur ne se modifie pas encore ici."
					_report(reply)
					return
				if animation.track_get_type(track) == Animation.TYPE_BEZIER:
					edited.bezier_track_set_key_value(track, key, value)
				else:
					edited.track_set_key_value(track, key, value)
				select.append([track, animation.track_get_key_time(track, key)])
		"bezier":
			# One drag in the curve view: the key's time and value, or one handle.
			# Godot keeps the other handle balanced or mirrored, as the key's mode says.
			if by_track.size() != 1 or indices.size() != 1 or animation.track_get_type(track) != Animation.TYPE_BEZIER:
				reply["error"] = "Choisissez une seule clé d’une courbe de Bézier."
				_report(reply)
				return
			var key: int = indices[0]
			var part := str(payload.get("part", "key"))
			var time := float(payload.get("key_time", animation.track_get_key_time(track, key)))
			var value := float(payload.get("key_value", animation.bezier_track_get_key_value(track, key)))
			var handle_in := _handle(payload.get("in_handle"), animation.bezier_track_get_key_in_handle(track, key))
			var handle_out := _handle(payload.get("out_handle"), animation.bezier_track_get_key_out_handle(track, key))
			if not part in ["key", "in", "out"] or not is_finite(time) or not is_finite(value) \
					or not handle_in.is_finite() or not handle_out.is_finite():
				reply["error"] = "Ce déplacement de courbe n’est pas valide."
				_report(reply)
				return
			var before := animation.track_get_key_time(track, key)
			if part == "key" and not is_equal_approx(time, before):
				# A dragged key lands on the animation's step, like a moved key.
				time = clampf(time, 0.0, animation.length)
				if animation.step > 0.0:
					time = clampf(snappedf(time, animation.step), 0.0, animation.length)
				var other := animation.track_find_key(track, time, Animation.FIND_MODE_APPROX)
				if other >= 0 and other != key:
					reply["error"] = "Une clé existe déjà à cet instant."
					_report(reply)
					return
				# Moving the key keeps its handles and handle mode.
				edited.track_set_key_time(track, key, time)
				key = edited.track_find_key(track, time, Animation.FIND_MODE_APPROX)
			else:
				time = before
			match part:
				"key":
					edited.bezier_track_set_key_value(track, key, value)
				"in":
					edited.bezier_track_set_key_in_handle(track, key, handle_in)
				"out":
					edited.bezier_track_set_key_out_handle(track, key, handle_out)
			select.append([track, time])
		"call":
			# Another method with its first arguments, other arguments, or another sound.
			if by_track.size() != 1 or indices.size() != 1:
				reply["error"] = "Choisissez une seule clé."
				_report(reply)
				return
			var key: int = indices[0]
			if payload.has("arguments") and animation.track_get_type(track) == Animation.TYPE_METHOD:
				var node := _track_node(payload, animation, track)
				var name := animation.method_track_get_name(track, key)
				var arguments := []
				var wrong := AnimationCalls.read_arguments(str(payload.arguments),
					AnimationCalls.method_info(node, _detached_script(node) if node else null, str(name)), arguments)
				if not wrong.is_empty():
					reply["error"] = wrong
					_report(reply)
					return
				edited.track_set_key_value(track, key, {"method": name, "args": arguments})
			elif animation.track_get_type(track) == Animation.TYPE_AUDIO:
				var stream := _payload_stream(payload, reply)
				if not stream:
					_report(reply)
					return
				edited.audio_track_set_key_stream(track, key, stream)
				edited.audio_track_set_key_start_offset(track, key, 0.0)
				edited.audio_track_set_key_end_offset(track, key, 0.0)
			else:
				var value: Variant = _new_call(payload, animation, track, reply)
				if value == null:
					_report(reply)
					return
				edited.track_set_key_value(track, key, value)
			select.append([track, animation.track_get_key_time(track, key)])
		"handle_mode":
			var mode := int(payload.get("value", 0))
			if by_track.size() != 1 or indices.size() != 1 or animation.track_get_type(track) != Animation.TYPE_BEZIER \
					or mode < 0 or mode >= BEZIER_HANDLE_MODES:
				reply["error"] = "Choisissez une seule clé d’une courbe de Bézier."
				_report(reply)
				return
			var key: int = indices[0]
			_set_bezier_handle_mode(edited, track, key, mode)
			select.append([track, animation.track_get_key_time(track, key)])
		_:
			reply["error"] = "Opération de clé inconnue."
			_report(reply)
			return
	if touched.is_empty():
		reply["error"] = "Aucune clé sélectionnée."
		_report(reply)
		return
	var files := {}
	var edits := []
	for edited_track: int in touched:
		var property := "tracks/%d/keys" % edited_track
		edits.append({"track": edited_track, "before": _animation_text(animation.get(property), files), "after": _animation_text(edited.get(property), files)})
	var times: Array[float] = []
	for key in edited.track_get_key_count(track):
		times.append(edited.track_get_key_time(track, key))
	reply.merge({"resource": _animation_resource(animation), "edits": edits, "times": times, "select": select})
	_with_animation_files(reply, files)
	_report(reply)

# Spike, to throw away: several actions at once, for `actions.rs`.

## What the handlers of single edits answer while a batch runs them.
var captured: Variant = null
var batch_value := []
var scene_source := ""

## Does each action on the live scene, notes what the host has to write, then takes all of
## it back: the scene the host sends next shows it.
func _action_batch(payload: Dictionary) -> void:
	scene_source = payload.scene
	live_value.pause()
	var undo: Array[Callable] = []
	var replies := []
	var error := ""
	var number := 0
	for action: Dictionary in payload.actions:
		error = _batch_action(action, number, replies, undo)
		if not error.is_empty():
			break
		number += 1
	captured = null
	undo.reverse()
	for back in undo:
		back.call()
	live_value.resume()
	var reply := {"kind": "action_batch", "request": int(payload.request), "replies": replies if error.is_empty() else []}
	if not error.is_empty():
		reply.error = "action %d %s: %s" % [number, JSON.stringify(payload.actions[number]).left(160), error]
	_report(reply)

func _batch_action(action: Dictionary, number: int, replies: Array, undo: Array[Callable]) -> String:
	var known := []
	for key in ["create", "instance", "set", "move"]:
		if action.has(key):
			known = {"create": ["create", "in", "name", "to"], "instance": ["instance", "in", "name", "to"],
				"set": ["set", "class", "to"], "move": ["move", "in"]}[key]
	if known.is_empty():
		return "it needs create, instance, set or move"
	for key: String in action:
		if not key in known:
			return "unknown key %s, it takes %s" % [key, ", ".join(known)]
	var values: Variant = action.get("to", {})
	if not values is Dictionary:
		return "`to` is an object of properties"
	if action.has("create") or action.has("instance"):
		var parent := world.get_node_or_null(NodePath(str(action.get("in", "."))))
		if not parent or (parent != world and parent.owner != world):
			return "no local node %s" % action.get("in", ".")
		var node: Node
		var name := str(action.get("name", action.get("create", "")))
		var reply := {"kind": "create", "parent": str(world.get_path_to(parent)), "class": "", "managed": parent is Container}
		if action.has("create"):
			var type := str(action.create)
			if not ClassDB.class_exists(type) or not ClassDB.is_parent_class(type, "Node") or not ClassDB.can_instantiate(type):
				return "%s is not a node class of Godot" % type
			node = ClassDB.instantiate(type)
			reply["class"] = type
			reply["control"] = node is Control
		else:
			var file := str(action.instance)
			if not ResourceLoader.exists(file, "PackedScene"):
				return "no scene %s" % file
			if _depends_on_scene(file, scene_source):
				return "%s holds the open scene" % file
			node = (ResourceLoader.load(file, "PackedScene") as PackedScene).instantiate()
			if name.is_empty():
				name = str(node.name)
			_detach_scripts(node)
			reply["kind"] = "instance"
			reply["file"] = file
		if name.validate_node_name() != name or name.is_empty() or parent.has_node(NodePath(name)):
			node.free()
			return "the name %s is taken or not valid" % name
		node.name = name
		parent.add_child(node)
		node.owner = world
		undo.append(_free_scene.bind(node))
		reply["path"] = str(world.get_path_to(node))
		reply["name"] = name
		replies.append(reply)
		return _batch_values(node, values, number, replies, undo)
	if action.has("set"):
		var paths: Array = action["set"] if action["set"] is Array else [action["set"]]
		for path: Variant in paths:
			var found: Array[Node] = []
			if "*" in str(path):
				for node: Node in world.find_children("*", "", true, false):
					if node.owner == world and str(world.get_path_to(node)).match(str(path)) \
							and ("**" in str(path) or str(path).count("/") == str(world.get_path_to(node)).count("/")):
						found.append(node)
			elif world.get_node_or_null(NodePath(str(path))):
				found.append(world.get_node(NodePath(str(path))))
			if action.has("class"):
				found = found.filter(func(node: Node) -> bool: return node.is_class(str(action["class"])))
			if found.is_empty():
				return "no node %s" % path
			for node in found:
				var error := _batch_values(node, values, number, replies, undo)
				if not error.is_empty():
					return error
		return ""
	var node := world.get_node_or_null(NodePath(str(action.move)))
	var target := world.get_node_or_null(NodePath(str(action.get("in", "."))))
	if not node or not target:
		return "no node %s" % (action.get("in", ".") if node else action.move)
	if node.get_parent() == target:
		return "it is already there"
	captured = []
	_reparent({"request": 0, "source": action.move, "parent": action.get("in", ".")})
	var answer: Dictionary = captured[0]
	captured = null
	if answer.has("error"):
		return answer.error
	answer.merge({"source": str(action.move), "parent": str(world.get_path_to(target))})
	replies.append(answer)
	var from := node.get_parent()
	var place := node.get_index()
	var pose: Transform3D = node.transform
	node.reparent(target)
	node.owner = world
	undo.append(func() -> void:
		node.reparent(from)
		from.move_child(node, place)
		node.owner = world
		node.transform = pose)
	return ""

func _batch_values(node: Node, values: Dictionary, number: int, replies: Array, undo: Array[Callable]) -> String:
	var path := str(world.get_path_to(node))
	for key: String in values:
		var error := _batch_value(node, path, key.replace(":", CHAIN), values[key], number, replies, undo)
		if not error.is_empty():
			return "%s.%s: %s" % [path, key, error]
	return ""

func _batch_value(node: Node, path: String, property: String, value: Variant, number: int, replies: Array, undo: Array[Callable]) -> String:
	if node is Node3D and property in ["position", "rotation", "scale"]:
		var wanted: Variant = _field_value(TYPE_VECTOR3, value, node)
		if wanted == null:
			return "it takes [x, y, z]" + (", in degrees" if property == "rotation" else "")
		var before: Variant = _pose(node)
		var old: Transform3D = node.transform
		undo.append(func() -> void: node.transform = old)
		node.set("rotation_degrees" if property == "rotation" else property, wanted)
		replies.append({"kind": "pose", "path": path, "component": property, "before": before, "after": _pose(node)})
		return ""
	if node is Node3D and property == "visible":
		if not value is bool:
			return "it takes true or false"
		undo.append(node.set.bind("visible", node.visible))
		node.set("visible", value)
		replies.append({"kind": "visible", "path": path, "shown": value})
		return ""
	var target := _resolve(node, property, true)
	if target.is_empty():
		return "no resource of this scene there: give {\"new\": CLASS} to the slot first"
	if not str(target.file).is_empty():
		return "this resource is in %s: a batch only writes the scene" % target.file
	var info := _property_info(target.object, target.property)
	if info.is_empty() and target.object != node:
		return "%s has no such property" % target.object.get_class()
	captured = []
	if value is Dictionary and value.has("new"):
		if _scene_value(target.object, target.property) != null:
			captured = null
			return "the slot already holds a resource: change its properties with %s:NAME" % property
		var type := str(value["new"])
		_new_node_resource({"path": path, "property": property, "class": type})
		var made: Dictionary = captured[0]
		captured = null
		if made.has("error"):
			return "a %s does not go there (%s)" % [type, info.get("hint_string", "")]
		var resource: Resource = ClassDB.instantiate(type)
		# As if the scene held it already: the host knows its real id under this name.
		resource.resource_path = "%s::batch%d" % [scene_file, replies.size()]
		resource.resource_scene_unique_id = "batch%d" % replies.size()
		made["mark"] = resource.resource_scene_unique_id
		replies.append(made)
		undo.append(target.object.set.bind(target.property, null))
		target.object.set(target.property, resource)
		for inner: String in value:
			if inner != "new":
				var error := _batch_value(node, path, property + CHAIN + inner, value[inner], number, replies, undo)
				if not error.is_empty():
					return "%s: %s" % [inner, error]
		return ""
	if value is Dictionary and value.has("file"):
		_set_node_resource_file({"path": path, "property": property, "file": value.file})
	else:
		batch_value = []
		if int(info.get("type", TYPE_NIL)) == TYPE_COLOR and value is Array and value.size() == 3:
			value = value + [1.0]
		_compute_property_edit({"path": path, "property": property, "value": value})
	var answer: Dictionary = captured[0]
	captured = null
	if answer.has("error"):
		if info.is_empty():
			return "%s has no such property" % node.get_class()
		return "%s It is a %s %s, not %s." % [answer.error, type_string(info.type), info.hint_string, JSON.stringify(value)]
	replies.append(answer)
	if value is Dictionary and value.has("file"):
		undo.append(target.object.set.bind(target.property, target.object.get(target.property)))
		target.object.set(target.property, load(value.file) if not str(value.file).is_empty() else null)
	elif not batch_value.is_empty():
		undo.append(batch_value[0].set.bind(batch_value[1], batch_value[0].get(batch_value[1])))
		batch_value[0].set(batch_value[1], batch_value[2])
	return ""
