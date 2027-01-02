extends Node
## The functions, constructors, members, operators and constants that go with
## the methods of methods.gd, on its values.

const FUNCTIONS: Array[Callable] = [sin, cos, tan, sinh, cosh, tanh, asin, acos, atan, asinh, acosh, atanh, sqrt, log, exp,
	absf, signf, floorf, ceilf, roundf, is_nan, is_inf, is_finite, is_zero_approx, deg_to_rad, rad_to_deg, linear_to_db,
	db_to_linear, step_decimals, floori, ceili, roundi, floor, ceil, round, abs, sign]
const OF_TWO: Array[Callable] = [atan2, fmod, fposmod, snappedf, pow, is_equal_approx, ease, angle_difference, pingpong,
	maxf, minf, max, min, snapped]
const OF_THREE: Array[Callable] = [lerpf, lerp_angle, inverse_lerp, smoothstep, move_toward, rotate_toward, wrapf, wrap,
	clampf, clamp, lerp]
const OF_INTEGERS: Array[Callable] = [posmod, maxi, mini, snappedi, wrapi, wrap, clampi, clamp, max, min, snapped]
const LARGER: Array[Callable] = [remap, cubic_interpolate, cubic_interpolate_angle, bezier_interpolate, bezier_derivative]
const IN_TIME: Array[Callable] = [cubic_interpolate_in_time, cubic_interpolate_angle_in_time]

const MEMBERS := {
	TYPE_VECTOR2: ["x", "y"], TYPE_VECTOR2I: ["x", "y"], TYPE_RECT2: ["position", "size", "end"],
	TYPE_RECT2I: ["position", "size", "end"], TYPE_VECTOR3: ["x", "y", "z"], TYPE_VECTOR3I: ["x", "y", "z"],
	TYPE_TRANSFORM2D: ["x", "y", "origin"], TYPE_VECTOR4: ["x", "y", "z", "w"], TYPE_VECTOR4I: ["x", "y", "z", "w"],
	TYPE_PLANE: ["x", "y", "z", "d", "normal"], TYPE_QUATERNION: ["x", "y", "z", "w"],
	TYPE_AABB: ["position", "size", "end"], TYPE_BASIS: ["x", "y", "z"], TYPE_TRANSFORM3D: ["basis", "origin"],
	TYPE_PROJECTION: ["x", "y", "z", "w"],
	TYPE_COLOR: ["r", "g", "b", "a", "r8", "g8", "b8", "a8", "h", "s", "v", "ok_hsl_h", "ok_hsl_s", "ok_hsl_l"],
}
## The types that each type multiplies.
const PRODUCTS := {
	TYPE_TRANSFORM2D: [TYPE_TRANSFORM2D, TYPE_VECTOR2, TYPE_RECT2, TYPE_FLOAT, TYPE_INT],
	TYPE_VECTOR2: [TYPE_TRANSFORM2D, TYPE_VECTOR2, TYPE_FLOAT, TYPE_INT], TYPE_RECT2: [TYPE_TRANSFORM2D],
	TYPE_VECTOR3: [TYPE_TRANSFORM3D, TYPE_BASIS, TYPE_QUATERNION, TYPE_VECTOR3, TYPE_FLOAT, TYPE_INT],
	TYPE_AABB: [TYPE_TRANSFORM3D], TYPE_PLANE: [TYPE_TRANSFORM3D],
	TYPE_TRANSFORM3D: [TYPE_TRANSFORM3D, TYPE_VECTOR3, TYPE_AABB, TYPE_PLANE, TYPE_FLOAT, TYPE_INT],
	TYPE_BASIS: [TYPE_BASIS, TYPE_VECTOR3, TYPE_FLOAT, TYPE_INT],
	TYPE_QUATERNION: [TYPE_QUATERNION, TYPE_VECTOR3, TYPE_FLOAT, TYPE_INT],
	TYPE_PROJECTION: [TYPE_PROJECTION, TYPE_VECTOR4], TYPE_VECTOR4: [TYPE_PROJECTION, TYPE_VECTOR4, TYPE_FLOAT, TYPE_INT],
	TYPE_VECTOR2I: [TYPE_VECTOR2I, TYPE_INT, TYPE_FLOAT], TYPE_VECTOR3I: [TYPE_VECTOR3I, TYPE_INT, TYPE_FLOAT],
	TYPE_VECTOR4I: [TYPE_VECTOR4I, TYPE_INT, TYPE_FLOAT], TYPE_COLOR: [TYPE_COLOR, TYPE_FLOAT, TYPE_INT],
	TYPE_FLOAT: [TYPE_VECTOR2, TYPE_VECTOR2I, TYPE_VECTOR3, TYPE_VECTOR3I, TYPE_VECTOR4, TYPE_VECTOR4I, TYPE_COLOR,
		TYPE_QUATERNION],
	TYPE_INT: [TYPE_VECTOR2, TYPE_VECTOR2I, TYPE_VECTOR3, TYPE_VECTOR3I, TYPE_VECTOR4, TYPE_VECTOR4I, TYPE_COLOR,
		TYPE_QUATERNION],
}
const INTEGERS := [TYPE_INT, TYPE_VECTOR2I, TYPE_VECTOR3I, TYPE_VECTOR4I]

