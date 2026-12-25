extends RefCounted
## What the tools of 2D particles need of Godot: to play them in the view, the
## rectangle they stay in, the points of an image they can start from, and the
## same particles on the other processor. The host writes the scene.

const CLASSES := ["CPUParticles2D", "GPUParticles2D"]
## Reading each pixel of a larger image would stop the preview for long.
const LARGEST := 2048 * 2048
## Godot puts the points of a mask in a texture this wide.
const ROW := 2048

## The particles of the selected nodes and of what is under them.
var playing: Array[Node2D] = []
var followed := []
var paused := false
## When the last particles of a burst are gone, in seconds.
var until := 0.0
var measure := {}

static func handles(node: Node) -> bool:
	return node is GPUParticles2D or node is CPUParticles2D

## Follows the selection.
func follow(world: Node, paths: Array) -> void:
	if followed == paths:
		return
	followed = paths.duplicate()
	var found: Array[Node2D] = []
	for path: String in paths:
		var node := world.get_node_or_null(NodePath(path)) if world else null
		if not node:
			continue
		for each: Node in [node] + node.find_children("*", "", true, false):
			if handles(each) and not each in found:
				found.append(each)
	playing = found
	until = _now() + _longest()
	_hold(paused)

func forget() -> void:
	playing = []
	followed = []
	measure = {}

func pause(on: bool) -> void:
	paused = on
	until = _now() + _longest()
	_hold(on)

func restart(node: Node) -> void:
	node.call("restart")
	until = _now() + _longest()

## Particles on the processor move by themselves, even when nothing is drawn.
func _hold(on: bool) -> void:
	for node in playing:
		if is_instance_valid(node) and node is CPUParticles2D:
			node.set_process_internal(not on)

func _longest() -> float:
	var longest := 0.0
	for node in playing:
		if is_instance_valid(node):
			longest = maxf(longest, float(node.get("lifetime")) / maxf(float(node.get("speed_scale")), 0.01))
	return minf(longest, 60.0) + 0.5

func _now() -> float:
	return Time.get_ticks_msec() / 1000.0

## Whether something moves in the view.
func live() -> bool:
	if not measure.is_empty():
		return true
	if paused:
		return false
	for node in playing:
		if is_instance_valid(node) and node.is_visible_in_tree() and bool(node.get("emitting")):
			until = _now() + _longest()
			return true
	return not playing.is_empty() and _now() < until

## Starts to look where the particles of a node go.
func begin_measure(request: int, node: GPUParticles2D, seconds: float) -> void:
	measure = {"request": request, "node": node, "left": seconds, "area": Rect2(), "emitting": node.emitting}
	if not node.emitting:
		node.emitting = true

## Looks once more, after a draw. Gives the answer at the end, or nothing yet.
func look(delta: float) -> Dictionary:
	if measure.is_empty():
		return {}
	var node: GPUParticles2D = measure.node if is_instance_valid(measure.node) else null
	if not node:
		var lost := {"request": measure.request, "error": "Ces particules ne sont plus dans la scène."}
		measure = {}
		return lost
	var seen := node.capture_rect()
	measure.area = seen if measure.area == Rect2() else (measure.area as Rect2).merge(seen)
	measure.left -= delta
	if measure.left > 0.0:
		return {}
	node.emitting = measure.emitting
	var area: Rect2 = measure.area
	var reply := {"request": measure.request, "area": [area.position.x, area.position.y, area.size.x, area.size.y]}
	measure = {}
	return reply

## An image of the project, as its file has it.
static func image_of(file: String) -> Image:
	var image := Image.load_from_file(ProjectSettings.globalize_path(file)) if FileAccess.file_exists(file) else null
	if not image or image.is_empty():
		var texture := ResourceLoader.load(file) as Texture2D if ResourceLoader.exists(file) else null
		image = texture.get_image() if texture else null
	if not image or image.is_empty():
		return null
	if image.is_compressed():
		image.decompress()
	return image

