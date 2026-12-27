## The grid and the origin axes of the 3D views, drawn as Godot's editor draws
## them (`_init_grid` and `_init_indicators` of its node_3d_editor_plugin.cpp).
## Godot computes one grid for its first view; here each view has its own.
extends RefCounted

## The settings `editors/3d/…` of Godot, with their default values.
const PRIMARY := Color(0.56, 0.56, 0.56, 0.5)
const SECONDARY := Color(0.38, 0.38, 0.38, 0.5)
const SIZE := 200
const STEPS := 8
const BIAS := -0.2
const LEVEL_MAX := 2

## The colors `axis_x_color`, `axis_y_color` and `axis_z_color` of Godot's theme.
const AXES: Array[Color] = [Color(0.96, 0.20, 0.32), Color(0.53, 0.84, 0.01), Color(0.16, 0.55, 0.96)]
const DISTANCES: Array[float] = [-1000000.0, -1000.0, 0.0, 1000.0, 1000000.0]

## Above the 20 layers of a scene: its cameras do not see the guides.
const FIRST_LAYER := 24
const SCENE_LAYERS := 0xFFFFF

## An orthographic view stands just outside the scene, which can be on one side
## of the origin: the guides behind its camera are drawn this far before it.
const FRONT := 0.1

## Godot's shader. Each segment is a rectangle placed on the screen; its two
## ends are in the matrix.
const ORIGIN_SHADER := "
shader_type spatial;
render_mode blend_mix, cull_disabled, unshaded, fog_disabled;
uniform float front;

void vertex() {
	vec3 point_a = MODEL_MATRIX[3].xyz;
	vec3 point_b = vec3(MODEL_MATRIX[0].x, MODEL_MATRIX[1].y, MODEL_MATRIX[2].z);
	vec4 view_a = VIEW_MATRIX * vec4(point_a, 1.0);
	vec4 view_b = VIEW_MATRIX * vec4(point_b, 1.0);
	if (PROJECTION_MATRIX[3][3] == 1.0) {
		view_a.z = min(view_a.z, -front);
		view_b.z = min(view_b.z, -front);
	}
	vec4 clip_a = PROJECTION_MATRIX * view_a;
	vec4 clip_b = PROJECTION_MATRIX * view_b;
	vec2 screen_a = VIEWPORT_SIZE * (0.5 * clip_a.xy / clip_a.w + 0.5);
	vec2 screen_b = VIEWPORT_SIZE * (0.5 * clip_b.xy / clip_b.w + 0.5);
	vec2 x_basis = normalize(screen_b - screen_a);
	vec2 y_basis = vec2(-x_basis.y, x_basis.x);
	float width = 3.0;
	vec2 screen_point_a = screen_a + width * (VERTEX.x * x_basis + VERTEX.y * y_basis);
	vec2 screen_point_b = screen_b + width * (VERTEX.x * x_basis + VERTEX.y * y_basis);
	vec2 screen_point_final = mix(screen_point_a, screen_point_b, VERTEX.z);
	vec4 clip_final = mix(clip_a, clip_b, VERTEX.z);
	POSITION = vec4(clip_final.w * ((2.0 * screen_point_final) / VIEWPORT_SIZE - 1.0), clip_final.z, clip_final.w);
	UV = VERTEX.yz * clip_final.w;
	if (!OUTPUT_IS_SRGB) {
		COLOR.rgb = mix(pow((COLOR.rgb + vec3(0.055)) * (1.0 / (1.0 + 0.055)), vec3(2.4)), COLOR.rgb * (1.0 / 12.92), lessThan(COLOR.rgb, vec3(0.04045)));
	}
}

void fragment() {
	float line_width = fwidth(UV.x * 0.5);
	float line_uv = abs(UV.x * 0.5);
	float line = smoothstep(line_width * 1.0, line_width * 0.25, line_uv);
	ALBEDO = COLOR.rgb;
	ALPHA *= COLOR.a * line;
}
"

## Godot builds the lines again when the camera moves. Here one mesh, in steps
## of the grid, is moved and scaled: UV holds whether a line is a primary one
## and the direction it is placed along.
const GRID_SHADER := "
shader_type spatial;
render_mode unshaded, fog_disabled;

