extends "comparison.gd"
## The scene that an agent proposes, held in views of its own: see docs/agent.md. The image is
## made of them instead of the views of the open scene, which stays as it is. The marks are those
## of a comparison, from the open scene to this one.

## The image shows the proposal.
var shown := false
## One for each view of the open scene: {viewport, camera}. `view` is the first one.
var screens: Array[Dictionary] = []
var sun: Node
var guides := preload("guides.gd").new()
var overlay := CanvasLayer.new()
var painter := Marks.new()
## The images that its reflection probes need.
var probe_images := 0
## The version to tell the host about, once an image has it.
var untold := ""

class Marks extends Node2D:
	var marks: Array[Dictionary] = []
	var canvas: Node2D

	func _draw() -> void:
		canvas.draw_marks(self, marks)

func attach(outer: SubViewport, _overlay: CanvasLayer = null) -> void:
	outer.add_child(view)
	guides.attach(view.find_world_3d())
	overlay.layer = 100
	view.add_child(ghosts)
	view.add_child(overlay)
	overlay.add_child(flat)
	overlay.add_child(painter)
	painter.canvas = engine.canvas
	flat.modulate = Color(1.0, 0.45, 0.45, 0.55)
	screens = [_screen(view)]

func _screen(viewport: SubViewport) -> Dictionary:
	var camera := Camera3D.new()
	camera.physics_interpolation_mode = Node.PHYSICS_INTERPOLATION_MODE_OFF
	viewport.add_child(camera)
	return {"viewport": viewport, "camera": camera}

## `file` holds the proposed scene and `nodes` what it changes. Empty when there is none any more.
func show(payload: Dictionary) -> void:
	_drop()
	if not payload.has("file"):
		shown = false
		_turn_on()
		return
	# The proposal was taken back before Godot came to it: the next message says what to show.
	if not FileAccess.file_exists(payload.file):
		turn(false)
		return
	untold = str(payload.version)
	var packed := ResourceLoader.load(payload.file, "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
	var scene := packed.instantiate() if packed else null
	if not scene is Node3D and not scene is CanvasItem:
		if scene:
			engine._free_scene(scene)
		shown = false
		_turn_on()
		_report("Godot ne peut pas ouvrir la scène proposée.")
		return
	engine._detach_scripts(scene)
	view.add_child(scene)
	held = scene
	relight()
	probe_images = engine._images_of_probes(held)
	for screen in screens:
		(screen.camera as Camera3D).make_current()
	asked = payload.nodes
	waiting = 2
	turn(payload.shown)

## The sun and the sky of the previews, as they are now.
func relight() -> void:
	if sun:
		sun.free()
	sun = engine.daylight.light(view, held) if held else null

## Shows the proposal, or the open scene again.
func turn(on: bool) -> void:
	shown = on and held != null
	_turn_on()

func screen(index: int) -> SubViewport:
	return screens[index].viewport

func pending() -> bool:
	return waiting > 0 or not untold.is_empty()

func release() -> void:
	_drop()
	guides.release()

func _turn_on() -> void:
	for screen in screens:
		(screen.viewport as SubViewport).render_target_update_mode = SubViewport.UPDATE_ALWAYS if shown else SubViewport.UPDATE_DISABLED

func _drop() -> void:
	clear()
	untold = ""
	_forget()
	relight()

func _before() -> Node:
	return engine.world

func _after() -> Node:
	return held

func _flat_marks() -> Array[Dictionary]:
	return painter.marks

func _tell(_marks: Array[Dictionary]) -> void:
	painter.queue_redraw()
	if engine.targets.is_empty():
		drawn()

## An image has just been drawn.
func drawn() -> void:
	if waiting == 0 and not untold.is_empty():
		_report("")

func _report(error: String) -> void:
	engine._report({"kind": "proposed", "version": int(untold), "error": error})
	untold = ""

## Before each image: the same views as those of the open scene.
func follow() -> void:
	if not shown:
		return
	var views: Array[Dictionary] = engine.views
	while screens.size() > views.size():
		(screens.pop_back().viewport as SubViewport).queue_free()
	while screens.size() < views.size():
		var viewport := SubViewport.new()
		viewport.world_3d = view.find_world_3d()
		screens.append(_screen(viewport))
		view.get_parent().add_child(viewport)
		(screens.back().camera as Camera3D).make_current()
		_turn_on()
	for index in views.size():
		var from: SubViewport = views[index].viewport
		var to: SubViewport = screens[index].viewport
		to.size = from.size
		to.size_2d_override = from.size_2d_override
		to.canvas_transform = from.canvas_transform
		var source: Camera3D = views[index].camera
		var camera: Camera3D = screens[index].camera
		for property: String in engine.CAMERA_COPIED:
			camera.set(property, source.get(property))
		camera.global_transform = source.global_transform
		camera.force_update_transform()
	var cameras: Array[Camera3D] = engine._guide_cameras()
	for index in cameras.size():
		cameras[index] = screens[index].camera if cameras[index] else null
	guides.show_grid = engine.guides.show_grid
	guides.show_origin = engine.guides.show_origin
	guides.update(cameras, held is CanvasItem)
	flat.transform = view.canvas_transform
	painter.queue_redraw()
