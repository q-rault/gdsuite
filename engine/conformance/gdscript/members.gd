@tool
extends Node
## The lists of members of the classes the engine has, and those of scripts.

const LIMIT = 4
const NAMES: Array[String] = ["a", "b"]
const VALUES = {a = 1}
enum { FIRST, SECOND = 7 }
enum Kind { PLAIN, WITH_2_WORDS = 3, HTTPRequest, x1y }

signal plain
signal typed(a: int, b, c: Node, d: Array[Kind], e: Kind)

static var shared := 3
static var untyped_shared

@export_category("Numbers & <more>")
@export_group("Group", "group_")
@export var group_a := 1
@export_subgroup("Subgroup")
@export_range(0, 10) var ranged: int = 3
@export_range(0.5, 10, 0.25, "or_greater", "suffix:m") var ranged_float := 3.0
@export_range(0, LIMIT * 2, 1) var computed = 2
@export_group("")
@export_exp_easing("attenuation", "positive_only") var easing: float
@export_flags("Fire", "Water:4") var flags: int
@export_flags_avoidance var avoidance: int
@export_enum("A", "B:5") var choice: int
@export_enum("A", "B") var choice_name: StringName
@export_enum("A", "B") var choices: PackedStringArray
@export_file("*.png", "*.jpg") var file: String
@export_file_path("*.png") var file_path: String
@export_global_file("*.txt") var files: Array[String]
@export_dir var dir: String
@export_multiline var lines: String
@export_multiline("monospace", "no_wrap") var wide_lines: String
@export_multiline var lines_by_key: Dictionary[String, String]
@export_multiline var dictionary_lines: Dictionary
@export_placeholder("a, b") var placeholder: String
@export_color_no_alpha var colors: PackedColorArray
@export_node_path("Node2D", "Node3D") var node_path: NodePath
@export_storage var stored: Array[int]
@export_storage var stored_kind: Kind
@export_custom(PROPERTY_HINT_LINK, "suffix:px") var linked: Vector2
@export_custom(PROPERTY_HINT_NONE, "", PROPERTY_USAGE_EDITOR | PROPERTY_USAGE_READ_ONLY) var kind_custom: Kind
@export_tool_button("Press", "Node") var button = plain.emit
@export var kind: Kind
@export var kinds: Array[Kind]
@export var node: Node2D
@export var nodes: Array[Part]
@export var resource: Resource
@export var custom_resource: CustomResource
@export var packed := PackedInt32Array()
@export var any: Variant
@export var any_number: Variant = 3
@export var dictionary: Dictionary
@export var counts: Dictionary[String, int]
@export var by_kind: Dictionary[Kind, Resource]
@export var half_typed: Dictionary[Variant, int]
@export var other_half: Dictionary[int, Variant]

var accessed: int:
	set(value):
		accessed = value
	get:
		return accessed
var untyped_accessed = 1:
	set(value):
		untyped_accessed = value
var named: int: set = set_named, get = get_named
var inferred := Vector2(1, 2)
var inner: Inner
var inner_resource: CustomResource
var inner_class := Inner
var native_class := Node
var kind_dictionary := Kind
var callable: Callable
var inner_kind: Inner.Mood

class Inner extends RefCounted:
	enum Mood { GOOD, BAD }
	const DEPTH = 2
	var own := 1
	func only() -> Inner: return self

class Derived extends Inner:
	@export_group("Group")
	@export var more: Mood
	func only() -> Inner: return null
	static func make() -> Derived: return null

class CustomResource extends Resource:
	@export var text := "text"

class Part extends Node2D:
	pass

class Dynamic extends Node2D:
	@export var before := 1
	var secret := 2
	func _get_property_list() -> Array[Dictionary]:
		return [
			{name = "dynamic", type = TYPE_INT},
			{"name": "full", "type": TYPE_OBJECT, "hint": PROPERTY_HINT_RESOURCE_TYPE, "hint_string": "Image",
					"usage": PROPERTY_USAGE_STORAGE, "class_name": &"Image"},
			{name = "Dynamic group", type = TYPE_NIL, usage = PROPERTY_USAGE_GROUP, hint_string = "dynamic_"},
		]
	func _validate_property(property: Dictionary) -> void:
		if property.name in ["secret", "position", "dynamic"]:
			property.usage |= PROPERTY_USAGE_READ_ONLY
			property.hint_string = "changed"

class MoreDynamic extends Dynamic:
	var last: float
	func _get_property_list() -> Array[Dictionary]:
		return [{name = "more_dynamic", type = TYPE_BOOL}]


func set_named(value: int) -> void: named = value
func get_named() -> int: return named
func defaults(a = 1, b := 2.5, c: float = 3, d = "text", e := &"name", f = null, g = LIMIT, h = FIRST) -> void:
	prints(a, b, c, d, e, f, g, h)
func more_defaults(a = Vector2(1, -2), b = Color.RED, c = NAMES, d = [1], e = {}, f = -1, g = Kind.PLAIN,
		h = Vector2i.ONE, i = LIMIT + 1, j = PI, k = ^"a/b:c", l = not true) -> void:
	prints(a, b, c, d, e, f, g, h, i, j, k, l)