uniform bool orthogonal;
uniform float grid_size;
uniform vec4 primary;
uniform vec4 secondary;
uniform vec2 center;
uniform bool skip_origin;
varying flat vec4 line_color;

void vertex() {
	line_color = UV.x > 0.5 ? primary : secondary;
	float place = UV.y > 0.5 ? VERTEX.y + center.y : VERTEX.x + center.x;
	if (skip_origin && abs(place) < 0.5) {
		line_color.a = 0.0;
	}
	if (!OUTPUT_IS_SRGB) {
		line_color.rgb = mix(pow((line_color.rgb + vec3(0.055)) * (1.0 / (1.0 + 0.055)), vec3(2.4)), line_color.rgb * (1.0 / 12.92), lessThan(line_color.rgb, vec3(0.04045)));
	}
}

void fragment() {
	vec3 normal = normalize(NORMAL);
	ALBEDO = line_color.rgb;
	float angle_fade = abs(dot(orthogonal ? vec3(0.0, 0.0, -1.0) : VIEW, normal));
	angle_fade = smoothstep(0.05, 0.2, angle_fade);
	vec3 world_pos = (INV_VIEW_MATRIX * vec4(VERTEX, 1.0)).xyz;
	vec3 world_normal = (INV_VIEW_MATRIX * vec4(normal, 0.0)).xyz;
	vec3 along = (world_pos - INV_VIEW_MATRIX[3].xyz) * (1.0 - abs(world_normal));
	float dist_fade = smoothstep(0.02, 0.3, 1.0 - length(along) / grid_size);
	ALPHA = line_color.a * dist_fade * angle_fade;
}
"

var show_origin := true
var show_grid := true

var _scenario: RID
var _origin := RID()
var _axes: MultiMesh
var _lines: ArrayMesh
var _shader := Shader.new()
## One `{instance, material}` for each view.
var _grids: Array[Dictionary] = []

func attach(world: World3D) -> void:
	_scenario = world.scenario
	_lines = _grid_mesh()
	_shader.code = GRID_SHADER
	_axes = _origin_mesh()
	_origin = _instance(_axes.get_rid())
	# The matrices of the segments are not places: Godot would hide the axes far from the origin.
	RenderingServer.instance_set_custom_aabb(_origin, AABB(Vector3.ONE * DISTANCES[0], Vector3.ONE * DISTANCES[4] * 2.0))

## The instances go before the world they are in.
func release() -> void:
	if _origin.is_valid():
		RenderingServer.free_rid(_origin)
		_origin = RID()
	_keep(0)

func _keep(count: int) -> void:
	while _grids.size() > count:
		RenderingServer.free_rid(_grids.pop_back().instance)

func _instance(base: RID) -> RID:
	var instance := RenderingServer.instance_create2(base, _scenario)
	RenderingServer.instance_geometry_set_cast_shadows_setting(instance, RenderingServer.SHADOW_CASTING_SETTING_OFF)
	RenderingServer.instance_geometry_set_flag(instance, RenderingServer.INSTANCE_FLAG_USE_BAKED_LIGHT, false)
	RenderingServer.instance_geometry_set_flag(instance, RenderingServer.INSTANCE_FLAG_IGNORE_OCCLUSION_CULLING, true)
	return instance

func _origin_mesh() -> MultiMesh:
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = PackedVector3Array([Vector3(0, -0.5, 0), Vector3(0, -0.5, 1), Vector3(0, 0.5, 1),
		Vector3(0, -0.5, 0), Vector3(0, 0.5, 1), Vector3(0, 0.5, 0)])
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var material := ShaderMaterial.new()
	material.shader = Shader.new()
	material.shader.code = ORIGIN_SHADER
	material.set_shader_parameter("front", FRONT)
	mesh.surface_set_material(0, material)
	var segments := MultiMesh.new()
	segments.transform_format = MultiMesh.TRANSFORM_3D
	segments.use_colors = true
	segments.mesh = mesh
	segments.instance_count = AXES.size() * 4
	for index in AXES.size():
		var axis := Vector3.ZERO
		axis[index] = 1.0
		for part in 4:
			var near := DISTANCES[part] if DISTANCES[part] > 0.0 else DISTANCES[part + 1]
			var far := DISTANCES[part + 1] if DISTANCES[part] > 0.0 else DISTANCES[part]
			segments.set_instance_transform(index * 4 + part, Transform3D(Basis.from_scale(axis * far), axis * near))
			segments.set_instance_color(index * 4 + part, AXES[index])
	return segments

