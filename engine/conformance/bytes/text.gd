extends Node
## What str_to_var reads, what type_convert makes of every type, and the other global
## functions about text and types.

const ByteItem = preload("res://item.gd")
const TEXTS: Array[String] = [
	"", " ", "null", "nil", "true", "false", "True", "inf", "-inf", "inf_neg", "nan", "5", "-5", "- 5", "--5", "+5", "5.", ".5", "5.5", "-5.5e2", "5e", "5e+",
	"5e-2x", "5e+-2", "1.2.3", "0x10", "99999999999999999999", "-9223372036854775808", "5 6", "5,", "1e400", "0.1", "\"a\"", "\"a", "\"a\\nb\\tc\\\\\\\"\\'\\q\"",
	"\"\\u00e9\\U01f600\"", "\"\\u00g\"", "\"\\ud83d\\ude00\"", "\"\\ud83d\"", "\"\\ude00\"", "\"\\ud83da\"", "\"\\ud83d\\n\"", "\"\\u0000\"", "\"\\Uffffff\"",
	"\"line\nline\"", "&\"name\"", "&name", "@\"name\"", "&\"", "#ff0000", "#ff0000 ", "#f00 ", "#ff00 ", "#12345 ", "# ", "[#ff0000]", "; comment\n5", "; comment",
	"[]", "[1, 2]", "[1 2]", "[1,, 2]", "[, 1]", "[1, 2,]", "[1", "[1, ]", "[[1], [2, [3]]]", "[a]", "{}", "{1: 2}", "{1: 2, }", "{1 2}", "{1: 2", "{1: }",
	"{\"a\": [1], &\"b\": {1: 2}}", "{1: 2, 1: 3}", "{, }", "{1: 2,, 3: 4}", "]", "}", "Vector2(1, 2)", "Vector2( 1 , 2 ) ", "Vector2(1)", "Vector2(1, 2, 3)", "Vector2",
	"Vector2(", "Vector2()", "Vector2(1,)", "Vector2(inf, nan)", "Vector2(-inf, inf_neg)", "Vector2(a, 1)", "Vector2(\"1\", 2)", "Vector2i(1.9, -2.9)",
	"Vector2i(3000000000, 1e10)", "Rect2(1, 2, 3, 4)", "Rect2i(1, 2, 3, 4)", "Vector3(1, 2, 3)", "Vector3i(1, 2, 3)", "Vector4(1, 2, 3, 4)",
	"Vector4i(1, 2, 3, 4)", "Transform2D(1, 2, 3, 4, 5, 6)", "Matrix32(1, 2, 3, 4, 5, 6)", "Plane(1, 2, 3, 4)", "Quaternion(1, 2, 3, 4)", "Quat(1, 2, 3, 4)",
	"AABB(1, 2, 3, 4, 5, 6)", "Rect3(1, 2, 3, 4, 5, 6)", "Basis(1, 2, 3, 4, 5, 6, 7, 8, 9)", "Matrix3(1, 2, 3, 4, 5, 6, 7, 8, 9)",
	"Transform3D(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)", "Transform(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)", "Transform3D(1, 2)",
	"Projection(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16)", "Color(1, 0.5, 0, 1)", "Color(1, 0, 0)", "NodePath(\"a/b:c\")", "NodePath()",
	"NodePath(\"a\"", "^\"a\"", "RID()", "RID(5)", "RID(\"5\")", "RID(5", "Signal()", "Signal(1)", "Callable()", "Callable(", "PackedByteArray()", "PackedByteArray(1, 2.9, 300, -1, inf)",
	"PackedByteArray(1,)", "PackedByteArray(\"AQID\")", "PackedByteArray(\"AQI=\")", "PackedByteArray(\"AQI\")", "PackedByteArray(\"\")", "PackedByteArray(\"AQID\", 1)",
	"PackedByteArray([1])", "PoolByteArray(1)", "ByteArray(1)", "PackedInt32Array(1, -2.5, 3000000000)", "PoolIntArray(1)", "IntArray(1)", "PackedInt64Array(1, 3000000000)",
	"PackedFloat32Array(0.1, 1)", "PoolRealArray(1)", "FloatArray(1)", "PackedFloat64Array(0.1, 1)", "PackedStringArray(\"a\", \"b\")", "PackedStringArray(\"a\", )",
	"PackedStringArray(, )", "PackedStringArray(1)", "PoolStringArray(\"a\")", "PackedStringArray()", "PackedVector2Array(1, 2, 3, 4)", "PackedVector2Array(1, 2, 3)", "PoolVector2Array(1, 2)",
	"PackedVector3Array(1, 2, 3)", "PackedVector4Array(1, 2, 3, 4)", "PackedColorArray(1, 2, 3, 4, 5)", "PoolColorArray(1, 2, 3, 4)", "Array[int]([1, 2])",
	"Array[int]([1, \"a\"])", "Array[float]([1])", "Array[Node]([null])", "Array[Nothing]([1])", "Array[Variant]([1])", "Array[Object]([null])", "Array[int](1)", "Array[int]",
	"Array[1]([1])", "Array([1])", "Array[int]([1]", "Array[Resource]([null])", "Array[Resource(\"res://item.gd\")]([null])", "Array[String]([&\"a\"])",
	"Dictionary[int, String]({1: \"a\"})", "Dictionary[int, String]({\"a\": 1})", "Dictionary[int]({})", "Dictionary[Variant, int]({\"a\": 1})", "Dictionary[Resource, int]({})",
	"Dictionary[int, Resource]({1: null})", "Dictionary[Resource(\"res://item.gd\"), Node]({})", "Dictionary({})", "Dictionary[int, String](1)", "Resource(\"res://nothing.tres\")",
	"Resource(\"uid://aaaa\")", "Resource(1)", "Resource()", "ExtResource(\"1\")", "Resource(\"res://a\", \"res://b\")", "Resource(\"uid://a\", \"uid://b\")",
	"Object(Nothing, )", "Object(CanvasItem,)", "Object(1)", "what", "what(1)", "$", "\u00e9", "_a", "Vector2 (1, 2)", "5;", "(", "=", ":", ".",
]
const ERRORS_OF: Array[int] = [0, 1, 7, 43, 48, 49, -1, 4294967296]