## The pixels particles can start from, as Godot reads them: {points, normals, colors}, or {error}.
static func mask(options: Dictionary) -> Dictionary:
	var image := image_of(str(options.image))
	if not image:
		return {"error": "%s ne se lit pas comme une image." % str(options.image).get_file()}
	var size := image.get_size()
	if size.x * size.y > LARGEST:
		return {"error": "Cette image est trop grande : %d × %d pixels au plus." % [2048, 2048]}
	image.convert(Image.FORMAT_RGBA8)
	var data := image.get_data()
	# One more pixel on each side, twice, so that no neighbour is outside.
	var wide := size.x + 4
	var solid := PackedByteArray()
	solid.resize(wide * (size.y + 4))
	for y in size.y:
		for x in size.x:
			if data[(y * size.x + x) * 4 + 3] > 128:
				solid[(y + 2) * wide + x + 2] = 1
	var border := bool(options.border)
	var outward := border and str(options.direction) == "outward"
	var near: Array[int] = [-wide - 1, -wide, -wide + 1, -1, 1, wide - 1, wide, wide + 1]
	var points := PackedVector2Array()
	var normals := PackedVector2Array()
	for x in size.x:
		for y in size.y:
			var at := (y + 2) * wide + x + 2
			if solid[at] == 0:
				continue
			if border:
				var inside := true
				for step in near:
					if solid[at + step] == 0:
						inside = false
						break
				if inside:
					continue
			points.append(Vector2(x, y))
			if outward:
				var normal := Vector2.ZERO
				for across in range(-2, 3):
					for down in range(-2, 3):
						if solid[at + down * wide + across] == 0:
							normal += Vector2(across, down).normalized()
				normals.append(normal.normalized())
	if points.is_empty():
		return {"error": "Tous les pixels de cette image sont transparents."}
	if str(options.direction) == "image":
		var directions := image_of(str(options.normals))
		if not directions:
			return {"error": "Choisissez l’image des directions."}
		if directions.get_size() != size:
			return {"error": "L’image des directions doit avoir la même taille que le masque."}
		directions.convert(Image.FORMAT_RGBA8)
		for point in points:
			var color := directions.get_pixelv(Vector2i(point))
			normals.append(Vector2(color.r - 0.5, color.g - 0.5).normalized())
	var colors := PackedColorArray()
	if bool(options.colors):
		for point in points:
			colors.append(image.get_pixelv(Vector2i(point)))
	if bool(options.centered):
		var offset := -Vector2(size) / 2.0
		for index in points.size():
			points[index] += offset
	return {"points": points, "normals": normals, "colors": colors}

## The properties of particles on the processor that take a mask.
static func cpu_changes(found: Dictionary) -> Dictionary:
	var changes := {
		"emission_shape": CPUParticles2D.EMISSION_SHAPE_POINTS if found.normals.is_empty() else CPUParticles2D.EMISSION_SHAPE_DIRECTED_POINTS,
		"emission_points": found.points,
	}
	if not found.normals.is_empty():
		changes.emission_normals = found.normals
	if not found.colors.is_empty():
		changes.emission_colors = found.colors
	return changes

## The same for the material of particles on the graphics card.
static func gpu_changes(found: Dictionary) -> Dictionary:
	var count: int = found.points.size()
	var changes := {
		"emission_shape": ParticleProcessMaterial.EMISSION_SHAPE_POINTS if found.normals.is_empty() else ParticleProcessMaterial.EMISSION_SHAPE_DIRECTED_POINTS,
		"emission_point_texture": _texture(found.points),
		"emission_point_count": count,
	}
	if not found.normals.is_empty():
		changes.emission_normal_texture = _texture(found.normals)
	if not found.colors.is_empty():
		var bytes := PackedByteArray()
		for color: Color in found.colors:
			bytes.append_array([color.r8, color.g8, color.b8, color.a8])
		changes.emission_color_texture = _image(bytes, count, 4, Image.FORMAT_RGBA8)
	return changes