func _grid_mesh() -> ArrayMesh:
	var points := PackedVector3Array()
	var normals := PackedVector3Array()
	var kinds := PackedVector2Array()
	for index in range(-SIZE, SIZE + 1):
		var primary := 1.0 if index % STEPS == 0 else 0.0
		points.append_array([Vector3(index, -SIZE, 0), Vector3(index, SIZE, 0), Vector3(-SIZE, index, 0), Vector3(SIZE, index, 0)])
		kinds.append_array([Vector2(primary, 0), Vector2(primary, 0), Vector2(primary, 1), Vector2(primary, 1)])
	normals.resize(points.size())
	normals.fill(Vector3.BACK)
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = points
	arrays[Mesh.ARRAY_NORMAL] = normals
	arrays[Mesh.ARRAY_TEX_UV] = kinds
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_LINES, arrays)
	return mesh

## Follows the cameras before a draw. A view that looks through a camera of the
## scene gives null: it shows the game, without the guides.
func update(cameras: Array[Camera3D], flat: bool) -> void:
	while _grids.size() < cameras.size():
		var material := ShaderMaterial.new()
		material.shader = _shader
		var instance := _instance(_lines.get_rid())
		RenderingServer.instance_geometry_set_material_override(instance, material.get_rid())
		RenderingServer.instance_set_layer_mask(instance, 1 << (FIRST_LAYER + _grids.size()))
		_grids.append({"instance": instance, "material": material})
	_keep(cameras.size())
	var seen := 0
	for index in cameras.size():
		var layer := 1 << (FIRST_LAYER + index)
		var camera := cameras[index]
		var shown := show_grid and camera != null and not flat
		RenderingServer.instance_set_visible(_grids[index].instance, shown)
		if camera:
			camera.cull_mask = SCENE_LAYERS | layer
			seen |= layer
		if shown:
			_place(_grids[index], camera)
	RenderingServer.instance_set_visible(_origin, show_origin and not flat)
	RenderingServer.instance_set_layer_mask(_origin, seen)

func _place(grid: Dictionary, camera: Camera3D) -> void:
	var position := camera.global_position
	var orthogonal := camera.projection == Camera3D.PROJECTION_ORTHOGONAL
	# The ground, or in an orthographic view the plane that faces it.
	var c := Vector3.AXIS_Y as int
	var distance := absf(position.y)
	if orthogonal:
		c = camera.global_basis.z.abs().max_axis_index()
		distance = camera.size / 2.0
	var a := (c + 1) % 3
	var b := (c + 2) % 3
	# In Godot, the levels are whole powers of 8, rounded down from powers of 10.
	var highest := int(LEVEL_MAX / (log(STEPS) / log(10.0)))
	var level := log(maxf(distance, 0.000001)) / log(STEPS) + BIAS
	var clamped := clampf(level, 0.0, highest)
	var decimals := clamped - floorf(clamped)
	var small := pow(STEPS, floorf(clamped))
	var large := small * STEPS
	var center := Vector2(int(position[a] / large), int(position[b] / large)) * STEPS
	var basis := Basis()
	for column in 3:
		var direction := Vector3.ZERO
		direction[[a, b, c][column]] = small
		basis[column] = direction
	grid.merge({"axes": [a, b, c], "step": small}, true)
	var origin := Vector3.ZERO
	origin[a] = center.x * small
	origin[b] = center.y * small
	if orthogonal and position.dot(camera.global_basis.z) < FRONT:
		origin[c] = (position - camera.global_basis.z * FRONT)[c]
	RenderingServer.instance_set_transform(grid.instance, Transform3D(basis, origin))
	var material: ShaderMaterial = grid.material
	material.set_shader_parameter("orthogonal", orthogonal)
	material.set_shader_parameter("grid_size", (SIZE - STEPS) * clampf(pow(STEPS, level - 1.0), 1.0, pow(STEPS, highest)))
	material.set_shader_parameter("primary", _vector(PRIMARY.lerp(SECONDARY, decimals)))
	material.set_shader_parameter("secondary", _vector(Color(SECONDARY, SECONDARY.a * (1.0 - decimals))))
	material.set_shader_parameter("center", center)
	material.set_shader_parameter("skip_origin", show_origin)