var ints: Array[int] = [1, 2]
var pairs: Dictionary[int, String] = {1: "a"}
var given: Array = [
	null, true, 5, -3, 4278190335, 2.7, -2.7, NAN, 1e30, "", "12", "1.5", "red", "#00ff00", "a/b:c", &"name", &"12", ^"a/b", Vector2(1.5, -2.5), Vector2i(1, 2), Rect2(1, 2, 3, 4),
	Rect2i(1, 2, 3, 4), Vector3(1.5, 2, 3), Vector3i(1, 2, 3), Transform2D(0.5, Vector2(3, 4)), Vector4(1, 2, 3, 4), Vector4i(1, 2, 3, 4), Plane(1, 2, 3, 4),
	Quaternion(0, 0, 0.6, 0.8), AABB(Vector3(1, 2, 3), Vector3(4, 5, 6)), Basis(Vector3.UP, 0.5), Transform3D(Basis(Vector3.UP, 0.5), Vector3(1, 2, 3)), Projection(Transform3D(Basis(Vector3.UP, 0.5), Vector3(1, 2, 3))),
	Color(0.1, 0.2, 0.3, 0.4), RID(), rid_from_int64(9), Callable(), Signal(), {}, {1: 2}, pairs, [], [1, 2.5, "3"], [Vector2(1, 2), Vector3(1, 2, 3)], ["red", 5, Color.BLUE], ints, PackedByteArray([1, 2]),
	PackedInt32Array([1, 2]), PackedInt64Array([1 << 40]), PackedFloat32Array([0.1]), PackedFloat64Array([0.1, 300]), PackedStringArray(["a", "1"]), PackedVector2Array([Vector2(1, 2)]),
	PackedVector3Array([Vector3(1, 2, 3)]), PackedColorArray([Color.RED]), PackedVector4Array([Vector4(1, 2, 3, 4)]),
]


