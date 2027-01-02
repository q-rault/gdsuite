extends Node
## Every type of value as bytes and back, then what wrong bytes give.

const ByteItem = preload("res://item.gd")

signal told

var typed_ints: Array[int] = [3, 1]
var typed_nodes: Array[Node] = [null]
var typed_items: Array[ByteItem] = [null]
var typed_pairs: Dictionary[int, String] = {2: "b", 1: "a"}
var typed_keys: Dictionary[StringName, Variant] = {&"z": 1}
var typed_values: Dictionary[Variant, Node] = {"n": null}
var values: Array = [
	null, true, false, 0, 5, -5, 2147483647, 2147483648, -2147483648, -2147483649, 9223372036854775807, 0.0, 0.5, 0.1, INF, -INF, NAN,
	1e300, "", "a", "abcd", "h\u00e9llo \U01f600", &"", &"name", ^"", ^"a/b:c:d", ^"/root/x", ^":p", Vector2(1, -2.5), Vector2i(1, -2),
	Rect2(1, 2, 3, 4), Rect2i(1, 2, 3, 4), Vector3(1, 2, 3), Vector3i(1, 2, 3), Transform2D(1, Vector2(2, 3)), Vector4(1, 2, 3, 4),
	Vector4i(1, 2, 3, 4), Plane(1, 2, 3, 4), Quaternion(1, 2, 3, 4), AABB(Vector3(1, 2, 3), Vector3(4, 5, 6)),
	Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9)), Transform3D(Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9)), Vector3.ONE),
	Projection(Vector4(1, 2, 3, 4), Vector4(5, 6, 7, 8), Vector4(9, 10, 11, 12), Vector4(13, 14, 15, 16)), Color(0.1, 2, -3, 0.5), RID(),
	rid_from_int64(77), rid_from_int64(-1), Callable(), print, Signal(), {}, {1: 2, "a": [null]}, [], [1, "a", [2.5, {}]], PackedByteArray(),
	PackedByteArray([1, 2, 3, 4, 5]), PackedInt32Array([1, -2]), PackedInt64Array([1, -2]), PackedFloat32Array([0.1]), PackedFloat64Array([0.1]),
	PackedStringArray(["", "a", "abc", "abcd"]), PackedVector2Array([Vector2(1, 2)]), PackedVector3Array([Vector3(1, 2, 3), Vector3.ZERO]),
	PackedColorArray([Color.RED]), PackedVector4Array([Vector4(1, 2, 3, 4)]), typed_ints, typed_nodes, typed_items, typed_pairs, typed_keys, typed_values,
]


func _ready() -> void:
	for v: Variant in values:
		for whole: bool in [false, true]:
			var bytes := var_to_bytes_with_objects(v) if whole else var_to_bytes(v)
			print(typeof(v), " ", bytes.hex_encode())
			var back: Variant = bytes_to_var_with_objects(bytes) if whole else bytes_to_var(bytes)
			print(var_to_str(back), " ", back == v if v is float else typeof(back), " ", types(back))
			print(bytes.decode_var_size(0, whole))
	objects()
	doubles()
	wrong_bytes()
	made_up()
	deep()
	rids()


func types(v: Variant) -> String:
	if v is Array:
		return "%s %s %s" % [v.get_typed_builtin(), v.get_typed_class_name(), v.get_typed_script() != null]
	if v is Dictionary:
		return "%s %s %s %s" % [
			v.get_typed_key_builtin(), v.get_typed_key_class_name(), v.get_typed_value_builtin(), v.get_typed_value_class_name(),
		]
	return ""