func folded(a = NAMES[0], b = Vector2(3, 4).x, c = Vector2(3, 4).length(), d = absf(-2.5), e = str(1), f = len("abc"),
		g = typeof(1), h = Color("red"), i = 1 if LIMIT else 2, j = LIMIT as float, k = LIMIT is int, l = a, m = Kind,
		o = Node, p = Inner.DEPTH, q = Inner.Mood.BAD, r = NAMES + NAMES, s = PackedInt32Array(),
		t = Array(), u = Node.PROCESS_MODE_ALWAYS, v = OK) -> void:
	prints(a, b, c, d, e, f, g, h, i, j, k, l, m, o, p, q, r, s, t, u, v)
func folded_too(a = TYPE_INT, b = Vector2.AXIS_X, c = Kind.size(), d = KEY_A | KEY_B, e = "a" + "b", f = "%d" % 3,
		g = shared, h = [LIMIT][0], i = Color.RED.r, j = NAMES.size(), k: float = LIMIT, l: Vector2 = Vector2i(1, 2),
		m: Array[int] = [], n: PackedStringArray = ["a"], o = -LIMIT, p = 1 in NAMES, q = {a = 1}.a, r = NAN) -> void:
	prints(a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r)
func folded_last(a = self.LIMIT, b = VALUES.a, c = VALUES.missing, d = NAMES == null, e = NAMES as Array,
		f = not NAMES, g = inner.DEPTH, h = [1][0], i = {a = 1}.a, j = VALUES["a"] + 1, k = null == null,
		l = self.Kind, m = "a".length(), n = NAMES if true else [], o = Vector2(VALUES.a, 1)) -> void:
	prints(a, b, c, d, e, f, g, h, i, j, k, l, m, n, o)
func types(_a: Kind, _b: Array[Kind], _c: Dictionary[int, Node], _d: Inner, _e: Callable, _f: Variant.Type) -> Inner.Mood:
	return Inner.Mood.BAD
func rest(_a: int, ..._others: Array) -> void: pass
func waits() -> int:
	await plain
	return 1
static func _static_init(): untyped_shared = "set"
static func create() -> Part: return null


func show(title: String, members: Array[Dictionary]) -> void:
	print("--- ", title, " ", members.size())
	for member in members:
		print(member)


func show_all(title: String, object: Object) -> void:
	show(title + " properties", object.get_property_list())
	show(title + " methods", object.get_method_list())
	show(title + " signals", object.get_signal_list())


func hashes() -> void:
	print([].hash(), " ", [1, "a", &"a", 2.5, null, true].hash(), " ", {}.hash(), " ", {1: [2], "b": {}}.hash())
	print(hash(1), " ", hash(-1), " ", hash(0.0), " ", hash(-0.0), " ", hash(NAN), " ", hash(1.5), " ", hash("é"))
	print("text".hash(), " ", hash(^""), " ", hash(^"a/b"), " ", hash(^"/a/b:c:d"), " ", hash(^"..:x"))
	for value: Variant in [Vector2(1, 2), Vector2i(1, -2), Vector3(1, 2, 3), Vector3i(1, 2, 3), Rect2(1, 2, 3, 4),
			Rect2i(1, 2, 3, 4), Vector4(1, 2, 3, 4), Vector4i(1, 2, 3, 4), Plane(1, 0, 0, 2), Quaternion(0, 0, 0, 1),
			AABB(Vector3(1, 2, 3), Vector3.ONE), Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9)),
			Transform2D(1.0, Vector2(2, 3)), Transform3D(Basis.IDENTITY, Vector3(1, 2, 3)), Projection.IDENTITY,
			Color(0.1, 0.2, 0.3), RID(), PackedByteArray(), PackedByteArray([1, 2, 3, 4, 5]),
			PackedByteArray([1, 2, 3, 4, 5, 6, 255]), PackedInt32Array([1, -2]), PackedInt64Array([1, -2]),
			PackedFloat32Array(), PackedFloat32Array([0.1]), PackedFloat64Array(), PackedFloat64Array([0.1]),
			PackedStringArray(), PackedStringArray(["a", "b"]), PackedVector2Array([Vector2.ONE]),
			PackedVector3Array([Vector3.ONE]), PackedVector4Array([Vector4.ONE]), PackedColorArray([Color.RED])]:
		print(type_string(typeof(value)), " ", hash(value))


func test() -> void:
	hashes()
	print(var_to_str(native_class), var_to_str([native_class]))
	for object: Object in [RefCounted.new(), Resource.new(), AStar3D.new(), PacketPeerUDP.new(), weakref(self),
			Engine.get_main_loop(), Engine.get_main_loop().create_timer(1)]:
		show_all(object.get_class(), object)
	for object: Object in [Object.new(), Node.new(), Node2D.new(), Node3D.new(), AudioStreamPlayer2D.new()]:
		show_all(object.get_class(), object)
		object.free()
	set_meta("number", 1)
	set_meta("script", Inner)
	set_meta("resource", Resource.new())
	show_all("self", self)
	for object: Object in [Derived.new(), CustomResource.new()]:
		show_all("inner", object)
	for object: Node in [Dynamic.new(), MoreDynamic.new()]:
		show("dynamic", object.get_property_list())
		object.free()
	var own: GDScript = get_script()
	for script: GDScript in [own, Inner, Derived, MoreDynamic]:
		show_all("script", script)
		show("script properties", script.get_script_property_list())
		show("script methods", script.get_script_method_list())
		show("script signals", script.get_script_signal_list())
	var constants := own.get_script_constant_map()
	for constant: StringName in constants:
		print(constant, " ", constants[constant] if constants[constant] is not Object else "script")
	for script: GDScript in [Inner, Derived]:
		print(script.get_script_constant_map())
	queue_free()