var lines: PackedStringArray = []
@onready var values: Dictionary = get_parent().values


func _ready() -> void:
	functions()
	conversions()
	statics()
	members()
	operators()
	arrays()
	texts()
	print("\n".join(lines))
	get_tree().quit()


func show(name: String, result: Variant) -> void:
	lines.append("%s %d %s %s" % [type_string(typeof(result)), lines.size(), name, var_to_str(result)])


func functions() -> void:
	var numbers: Array = values[TYPE_FLOAT].filter(is_finite)
	for function in FUNCTIONS:
		for n: float in values[TYPE_FLOAT]:
			if is_finite(n) or not function.get_method() in ["floori", "ceili", "roundi"]:
				show(function.get_method(), function.call(n))
	for function: Callable in [floor, ceil, round, abs, sign]:
		for type in [TYPE_INT, TYPE_VECTOR2, TYPE_VECTOR2I, TYPE_VECTOR3, TYPE_VECTOR3I, TYPE_VECTOR4, TYPE_VECTOR4I]:
			for value: Variant in values[type]:
				show(function.get_method(), function.call(value))
	for i in numbers.size():
		var n := func(by: int) -> float: return numbers[(i * (by + 1) + by) % numbers.size()]
		for turn in 9:
			for function in OF_TWO:
				show(function.get_method(), function.call(numbers[i], n.call(turn)))
			for function in OF_THREE:
				show(function.get_method(), function.call(numbers[i], n.call(turn), n.call(turn + 1)))
			for function in LARGER:
				show(function.get_method(), function.call(numbers[i], n.call(turn), n.call(turn + 1), n.call(2), n.call(3)))
			for function in IN_TIME:
				show(function.get_method(), function.call(numbers[i], n.call(turn), n.call(2), n.call(3), n.call(turn + 1),
						n.call(4), n.call(5), n.call(6)))
	for a: int in [0, 1, -1, 7, -13, 100, 9223372036854775807, -9223372036854775807]:
		show("nearest_po2", nearest_po2(a))
		show("absi", absi(a))
		show("signi", signi(a))
		for b: int in [3, -5, 1, 64]:
			for function in OF_INTEGERS:
				var count := 2 if function.get_method() in ["posmod", "maxi", "mini", "snappedi", "max", "min", "snapped"] else 3
				show(function.get_method(), function.callv([a, b, b + 9].slice(0, count)))
	var zero := 0
	show("posmod", posmod(5, zero))
	show("nearest_po2", nearest_po2(4097))
	for type in [TYPE_VECTOR2, TYPE_VECTOR2I, TYPE_VECTOR3, TYPE_VECTOR3I, TYPE_VECTOR4, TYPE_VECTOR4I]:
		for at in values[type].size():
			show("snapped", snapped(values[type][at], values[type][(at + 1) % values[type].size()]))
	for type in [TYPE_VECTOR2, TYPE_VECTOR3, TYPE_VECTOR4, TYPE_QUATERNION, TYPE_BASIS, TYPE_COLOR, TYPE_TRANSFORM2D,
			TYPE_TRANSFORM3D]:
		for at in values[type].size():
			show("lerp", lerp(values[type][at], values[type][(at + 1) % values[type].size()], 0.3))