func _ready() -> void:
	for s in TEXTS:
		var v: Variant = str_to_var(s)
		print(s.c_escape(), " -> ", typeof(v), " ", "class " + v.get_class() if v is Object else var_to_str(v))
	round_trips()
	made_objects()
	for v: Variant in given:
		for type in TYPE_MAX:
			var made: Variant = type_convert(v, type)
			print(typeof(v), " to ", type, " ", typeof(made), " ", "null" if type == TYPE_OBJECT else var_to_str(made))
	for type: int in [TYPE_MAX, TYPE_MAX + 1, -1]:
		print(type_convert("same", type))
	print(type_convert(self, TYPE_BOOL), type_convert(self, TYPE_INT) != 0, type_convert(self, TYPE_RID), type_convert(self, TYPE_OBJECT) == self)
	for code in ERRORS_OF:
		print(code, " ", error_string(code))
	for code in 49:
		print(error_string(code))
	rich()
	printed()
	chances()
	found()
	get_tree().quit()


func round_trips() -> void:
	for v: Variant in given:
		print(str_to_var(var_to_str(v)) == v, " ", var_to_str(str_to_var(var_to_str(v))) == var_to_str(v))


func made_objects() -> void:
	var made: Variant = str_to_var("Object(Resource, \"resource_name\": \"made\", \"nothing\": 1)")
	print(made.get_class(), " ", made.resource_name)
	made = str_to_var("Object(Resource,\"script\":Resource(\"res://item.gd\"),\"label\":\"told\",\"hidden\":8)")
	print(made is ByteItem, " ", made.label, " ", made.hidden)
	made = str_to_var("Resource(\"res://item.gd\")")
	print(made == load("res://item.gd"))
	for s: String in ["Object(Resource)", "Object(Resource, 1)", "Object(Resource, \"a\" 1)", "Object(Resource, \"a\": 1", "Object(Resource, \"a\": 1 \"b\": 2)", "Object(Resource,)"]:
		made = str_to_var(s)
		print(s, " ", made != null)


func printed() -> void:
	print_verbose("not shown")
	printt("a", 1, null, [2.0, &"b"])
	printt()
	prints("a", 1, null, ^"c", {})
	prints()
	printraw("no", " end", 5)
	printraw("\n")
	printerr("told ", 1, " ", ["x"])
	push_error("wrong ", 2)
	push_warning("odd ", 3.0)


func chances() -> void:
	for n: int in [0, 5, -7, 1 << 40]:
		seed(n)
		print(randi(), " ", randf(), " ", randi_range(-5, 5), " ", randi_range(9, 2), " ", randi_range(3, 3), " ", randf_range(-1.5, 2), " ", randf_range(4, 1))
		print(randi_range(-3000000000, 3000000000), " ", randi(), " ", randfn(0, 1), " ", randfn(5, 0.1), " ", randfn(-1, -2), " ", randf())
		print(rand_from_seed(n), " ", randi())
	randomize()
	var a := randi()
	randomize()
	print(a == randi() and a == randi())


func found() -> void:
	var held := Resource.new()
	var id := held.get_instance_id()
	var weak: WeakRef = weakref(held)
	print(instance_from_id(id) == held, " ", is_instance_id_valid(id), " ", weak.get_ref() == held)
	held = null
	print(instance_from_id(id), " ", is_instance_id_valid(id), " ", weak.get_ref())
	for wrong: int in [0, 1, 1 << 40]:
		print(instance_from_id(wrong), " ", is_instance_id_valid(wrong))
	print(instance_from_id(get_instance_id()) == self, " ", weakref(self).get_ref() == self)
	print(weakref(null), " ", weakref(5))


func rich() -> void:
	for s: String in [
		"plain", "[b]bold[/b] [i]i[/i] [u]u[/u] [s]s[/s] [code]c[/code]", "[indent]a[/indent][center]b[/center][right]c[/right]", "[url]a[/url] [url=b]c[/url][/url]",
		"[color=red]a[/color][bgcolor=pink]b[/bgcolor][fgcolor=gray]c[/fgcolor]", "[color=#102030]a[bgcolor=tomato]b[fgcolor=#fff]c[fgcolor=nothing]d", "[what]a[b", "[[b]]", "[color]a", "a[", "]", "[]",
		"[color=black][color=green][color=lime][color=yellow][color=blue][color=magenta][color=purple][color=cyan][color=white][color=orange]",
		"[bgcolor=black][bgcolor=red][bgcolor=green][bgcolor=orange][fgcolor=black][fgcolor=purple]", "",
	]:
		print_rich(s, 1, &"b")
	print_rich()