func _vector(color: Color) -> Vector4:
	return Vector4(color.r, color.g, color.b, color.a)

## For the test: how many pixels changed in each view since the last probe, and
## how many of them are on an axis or on a line of the grid.
var _probed: Array[Image] = []

func probe(viewports: Array[SubViewport], cameras: Array[Camera3D]) -> Array:
	var rows := []
	var images: Array[Image] = []
	for index in viewports.size():
		var image := viewports[index].get_texture().get_image()
		image.convert(Image.FORMAT_RGBA8)
		images.append(image)
		var row := {"changed": 0, "axes": 0, "lines": 0}
		rows.append(row)
		if index >= _probed.size() or _probed[index].get_size() != image.get_size():
			continue
		var before := _probed[index].get_data().to_int32_array()
		var after := image.get_data().to_int32_array()
		if before == after:
			continue
		var axes := _screen_axes(cameras[index])
		var width := image.get_width()
		for at in after.size():
			if before[at] == after[at] or not _differs(before[at], after[at]):
				continue
			row.changed += 1
			@warning_ignore("integer_division")
			var pixel := Vector2(at % width, at / width) + Vector2(0.5, 0.5)
			for axis: PackedVector2Array in axes:
				if Geometry2D.get_closest_point_to_segment(pixel, axis[0], axis[1]).distance_to(pixel) < 3.0:
					row.axes += 1
					break
			if _on_line(pixel, cameras[index], _grids[index]):
				row.lines += 1
	_keep_pictures(images)
	_probed = images
	return rows

var _kept := 0

## What the probes compared, for a test that fails: see `WORKBENCH_PICTURES` in check.sh.
func _keep_pictures(images: Array[Image]) -> void:
	var folder := OS.get_environment("WORKBENCH_PICTURES")
	if folder.is_empty():
		return
	for index in images.size():
		images[index].save_png(folder.path_join("probe-%d-view-%d.png" % [_kept, index]))
	_kept += 1

## Whether two colors are apart: the glow of a scene spreads a line over the
## whole picture, by one or two levels.
func _differs(first: int, second: int) -> bool:
	for shift: int in [0, 8, 16]:
		if absi(((first >> shift) & 255) - ((second >> shift) & 255)) > 10:
			return true
	return false

func _screen_axes(camera: Camera3D) -> Array[PackedVector2Array]:
	var axes: Array[PackedVector2Array] = []
	for index in 3:
		var ends := [Vector3.ZERO, Vector3.ZERO]
		ends[0][index] = -1000.0
		ends[1][index] = 1000.0
		# Only what is in front of the camera has a place on the screen.
		var inverse := camera.global_transform.affine_inverse()
		var depths: Array[float] = [-(inverse * ends[0]).z, -(inverse * ends[1]).z]
		if maxf(depths[0], depths[1]) <= 0.1:
			continue
		for end in 2:
			if depths[end] < 0.1:
				ends[end] = ends[end].lerp(ends[1 - end], (0.1 - depths[end]) / (depths[1 - end] - depths[end]))
		axes.append(PackedVector2Array([camera.unproject_position(ends[0]), camera.unproject_position(ends[1])]))
	return axes

func _on_line(pixel: Vector2, camera: Camera3D, grid: Dictionary) -> bool:
	if not grid.has("axes"):
		return false
	var normal := Vector3.ZERO
	normal[grid.axes[2]] = 1.0
	var from := camera.project_ray_origin(pixel)
	var along := camera.project_ray_normal(pixel)
	var hit: Variant = Plane(normal).intersects_ray(from, along)
	if hit == null and camera.projection == Camera3D.PROJECTION_ORTHOGONAL:
		hit = Plane(normal).intersects_ray(from, -along)
	if hit == null:
		return false
	for axis: int in [grid.axes[0], grid.axes[1]]:
		var line: Vector3 = hit
		line[axis] = snappedf(line[axis], grid.step)
		if camera.unproject_position(line).distance_to(pixel) < 2.0:
			return true
	return false