static func _texture(places: PackedVector2Array) -> ImageTexture:
	var numbers := PackedFloat32Array()
	for place in places:
		numbers.append(place.x)
		numbers.append(place.y)
	return _image(numbers.to_byte_array(), places.size(), 8, Image.FORMAT_RGF)

static func _image(bytes: PackedByteArray, count: int, each: int, format: Image.Format) -> ImageTexture:
	var rows := count / ROW + 1
	bytes.resize(ROW * rows * each)
	return ImageTexture.create_from_image(Image.create_from_data(ROW, rows, false, format, bytes))

## The same particles as a node of the other class, as Godot converts them.
static func converted(node: Node2D, value_of: Callable) -> Node2D:
	var copy: Node2D = CPUParticles2D.new() if node is GPUParticles2D else GPUParticles2D.new()
	copy.call("convert_from_particles", node)
	copy.name = node.name
	# Then what both classes have and this node changed. The host keeps the unique name itself.
	for info in node.get_property_list():
		var name := str(info.name)
		if int(info.usage) & PROPERTY_USAGE_STORAGE == 0 or name in ["script", "unique_name_in_owner"] or name.begins_with("metadata/") or not name in copy:
			continue
		var value: Variant = value_of.call(node, name)
		if value != ClassDB.class_get_property_default_value(node.get_class(), name):
			copy.set(name, value)
	# Godot keeps the shape of a mask but loses its points.
	var found := _points_of(node)
	if not found.points.is_empty():
		var target: Object = copy if copy is CPUParticles2D else (copy as GPUParticles2D).process_material
		var changes := cpu_changes(found) if copy is CPUParticles2D else gpu_changes(found)
		for name: String in changes:
			target.set(name, changes[name])
	return copy

## The points that particles start from: {points, normals, colors}, empty without a mask.
static func _points_of(node: Node2D) -> Dictionary:
	var found := {"points": PackedVector2Array(), "normals": PackedVector2Array(), "colors": PackedColorArray()}
	if node is CPUParticles2D:
		if node.emission_shape in [CPUParticles2D.EMISSION_SHAPE_POINTS, CPUParticles2D.EMISSION_SHAPE_DIRECTED_POINTS]:
			found.points = node.emission_points
			found.colors = node.emission_colors
			if node.emission_shape == CPUParticles2D.EMISSION_SHAPE_DIRECTED_POINTS:
				found.normals = node.emission_normals
		return found
	var material := (node as GPUParticles2D).process_material as ParticleProcessMaterial
	if not material or not material.emission_shape in [ParticleProcessMaterial.EMISSION_SHAPE_POINTS, ParticleProcessMaterial.EMISSION_SHAPE_DIRECTED_POINTS]:
		return found
	var count := material.emission_point_count
	for color in _pixels(material.emission_point_texture, count):
		found.points.append(Vector2(color.r, color.g))
	if material.emission_shape == ParticleProcessMaterial.EMISSION_SHAPE_DIRECTED_POINTS:
		for color in _pixels(material.emission_normal_texture, count):
			found.normals.append(Vector2(color.r, color.g))
	found.colors = _pixels(material.emission_color_texture, count)
	return found

static func _pixels(texture: Texture2D, count: int) -> PackedColorArray:
	var colors := PackedColorArray()
	var image := texture.get_image() if texture else null
	if image:
		for index in mini(count, image.get_width() * image.get_height()):
			colors.append(image.get_pixel(index % image.get_width(), index / image.get_width()))
	return colors

## A scene with this only node, as text: the host takes its lines and its resources.
static func text_of(node: Node) -> String:
	var packed := PackedScene.new()
	var file := "res://__workbench/donor.tscn"
	var text := ""
	if packed.pack(node) == OK and ResourceSaver.save(packed, file) == OK:
		text = FileAccess.get_file_as_string(file)
	DirAccess.remove_absolute(ProjectSettings.globalize_path(file))
	return text
