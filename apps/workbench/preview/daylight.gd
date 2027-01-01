extends RefCounted
## The preview sun and environment of the 3D views, as Godot's editor makes them
## (`_load_default_preview_settings` and `_preview_settings_changed` of its
## `node_3d_editor_plugin.cpp`). A scene with its own light or environment goes without.

const SUN := "DirectionalLight3D"
const ENVIRONMENT := "WorldEnvironment"

var sun := DirectionalLight3D.new()
var environment := Environment.new()
var sky := ProceduralSkyMaterial.new()
## What shows without a preview environment: the clear color of the project, and no light.
var bare := Environment.new()
## Behind a 2D scene: a plain gray.
var flat := Environment.new()
var settings := {}
var stage: SubViewport

func attach(to: SubViewport) -> void:
	stage = to
	sun.shadow_enabled = true
	sun.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_4_SPLITS
	environment.sky = Sky.new()
	environment.sky.sky_material = sky
	environment.background_mode = Environment.BG_SKY
	bare.background_mode = Environment.BG_CLEAR_COLOR
	bare.ambient_light_source = Environment.AMBIENT_SOURCE_DISABLED
	flat.background_mode = Environment.BG_COLOR
	flat.background_color = Color(0.3, 0.31, 0.33)
	apply({}, null)

func apply(next: Dictionary, world: Node) -> void:
	settings = next
	# Euler angles from the height above the horizon and from the north, as in Godot.
	sun.rotation = Vector3(deg_to_rad(-_number("altitude", 60.0)), deg_to_rad(180.0 - _number("azimuth", 30.0)), 0.0)
	sun.light_color = _color("sun_color", Color.WHITE)
	sun.light_energy = _number("sun_energy", 1.0)
	sun.directional_shadow_max_distance = _number("shadow", 100.0)
	var top := _color("sky", Color(0.385, 0.454, 0.55))
	var bottom := _color("ground", Color(0.2, 0.169, 0.133))
	var horizon := top.lerp(bottom, 0.5)
	var bright := horizon.get_luminance() * 3.333
	horizon = horizon.lerp(Color(bright, bright, bright), 0.5)
	sky.energy_multiplier = _number("energy", 1.0)
	sky.sky_top_color = top
	sky.sky_horizon_color = horizon
	sky.ground_bottom_color = bottom
	sky.ground_horizon_color = horizon
	environment.ssao_enabled = settings.get("ao", false)
	environment.glow_enabled = settings.get("glow", true) and RenderingServer.get_current_rendering_method() != "gl_compatibility"
	environment.sdfgi_enabled = settings.get("gi", false)
	environment.tonemap_mode = Environment.TONE_MAPPER_FILMIC if settings.get("tonemap", false) else Environment.TONE_MAPPER_LINEAR
	follow(world)

## Turns the previews off where the scene has its own.
func follow(world: Node) -> void:
	var lit := _lit(world)
	if lit and not sun.is_inside_tree():
		stage.add_child(sun)
	elif not lit and sun.get_parent():
		sun.get_parent().remove_child(sun)
	# The fallback gives way by itself to a WorldEnvironment of the scene.
	stage.find_world_3d().fallback_environment = _around(world)

func _lit(world: Node) -> bool:
	return settings.get("sun", true) and world is Node3D and not _has(world, SUN)

func _around(world: Node) -> Environment:
	if world is CanvasItem:
		return flat
	return environment if settings.get("environment", true) else bare

## The same light for a scene held in another view. The caller frees the sun it gets, if any.
func light(view: SubViewport, world: Node) -> Node:
	# Its own sky: a shared one is filtered again for each view, and the open scene changes a little.
	view.find_world_3d().fallback_environment = _around(world).duplicate(true)
	if not _lit(world):
		return null
	var copy := sun.duplicate()
	view.add_child(copy)
	return copy

func release() -> void:
	stage.find_world_3d().fallback_environment = null
	sun.free()

## A scene with these nodes, for the host to paste in the open one.
func nodes(with_sun: bool, with_environment: bool, file: String) -> String:
	var root := Node3D.new()
	root.name = "Root"
	if with_sun:
		_put(root, sun.duplicate(), SUN)
	if with_environment:
		var node := WorldEnvironment.new()
		node.environment = environment.duplicate(true)
		_put(root, node, ENVIRONMENT)
	var packed := PackedScene.new()
	packed.pack(root)
	var error := ResourceSaver.save(packed, file)
	root.free()
	return FileAccess.get_file_as_string(file) if error == OK else ""

func _put(root: Node, node: Node, called: String) -> void:
	node.name = called
	root.add_child(node)
	node.owner = root

func _has(world: Node, kind: String) -> bool:
	return world.is_class(kind) or not world.find_children("*", kind, true, false).is_empty()

func _number(name: String, fallback: float) -> float:
	return float(settings.get(name, fallback))

func _color(name: String, fallback: Color) -> Color:
	var value: Variant = settings.get(name)
	return Color(value[0], value[1], value[2]) if value is Array and value.size() == 3 else fallback
