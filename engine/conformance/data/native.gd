extends RefCounted
## The values that JSON doesn't have, as JSON.from_native() writes them.

const Held = preload("held.gd")
const STEPS := [
	"values", "containers", "refused", "objects", "wrong_types", "wrong_sizes", "wrong_containers", "wrong_objects", "odd_arguments", "deep",
]


func there(value: Variant, whole := false) -> void:
	var json: Variant = JSON.from_native(value, whole)
	var text := JSON.stringify(json, "", false)
	var back: Variant = JSON.to_native(JSON.parse_string(text), whole)
	print(text, " ", type_string(typeof(back)), " ", var_to_str(back) if not back is Object else "object")


func values() -> void:
	for value: Variant in [
		null, true, 5, -9223372036854775807, 0.1, 1.0, INF, -INF, NAN, 1e100, "", "a:b", &"name", ^"a/b:c", ^"", Vector2(1.5, 0.1), Vector2i(1, 2), Rect2(1, 2, 3, 4), Rect2i(1, 2, 3, 4), Vector3(1, 2, 3), Vector3i(1, 2, 3),
		Transform2D(1.0, Vector2(2, 3)), Vector4(1, 2, 3, 4), Vector4i(1, 2, 3, 4), Plane(1, 2, 3, 4), Quaternion(0, 1, 0, 0), AABB(Vector3(1, 2, 3), Vector3(4, 5, 6)), Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9)),
		Transform3D(Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9)), Vector3(10, 11, 12)), Projection(Vector4(1, 2, 3, 4), Vector4(5, 6, 7, 8), Vector4(9, 10, 11, 12), Vector4(13, 14, 15, 16)), Color(0.1, 0.2, 0.3, 0.4),
		RID(), Callable(), Signal(), values, PackedByteArray([1, 255]), PackedInt32Array([1, -2]), PackedInt64Array([1 << 40]), PackedFloat32Array([0.1]), PackedFloat64Array([0.1]), PackedStringArray(["a", "é"]),
		PackedVector2Array([Vector2(1, 2), Vector2(3, 4)]), PackedVector3Array([Vector3(1, 2, 3)]), PackedColorArray([Color.RED]), PackedVector4Array([Vector4(1, 2, 3, 4)]), PackedVector2Array(),
	]:
		there(value)


func containers() -> void:
	var typed: Array[Vector2] = [Vector2(1, 2)]
	var pairs: Dictionary[StringName, int] = {&"a": 1}
	var half: Dictionary[int, Variant] = {1: "a"}
	for value: Variant in [[], [1, "a", [Vector2(1, 2)]], {}, {"a": 1, 2: [3]}, typed, pairs, half, [typed]]:
		there(value)


func refused() -> void:
	var nodes: Array[Node] = []
	var held: Array[Held] = []
	var pairs: Dictionary[Node, int] = {}
	for value: Variant in [RefCounted.new(), nodes, held, pairs, [1, Resource.new(), 2]]:
		there(value)


func objects() -> void:
	var held := Held.new()
	held.number = 7
	held.words.append("b")
	held.inner = Resource.new()
	held.hidden = 8
	var json: Variant = JSON.from_native(held, true)
	print(JSON.stringify(json, "", false))
	var back: Held = JSON.to_native(json, true)
	print(back.number, back.words, back.inner != null, back.hidden)
	var nodes: Array[Node] = []
	var many: Array[Held] = [held]
	var pairs: Dictionary[int, Held] = {1: held}
	for value: Variant in [nodes, many, pairs]:
		print(JSON.stringify(JSON.from_native(value, true), "", false))
		var again: Variant = JSON.to_native(JSON.from_native(value, true), true)
		print(again.size(), again.is_typed(), again.is_same_typed(value))
	print(JSON.to_native(json))


func wrong_types() -> void:
	for value: Variant in [
		1, 1.5, &"s:a", Vector2(1, 2), "", "a", "x:1", "i:", "i:12a", "i:-5", "f:", "f:1.5x", "f:-nan", "s:", "sn:", "np:", ":a", "i", PackedInt32Array([1]), {}, {"type": "x"}, {"type": "Nil"}, {"type": "bool"}, {"type": "int"}, {"type": "float", "args": []},
		{"type": "String"}, {"type": "StringName"}, {"type": "NodePath"}, {"type": "RID"}, {"type": "Object"}, {"type": 5}, {"type": null}, {"args": []}, {&"type": &"Vector2", &"args": [1, 2]}, ["a", "i:1", [1]],
	]:
		print(value, " -> ", var_to_str(JSON.to_native(value)))