func conversions() -> void:
	for v: Vector2 in values[TYPE_VECTOR2].filter(func(v: Vector2) -> bool: return v.is_finite()):
		show("Vector2i", Vector2i(v))
		show("Rect2", Rect2(v, v * 2))
		show("Rect2i", Rect2i(Rect2(v, v * 2)))
		show("Transform2D", Transform2D(v, v.orthogonal(), v * 3))
		show("Transform2D", Transform2D(v.x, v))
		show("Transform2D", Transform2D(v.x, v, v.y, v * 2))
	for v: Vector2i in values[TYPE_VECTOR2I]:
		show("Vector2", Vector2(v))
		show("Rect2", Rect2(Rect2i(v, v)))
	for v: Vector3 in values[TYPE_VECTOR3]:
		if v.is_finite():
			show("Vector3i", Vector3i(v))
		show("Plane", Plane(v))
		show("Plane", Plane(v, 2.5))
		show("Plane", Plane(v, Vector3(1, 2, 3)))
		show("Plane", Plane(v, Vector3(1, 2, 3), Vector3(-4, 5, 0.5)))
		show("AABB", AABB(v, v))
		for angle: float in [0.7, 0.0, -2.5]:
			show("Basis", Basis(v, angle))
			show("Quaternion", Quaternion(v, angle))
		for to: Vector3 in values[TYPE_VECTOR3]:
			show("Quaternion", Quaternion(v, to))
	for v: Vector3i in values[TYPE_VECTOR3I]:
		show("Vector3", Vector3(v))
	for v: Vector4 in values[TYPE_VECTOR4].filter(func(v: Vector4) -> bool: return v.is_finite()):
		show("Vector4i", Vector4i(v))
	for v: Vector4i in values[TYPE_VECTOR4I]:
		show("Vector4", Vector4(v))
	for q: Quaternion in values[TYPE_QUATERNION]:
		show("Basis", Basis(q))
	for b: Basis in values[TYPE_BASIS]:
		show("Quaternion", Quaternion(b))
		show("Transform3D", Transform3D(b, Vector3(1, 2, 3)))
		show("Basis", Basis(b.y, b.z, b.x))
	for t: Transform3D in values[TYPE_TRANSFORM3D]:
		show("Projection", Projection(t))
		show("Transform3D", Transform3D(Projection(t)))
	for p: Projection in values[TYPE_PROJECTION]:
		show("Transform3D", Transform3D(p))
		show("Projection", Projection(p.y, p.x, p.w, p.z))
	for code: String in ["red", "Dark-Blue", "#abc", "#12345678", "fa8", "00ff7f", "nothing", "", "#12", "WEB GRAY", "#xyz"]:
		show("Color", Color(code))
		show("Color", Color(code, 0.25))
		show("html", Color.html(code))
		show("html_is_valid", Color.html_is_valid(code))
		show("from_string", Color.from_string(code, Color(0.1, 0.2, 0.3)))
	show("html", Color.html("1g0000"))
	show("html", Color.html("0g0000"))
	show("Color", Color(Color.RED, 0.5))
	show("Color", Color(0.1, 0.2, 0.3))


