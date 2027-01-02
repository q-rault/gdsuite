extends Node
## Calls every method of Array, Dictionary and the packed arrays with ordinary and odd
## values, and shows what each one gives and leaves in the container.

const V = TYPE_NIL
const I = TYPE_INT
const B = TYPE_BOOL
const A = TYPE_ARRAY
const D = TYPE_DICTIONARY
const C = TYPE_CALLABLE
## A callable that compares two values.
const C2 = TYPE_MAX

enum Side { LEFT, RIGHT = 5 }

const PLACES: Array[int] = [0, 1, -1, 2, 3, -2, 7, -9, 4294967297]
const COUNTS: Array[int] = [0, 1, 2, 5, -1, 3]
const MODES: Array[int] = [0, 1, 2]

var typed_ints: Array[int] = [3, 1, 2, 1]
var typed_floats: Array[float] = [0.5, -0.0, NAN, 2]
var typed_names: Array[StringName] = [&"b", &"b"]
var typed_nodes: Array[Node] = [null, null]
var typed_scripts: Array[Shape] = [null]
var typed_sides: Array[Side] = []
var typed_arrays: Array[Array] = [[2], [1, 2], []]

var arrays: Array[Array] = [
	[], [1, 2, 3, 2, 1], ["b", &"a", "a", "c"], [1, 1.0, true, "1", null], [NAN, 1.0, NAN], [0.0, -0.0, 0],
	[[2, 1], [1], [1, 1], []], [{1: 2}, {1: 2.0}, {}], [Vector2(1, 2), Vector2(0, 5), Vector2i(1, 2)], [5, -3, 2.5, 9, 0, 7, -3, 1e300, 4],
	[Color.RED, Color.BLUE], [false, true, false], [^"a/b", ^"a", "a"], [PackedInt32Array([2]), PackedInt32Array([1, 5])], [null, null],
	range(20, 0, -1), typed_ints, typed_floats, typed_names, typed_nodes, typed_scripts, typed_sides, typed_arrays,
]
var packed: Array = [
	PackedByteArray(), PackedByteArray([3, 1, 255, 1]), PackedInt32Array([5, -5, 5, 0]), PackedInt64Array([1 << 40, -1, 7]),
	PackedFloat32Array([0.1, NAN, -0.0, 0.0, 3]), PackedFloat64Array([0.1, NAN, 2, INF]), PackedStringArray(["b", "", "a", "B", "a"]),
	PackedVector2Array([Vector2(1, 2), Vector2(0, 9), Vector2(1, 2)]), PackedVector3Array([Vector3.UP, Vector3.ONE, Vector3.ZERO]),
	PackedColorArray([Color.RED, Color.BLUE, Color(1, 0, 0, 0.5)]), PackedVector4Array([Vector4.ONE, Vector4.ZERO]), PackedStringArray(),
]
var typed_pairs: Dictionary[int, String] = {2: "b", 1: "a"}
var typed_keys: Dictionary[StringName, Variant] = {&"z": 1}
var typed_values: Dictionary[Variant, Node] = {"n": null}
var typed_shapes: Dictionary[Shape, Side] = {}
var dictionaries: Array[Dictionary] = [
	{}, {3: "c", 1: "a", 2: "b"}, {"b": 1, &"a": 2.0, "c": null}, {1: 1, 1.0: 2, true: 3, "1": 4}, {[1, 2]: "list", {1: 2}: "map", null: 0},
	{NAN: 1, 0.0: 2, Vector2(1, 2): 3}, {Color.RED: 1, Color.BLUE: 2}, typed_pairs, typed_keys, typed_values, typed_shapes,
]
var elements := [
	1, 2, 1.0, "a", &"a", null, NAN, true, [1], {1: 2}, Vector2(1, 2), Color.RED, ^"a", 0.0, -0.0, "b", 3, PackedInt32Array([1, 5]), 255, -1, 2.5,
	"", &"b", Vector3.ONE, Vector4.ONE, [1, 2], 1 << 40, 0.1, INF, Color.BLUE, Vector2i(1, 2), Side.RIGHT, 300, "1",
]
var callables: Array[Callable] = [
	func(a: Variant) -> bool: return typeof(a) == TYPE_INT,
	func(_a: Variant) -> bool: return false,
	func(a: Variant) -> Array: return [a],
	Callable(),
	func() -> void: pass,
	func(a: Variant) -> Variant: return a,
	type_string,
	var_to_str,
	func(_a: Object) -> int: return 1,
]
var comparisons: Array[Callable] = [
	func(a: Variant, b: Variant) -> bool: return str(a) < str(b),
	func(a: Variant, b: Variant) -> bool: return str(a) > str(b),
	func(_a: Variant, _b: Variant) -> Variant: return null,
	Callable(),
	func(a: Variant) -> Variant: return a,
	func(a: Variant, b: Variant) -> Variant: return [a, b],
	func(a: Variant, b: Variant) -> bool: return hash(a) < hash(b),
]