func objects() -> void:
	var back: Variant = bytes_to_var(var_to_bytes(self))
	print(back.get_class(), " ", back.object_id == get_instance_id(), " ", is_instance_valid(back))
	var twice: Variant = bytes_to_var(var_to_bytes(back))
	print(twice.object_id == get_instance_id())
	var s: Signal = bytes_to_var(var_to_bytes(told))
	print(s == told, " ", s.get_name(), " ", s.get_object() == self)
	var item := ByteItem.new()
	item.label = "changed"
	item.hidden = 9
	item.resource_name = "named"
	item.set_meta("more", [1])
	var bytes := var_to_bytes_with_objects(item)
	print(bytes.hex_encode())
	print(bytes_to_var(bytes))
	var copy: ByteItem = bytes_to_var_with_objects(bytes)
	print(copy.label, copy.list, copy.place, copy.hidden, copy.resource_name, copy.get_meta("more"), copy.get_script() == item.get_script())
	typed_items[0] = item
	var items: Array = bytes_to_var_with_objects(var_to_bytes_with_objects(typed_items))
	print(types(items), " ", items[0].label)
	items = bytes_to_var(var_to_bytes(typed_items))
	print(types(items), " ", items[0].get_class())
	var plain := Resource.new()
	plain.resource_name = "plain"
	copy = null
	var other: Resource = bytes_to_var_with_objects(var_to_bytes_with_objects(plain))
	print(other.resource_name, " ", other.get_script())
	var freed := Node.new()
	freed.free()
	print(var_to_bytes([freed]).hex_encode())
	print(var_to_bytes_with_objects([1, get_tree()]))
	var inside := GDScript.new()
	inside.source_code = "extends RefCounted\n"
	inside.reload()
	print(var_to_bytes_with_objects(inside.new()))


## Numbers of a Godot built with double precision.
func doubles() -> void:
	for type: int in [
		TYPE_FLOAT, TYPE_VECTOR2, TYPE_RECT2, TYPE_VECTOR3, TYPE_TRANSFORM2D, TYPE_VECTOR4, TYPE_PLANE, TYPE_QUATERNION, TYPE_AABB, TYPE_BASIS,
		TYPE_TRANSFORM3D, TYPE_PROJECTION, TYPE_COLOR, TYPE_VECTOR2I, TYPE_PACKED_VECTOR2_ARRAY, TYPE_PACKED_VECTOR3_ARRAY,
		TYPE_PACKED_VECTOR4_ARRAY, TYPE_PACKED_COLOR_ARRAY, TYPE_BOOL, TYPE_STRING,
	]:
		var bytes := PackedByteArray()
		bytes.resize(200)
		bytes.encode_u32(0, type | 1 << 16)
		var from := 4
		if type >= TYPE_PACKED_BYTE_ARRAY:
			bytes.encode_u32(4, 2)
			from = 8
		if type != TYPE_STRING:
			for i in 16:
				bytes.encode_double(from + i * 8, i + 0.1)
		print(type, " ", var_to_str(bytes_to_var(bytes)), " ", bytes.decode_var_size(0))


func wrong_bytes() -> void:
	for v: Variant in [
		true, 5, 1 << 40, 0.5, 0.1, "abc", ^"a:b", Vector2(1, 2), Vector2i(1, 2), Rect2(), Transform2D(), Vector3(), Basis(), Transform3D(), Projection(),
		Color(), RID(), Signal(), {1: 2}, [1, "a"], PackedByteArray([1, 2, 3]), PackedInt32Array([1]), PackedInt64Array([1]),
		PackedFloat32Array([1]), PackedFloat64Array([1]), PackedStringArray(["a"]), PackedVector2Array([Vector2()]), PackedVector3Array([Vector3()]),
		PackedColorArray([Color()]), PackedVector4Array([Vector4()]), typed_ints, typed_pairs, self,
	]:
		var bytes := var_to_bytes(v)
		for size in range(0, bytes.size(), 3):
			print(typeof(v), " cut ", size, " ", bytes_to_var(bytes.slice(0, size)))
		for count: int in [-1, 2147483647, 1 << 29, 7]:
			if bytes.size() < 8 or v is Signal or v is Object or typeof(v) in [TYPE_RID, TYPE_NODE_PATH]:
				continue
			bytes.encode_s32(4, count)
			print(typeof(v), " count ", count, " ", var_to_str(bytes_to_var(bytes)))