func statics() -> void:
	var numbers: Array = values[TYPE_FLOAT].filter(is_finite)
	for i in numbers.size():
		var n := func(by: int) -> float: return numbers[(i * 3 + by * 7) % numbers.size()]
		show("from_angle", Vector2.from_angle(numbers[i]))
		show("octahedron_decode", Vector3.octahedron_decode(Vector2(n.call(0), n.call(1))))
		show("from_euler", Quaternion.from_euler(Vector3(n.call(0), n.call(1), n.call(2))))
		for order in 7:
			show("from_euler", Basis.from_euler(Vector3(n.call(0), n.call(1), n.call(2)), order))
		show("from_scale", Basis.from_scale(Vector3(n.call(0), n.call(1), n.call(2))))
		show("from_hsv", Color.from_hsv(n.call(0), n.call(1), n.call(2)))
		show("from_hsv", Color.from_hsv(n.call(0) / 3, n.call(1), n.call(2), n.call(3)))
		show("from_ok_hsl", Color.from_ok_hsl(n.call(0), n.call(1), n.call(2)))
		show("from_ok_hsl", Color.from_ok_hsl(i * 0.11, 0.1 * i, 0.95 - 0.1 * i, 0.5))
		show("create_perspective", Projection.create_perspective(n.call(0) * 50, n.call(1), n.call(2), n.call(3), i % 2 == 0))
		show("create_perspective_hmd", Projection.create_perspective_hmd(60, 1.5, 0.1 + i, 100, i % 2 == 0, i % 4, n.call(1), 2))
		show("create_for_hmd", Projection.create_for_hmd(i % 4, 1.5, 0.06, 0.12 + n.call(0), 0.05, 1.5, 0.1, 100))
		show("create_orthogonal", Projection.create_orthogonal(n.call(0), n.call(1), n.call(2), n.call(3), n.call(4), 50))
		show("create_orthogonal_aspect", Projection.create_orthogonal_aspect(n.call(0), n.call(1), 0.1, 90, i % 2 == 0))
		show("create_frustum", Projection.create_frustum(n.call(0), n.call(1), n.call(2), n.call(3), n.call(4), n.call(5)))
		show("create_frustum_aspect", Projection.create_frustum_aspect(2 + i, 1.5, Vector2(0.1, n.call(0)), 0.2, 30, i % 2 == 0))
		show("get_fovy", Projection.get_fovy(n.call(0) * 60, n.call(1)))
	for flip: bool in [true, false]:
		show("create_depth_correction", Projection.create_depth_correction(flip))
	for r: Rect2 in values[TYPE_RECT2]:
		show("create_light_atlas_rect", Projection.create_light_atlas_rect(r))
	for box: AABB in values[TYPE_AABB]:
		show("create_fit_aabb", Projection.create_fit_aabb(box))
	for v: Vector3 in values[TYPE_VECTOR3]:
		show("looking_at", Basis.looking_at(v))
		show("looking_at", Basis.looking_at(v, Vector3(0.1, 0.5, -3), true))
	show("looking_at", Basis.looking_at(Vector3.ONE, Vector3.ZERO))
	show("from_euler", Basis.from_euler(Vector3(1, 2, 3)))
	for code: int in [0, 0xff8000ff, 0x12345678, -1, 0x123456789abcdef]:
		show("hex", Color.hex(code))
		show("hex64", Color.hex64(code))
		show("from_rgbe9995", Color.from_rgbe9995(code))
		show("from_rgba8", Color.from_rgba8(code & 255, 300, -4))
		show("Color8", Color8(code & 255, 20, 30, 40))