func wrong_sizes() -> void:
	for type: String in [
		"Vector2", "Vector2i", "Rect2", "Rect2i", "Vector3", "Vector3i", "Transform2D", "Vector4", "Vector4i", "Plane", "Quaternion", "AABB", "Basis", "Transform3D", "Projection", "Color", "Dictionary", "Array",
		"PackedByteArray", "PackedInt32Array", "PackedInt64Array", "PackedFloat32Array", "PackedFloat64Array", "PackedStringArray", "PackedVector2Array", "PackedVector3Array", "PackedColorArray", "PackedVector4Array",
	]:
		print(type, JSON.to_native({"type": type}), JSON.to_native({"type": type, "args": [1]}), JSON.to_native({"type": type, "args": 5}), JSON.to_native({"type": type, "args": []}))


func wrong_containers() -> void:
	for value: Dictionary in [
		{"type": "Array", "elem_type": "int", "args": ["i:1", "s:a"]}, {"type": "Array", "elem_type": "Nothing", "args": []}, {"type": "Array", "elem_type": "Node", "args": []}, {"type": "Array", "elem_type": "Nil", "args": ["i:1"]},
		{"type": "Array", "elem_type": "Object", "args": []}, {"type": "Array", "elem_type": "res://held.gd", "args": []}, {"type": "Array", "elem_type": "res://none.gd", "args": []}, {"type": "Array", "elem_type": 5, "args": []},
		{"type": "Dictionary", "key_type": "int", "args": ["i:1", "s:a", "s:b", "s:c"]}, {"type": "Dictionary", "value_type": "int", "args": ["i:1", "i:2"]}, {"type": "Dictionary", "key_type": "x", "args": []},
		{"type": "Dictionary", "value_type": "x", "args": []}, {"type": "Dictionary", "args": ["x", "y"]}, {"type": "Dictionary", "args": ["i:1", "y", "i:1", "i:2"]},
	]:
		var found: Variant = JSON.to_native(value)
		print(value, " -> ", found, " ", type_string(typeof(found)))
		found = JSON.to_native(value, true)
		print(found, " ", found.is_typed() if found != null else null)


func wrong_objects() -> void:
	for value: Dictionary in [
		{"type": "Node"}, {"type": "Resource", "props": [1]}, {"type": "Resource", "props": []}, {"type": "Resource", "props": ["resource_name", "s:x"]}, {"type": "Resource", "props": ["nothing", "i:1"]},
		{"type": "Resource", "props": ["script", "s:res://none.gd"]}, {"type": "Resource", "props": ["script", "s:held.gd"]}, {"type": "Resource", "props": ["script", "i:1"]}, {"type": "Resource", "props": ["script", "s:res://held.gd", "number", "i:4"]},
		{"type": "CanvasItem", "props": []}, {"type": "Resource", "props": ["resource_name", "x"]}, {"type": "held", "props": []},
	]:
		print(JSON.to_native(value) != null)
		var found: Object = JSON.to_native(value, true)
		print(value, " -> ", found != null, " ", found.get("resource_name") if found else "", " ", found.get("number") if found else "")


func odd_arguments() -> void:
	for args: Array in [[1.9, -1.9], [true, false], [null, null], ["5", "x"], [3000000000, -3000000000], [1e20, NAN], [INF, -INF], [[1], {}], [&"7", ^"8"]]:
		for type: String in ["Vector2", "Vector2i", "PackedByteArray", "PackedInt32Array", "PackedInt64Array", "PackedFloat32Array", "PackedFloat64Array", "PackedStringArray", "PackedVector2Array"]:
			print(type, args, JSON.to_native({"type": type, "args": args}))


func deep() -> void:
	var list := []
	for i in 1030:
		list = [list]
	var json: Variant = JSON.from_native(list)
	var depth := 0
	var inner: Array = json
	while not inner.is_empty():
		inner = inner[0]
		depth += 1
	print(depth)
	inner = JSON.to_native(list)
	depth = 0
	while not inner.is_empty():
		inner = inner[0]
		depth += 1
	print(depth)
	while not list.is_empty():
		list = list[0]