## The types of the arguments of each method, and how many it needs.
var array_methods := {
	"size": [0], "is_empty": [0], "clear": [0], "hash": [0], "assign": [1, A], "get": [1, I], "set": [2, I, V], "push_back": [1, V],
	"push_front": [1, V], "append": [1, V], "append_array": [1, A], "resize": [1, I], "insert": [2, I, V], "remove_at": [1, I], "fill": [1, V],
	"erase": [1, V], "front": [0], "back": [0], "pick_random": [0], "find": [1, V, I], "find_custom": [1, C, I], "rfind": [1, V, I],
	"rfind_custom": [1, C, I], "count": [1, V], "has": [1, V], "pop_back": [0], "pop_front": [0], "pop_at": [1, I], "sort": [0],
	"sort_custom": [1, C2], "shuffle": [0], "bsearch": [1, V, B], "bsearch_custom": [2, V, C2, B], "reverse": [0], "duplicate": [0, B],
	"duplicate_deep": [0, TYPE_RID], "slice": [1, I, I, I, B], "filter": [1, C], "map": [1, C], "reduce": [1, C2, V], "any": [1, C], "all": [1, C],
	"max": [0], "min": [0], "is_typed": [0], "is_same_typed": [1, A], "get_typed_builtin": [0], "get_typed_class_name": [0],
	"get_typed_script": [0], "is_read_only": [0], "make_read_only": [0],
}
var packed_methods := {
	"size": [0], "is_empty": [0], "clear": [0], "get": [1, I], "set": [2, I, V], "push_back": [1, V], "append": [1, V], "append_array": [1, A],
	"resize": [1, I], "insert": [2, I, V], "remove_at": [1, I], "fill": [1, V], "erase": [1, V], "find": [1, V, I], "rfind": [1, V, I],
	"count": [1, V], "has": [1, V], "sort": [0], "bsearch": [1, V, B], "reverse": [0], "duplicate": [0], "slice": [1, I, I],
}
var dictionary_methods := {
	"size": [0], "is_empty": [0], "clear": [0], "assign": [1, D], "sort": [0], "merge": [1, D, B], "merged": [1, D, B], "has": [1, V],
	"has_all": [1, A], "find_key": [1, V], "erase": [1, V], "hash": [0], "keys": [0], "values": [0], "duplicate": [0, B],
	"duplicate_deep": [0, TYPE_RID], "get": [1, V, V], "get_or_add": [1, V, V], "set": [2, V, V], "is_typed": [0], "is_typed_key": [0],
	"is_typed_value": [0], "is_same_typed": [1, D], "is_same_typed_key": [1, D], "is_same_typed_value": [1, D],
	"get_typed_key_builtin": [0], "get_typed_value_builtin": [0], "get_typed_key_class_name": [0], "get_typed_value_class_name": [0],
	"get_typed_key_script": [0], "get_typed_value_script": [0], "is_read_only": [0], "make_read_only": [0], "recursive_equal": [2, D, I],
}

var lines: PackedStringArray = []


class Shape:
	var sides := 3


func _ready() -> void:
	seed(7)
	try_all(arrays, array_methods)
	try_all(packed, packed_methods)
	try_all(dictionaries, dictionary_methods)
	print("\n".join(lines))
	get_tree().quit()


func try_all(containers: Array, methods: Dictionary) -> void:
	for method: String in methods:
		for at in containers.size():
			for locked in ([false, true] if containers[at] is Array or containers[at] is Dictionary else [false]):
				for count in range(methods[method][0], methods[method].size()):
					var turns := 1 if count == 0 else 5 if count == 1 else 3
					for turn in (1 if locked else turns):
						try(containers[at].duplicate(), at, method, count, turn, locked)


func try(container: Variant, at: int, method: String, count: int, turn: int, locked: bool) -> void:
	var types: Array = array_methods.get(method, [0])
	if container is Dictionary:
		types = dictionary_methods[method]
	elif not container is Array:
		types = packed_methods[method]
	var arguments := []
	for i in count:
		var choice: Array
		match types[i + 1]:
			V: choice = elements
			I: choice = COUNTS if method == "resize" else PLACES
			B: choice = [true, false]
			C: choice = callables
			C2: choice = comparisons
			D: choice = dictionaries
			TYPE_RID: choice = MODES
			A: choice = arrays if not container is Dictionary else [[], [1, "a"], ["a", "b"], [1, 2], [NAN], [null, [1, 2]], [&"z"], [2.0]]
		var value: Variant = choice[(at * (i + 1) * 3 + turn * (i * 2 + 1)) % choice.size()]
		arguments.append(value)
	if locked:
		container.make_read_only()
	var title := "%s %d %s %d.%d%s" % [type_string(typeof(container)), at, method, count, turn, " locked" if locked else ""]
	if not (C in types or C2 in types):
		title += " " + str(arguments).c_escape()
	var result: Variant = Callable.create(container, method).callv(arguments)
	lines.append("%s %s -> %s" % [title, shown(result), shown(container)])


func shown(value: Variant) -> String:
	if value is Object and value != null:
		return "a script" if value == Shape else "another object"
	return ("%s %s" % [type_string(typeof(value)), value]).c_escape()
