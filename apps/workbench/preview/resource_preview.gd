extends Node
## Small pictures of resources, as Godot's editor shows them: a lit sphere
## for a material, the mesh itself for a mesh, the image for a texture.

const SIZE := 96

var view := SubViewport.new()
var camera := Camera3D.new()
var shape := MeshInstance3D.new()
var sphere := SphereMesh.new()
## The requests still to draw: {key, resource}.
var queue: Array[Dictionary] = []
## The request in the view, drawn by the next draw.
var current: Dictionary = {}

func _init() -> void:
	view.size = Vector2i(SIZE, SIZE)
	view.own_world_3d = true
	view.transparent_bg = true
	view.render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child(view)
	var environment := Environment.new()
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.35, 0.35, 0.35)
	camera.environment = environment
	camera.fov = 30.0
	view.add_child(camera)
	var light := DirectionalLight3D.new()
	light.rotation_degrees = Vector3(-40, -35, 0)
	view.add_child(light)
	view.add_child(shape)
	sphere.radius = 0.5
	sphere.height = 1.0

func request(key: String, resource: Resource) -> void:
	queue.append({"key": key, "resource": resource})

## Whether a request waits for a draw.
func busy() -> bool:
	return not queue.is_empty() or not current.is_empty()

## Before a draw: the textures' pictures, which need no draw, and the next
## material or mesh put in the view for this draw.
func before_draw() -> Array:
	var done := []
	while current.is_empty() and not queue.is_empty():
		var next: Dictionary = queue.pop_front()
		var resource: Resource = next.resource
		if resource is Texture2D:
			var image := (resource as Texture2D).get_image()
			if image == null:
				done.append({"key": next.key, "error": "Cette texture n’a pas d’image à montrer."})
				continue
			done.append(_picture(next.key, image))
		elif resource is Material or resource is Mesh:
			_stage(resource)
			current = next
			view.render_target_update_mode = SubViewport.UPDATE_ONCE
		else:
			done.append({"key": next.key, "error": "Pas d’aperçu pour %s." % resource.get_class()})
	return done

## After a draw: the picture of the material or mesh it drew.
func after_draw() -> Array:
	if current.is_empty():
		return []
	var key: String = current.key
	current = {}
	shape.mesh = null
	shape.material_override = null
	return [_picture(key, view.get_texture().get_image())]

func _stage(resource: Resource) -> void:
	var center := Vector3.ZERO
	var radius := 0.5
	if resource is Material:
		shape.mesh = sphere
		shape.material_override = resource
	else:
		shape.mesh = resource
		var box := (resource as Mesh).get_aabb()
		center = box.get_center()
		radius = maxf(box.size.length() * 0.5, 0.001)
	var distance := radius / tan(deg_to_rad(camera.fov * 0.5)) * 1.05
	var eye := center + Vector3(0.0, 0.35, 1.0).normalized() * distance
	camera.transform = Transform3D(Basis.IDENTITY, eye).looking_at(center)
	camera.near = distance * 0.05
	camera.far = distance * 4.0
	# Godot sends a moved camera to the renderer at its next frame: this draw needs it now.
	RenderingServer.camera_set_transform(camera.get_camera_rid(), camera.transform)
	RenderingServer.camera_set_perspective(camera.get_camera_rid(), camera.fov, camera.near, camera.far)

func _picture(key: String, image: Image) -> Dictionary:
	image = image.duplicate()
	if image.is_compressed():
		image.decompress()
	image.convert(Image.FORMAT_RGBA8)
	if image.get_height() == 1:
		# A GradientTexture1D or a CurveTexture is a line of pixels: a strip shows it.
		image.resize(SIZE, SIZE / 4, Image.INTERPOLATE_BILINEAR)
	var scale := minf(1.0, float(SIZE) / maxf(image.get_width(), image.get_height()))
	if scale < 1.0:
		image.resize(maxi(1, roundi(image.get_width() * scale)), maxi(1, roundi(image.get_height() * scale)), Image.INTERPOLATE_BILINEAR)
	return {"key": key, "png": Marshalls.raw_to_base64(image.save_png_to_buffer())}