func made_up() -> void:
	for hex: String in [
		"", "00", "ff000000", "27000000", "28000000", "0000000001", "0100000002000000", "0400000002000000ff410000", "0400000003000000c3a90000",
		"0400000003000000c3a90000ffff", "04000000040000006100620063", "0400000003000000efbbbf00", "160000000100000061000000", "16000000010000800000000001000000",
		"1600000000000080000000000200000001000000610000ff", "1600000000000080", "18000000", "18000000000000000000000000000000",
		"1800000008000000", "18000000080000005265736f75726365", "19000000", "1c0001002700000000000000", "1c000100ffffffff00000000", "1c0001001800000000000000",
		"1c00010000000000010000000000000000", "1c000200040000004e6f646500000000", "1c0003000800000072657320612e676400000000",
		"1c0001000200000001000000040000000100000061000000", "1b000100020000000100000000000000", "1c000000010000001c00000001000000ff000000",
		"1b00000001000000ff000000", "17000000ffffffffffffffff", "220000000200000001000000", "2200000001000000ffffffff",
	]:
		var bytes := hex.hex_decode()
		for whole: bool in [false, true]:
			var back: Variant = bytes_to_var_with_objects(bytes) if whole else bytes_to_var(bytes)
			print(hex, " ", var_to_str(back), " ", types(back), " ", bytes.decode_var_size(0, whole))
	for class_wanted: String in ["Nothing", "Object", "CanvasItem", "RefCounted"]:
		var bytes := PackedByteArray([TYPE_OBJECT, 0, 0, 0])
		bytes.append_array(var_to_bytes(class_wanted).slice(4))
		bytes.append_array([1, 0, 0, 0])
		bytes.append_array(var_to_bytes("script").slice(4))
		for script: Variant in [null, 5, "res://nothing.gd", "res://item.gd" if class_wanted == "Nothing" else "", "res://world.tscn"]:
			# Godot never frees an object whose script is wrong.
			if class_wanted == "Object" and script != null:
				continue
			var made: Variant = bytes_to_var_with_objects(bytes + var_to_bytes(script))
			print(class_wanted, " ", script, " ", made.get_class() if made else "none")
			if made is Object and not made is RefCounted:
				made.free()


func deep() -> void:
	var inner := []
	var levels := [inner]
	for i in 99:
		levels.append([levels.back()])
	for i: int in [98, 99]:
		var bytes := var_to_bytes(levels[i])
		print(i, " ", bytes.size(), " ", bytes_to_var(bytes) == levels[i])
	var bytes := var_to_bytes([])
	for i in 101:
		bytes = PackedByteArray([TYPE_ARRAY, 0, 0, 0, 1, 0, 0, 0]) + bytes
	print(bytes_to_var(bytes))
	inner.append(levels[2])
	print(var_to_bytes(inner))
	inner.clear()


func rids() -> void:
	var first := rid_allocate_id()
	print(rid_allocate_id() > first)
	var a := rid_from_int64(5)
	var b := rid_from_int64(7)
	print(a, b, rid_from_int64(0), rid_from_int64(-1), a.get_id(), b.is_valid(), RID().is_valid(), RID().get_id(), rid_from_int64(-1).get_id())
	print(a == b, a == rid_from_int64(5), a < b, a > b, a <= b, RID() < a, rid_from_int64(0) == RID(), a != b)
	print(hash(a), " ", {a: 1, b: 2}[rid_from_int64(7)], " ", [b, a, RID()].has(a), " ", not a, not RID(), " ", typeof(a))
	var all := [b, a, RID()]
	all.sort()
	print(all, " ", str_to_var("RID(12)"), " ", str_to_var("RID()"), " ", var_to_str(a), " ", RID(a) == a)