func members() -> void:
	for type: int in MEMBERS:
		for at in values[type].size():
			for member: String in MEMBERS[type]:
				var value: Variant = values[type][at]
				var found: Variant = value[member]
				show(member, found)
				var other: Variant = values[type][(at + 1) % values[type].size()][member]
				if typeof(other) != TYPE_FLOAT or is_finite(other):
					value[member] = other
					show("set " + member, value)
	show("constants", [Vector2.INF, Vector3.MODEL_LEFT, Vector3.MODEL_RIGHT, Vector3.MODEL_TOP, Vector3.MODEL_BOTTOM,
			Vector3.MODEL_FRONT, Vector3.MODEL_REAR, Basis.FLIP_X, Basis.FLIP_Y, Basis.FLIP_Z, Transform3D.FLIP_X,
			Transform3D.FLIP_Y, Transform3D.FLIP_Z, Projection.ZERO, Projection.PLANE_FAR, Vector3.AXIS_Z,
			Basis.IDENTITY, Transform2D.FLIP_Y, Vector4i.MIN, Plane.PLANE_XZ])


func operators() -> void:
	for type: int in PRODUCTS:
		for other: int in PRODUCTS[type]:
			for at in values[type].size():
				for turn in 3:
					var a: Variant = values[type][at]
					var b: Variant = values[other][(at + turn) % values[other].size()]
					show("%s * %s" % [type_string(type), type_string(other)], a * b)
					var divides: bool = other in [TYPE_FLOAT, TYPE_INT] or other == type
					if divides and not type in [TYPE_FLOAT, TYPE_INT, TYPE_TRANSFORM2D, TYPE_TRANSFORM3D, TYPE_BASIS,
							TYPE_PROJECTION, TYPE_QUATERNION]:
						var by: Variant = b
						if type in INTEGERS:
							by = {TYPE_VECTOR2I: Vector2i(3, -2), TYPE_VECTOR3I: Vector3i(3, -2, 5),
									TYPE_VECTOR4I: Vector4i(3, -2, 5, 7), TYPE_INT: 3, TYPE_FLOAT: 0.3}[other]
						show("%s / %s" % [type_string(type), type_string(other)], a / by)
						if type in INTEGERS and other in INTEGERS:
							show("%s %% %s" % [type_string(type), type_string(other)], a % by)
					elif divides and other in [TYPE_FLOAT, TYPE_INT]and not type in [TYPE_FLOAT, TYPE_INT]:
						show("%s / %s" % [type_string(type), type_string(other)], a / b)
	for type in [TYPE_VECTOR2, TYPE_VECTOR2I, TYPE_VECTOR3, TYPE_VECTOR3I, TYPE_VECTOR4, TYPE_VECTOR4I, TYPE_QUATERNION, TYPE_COLOR]:
		for at in values[type].size():
			var a: Variant = values[type][at]
			var b: Variant = values[type][(at + 1) % values[type].size()]
			show("+", a + b)
			show("-", a - b)
			show("unary", -a)
			show("==", [a == b, a != b, a == a])
			if type != TYPE_QUATERNION and type != TYPE_COLOR:
				show("<", [a < b, a <= b, a > b, a >= b])
	for p: Plane in values[TYPE_PLANE]:
		show("unary", -p)


func arrays() -> void:
	var flat: PackedVector2Array = values[TYPE_VECTOR2]
	var points: PackedVector3Array = values[TYPE_VECTOR3]
	for t: Transform2D in values[TYPE_TRANSFORM2D]:
		show("t * array", t * flat)
		show("array * t", flat * t)
	for t: Transform3D in values[TYPE_TRANSFORM3D]:
		show("t * array", t * points)
		show("array * t", points * t)


## Numbers as text, whose last digit depends on how each system rounds.
func texts() -> void:
	for i in 200:
		var n := (i * 0.618033988749895 - 60) * pow(10, i % 23 - 4)
		for decimals in [-1, 0, 1, 3, 14, 20]:
			show("num", String.num(n, decimals))
		show("str", "%s %.3f %s" % [n, n, Vector2(n, -n)])
		show("tie", String.num(i / 8.0, 2) + " " + String.num(i / 16.0 + 1e14, 3))
