extends RefCounted
## What Array.assign, Dictionary.assign and the typed constructors make of other types.

class A:
	pass

class B extends A:
	pass


func arrays() -> void:
	var a := A.new()
	var b := B.new()
	var untyped := [1, 2.5, true]
	var ints: Array[int] = [7]
	var floats: Array[float] = [1.5]
	var strings: Array[String] = ["x"]
	var bases: Array[A] = [a]
	var mixed: Array[A] = [b, null]
	var derived: Array[B] = [b]
	var natives: Array[RefCounted] = [b]
	var nodes: Array[Node] = []
	for source: Array in [untyped, ints, floats, strings, ["4", 3], [null], [a], bases, mixed, derived, natives, nodes,
			PackedInt32Array([1, 2]), [b, null], []]:
		for target: Array in [[0], ints, floats, strings, bases, derived, natives, nodes]:
			var copy := target.duplicate()
			copy.assign(source)
			print(source.size(), " ", copy.size(), " ", copy.get_typed_builtin(), " ", copy == source, " ",
					type_string(typeof(copy[0])) if copy else "")
	ints.assign(ints)
	print(ints)
	# The copy has its own elements.
	var other: Array[int] = []
	other.assign(ints)
	other.append(3)
	print(ints, other)
	var locked := [1]
	locked.make_read_only()
	locked.assign([2])
	print(locked)


enum E {ONE = 1}


func resized() -> void:
	var enums: Array[E] = []
	enums.resize(1)
	var ints: Array[int] = []
	ints.resize(1)
	var objects: Array[A] = []
	objects.resize(1)
	var untyped := []
	untyped.resize(1)
	print(enums, ints, objects, untyped)


func array_constructors() -> void:
	var b := B.new()
	var natives: Array[RefCounted] = [b]
	print(Array(natives, TYPE_OBJECT, "RefCounted", B) == [b])
	print(Array([A.new()], TYPE_OBJECT, "RefCounted", B))
	print(Array([1, 2.5], TYPE_INT, "", null))
	print(Array(["x"], TYPE_INT, "", null))
	var ints: Array[int] = [1]
	var same := Array(ints, TYPE_INT, "", null)
	same.append(2)
	print(ints, same)


func dictionaries() -> void:
	var a := A.new()
	var b := B.new()
	var untyped := {1: 2.5, 2: true}
	var ints: Dictionary[int, int] = {1: 2}
	var floats: Dictionary[float, String] = {1.5: "x"}
	var keys: Dictionary[int, Variant] = {3: "y"}
	var values: Dictionary[Variant, A] = {3: b, 4: null}
	var derived: Dictionary[B, B] = {b: b}
	var bases: Dictionary[A, RefCounted] = {a: b}
	for source: Dictionary in [untyped, ints, floats, keys, values, derived, bases, {"k": 1}, {1: "v"}, {a: a}, {b: null}, {}]:
		for target: Dictionary in [{}, ints, floats, keys, values, derived, bases]:
			var copy := target.duplicate()
			copy.assign(source)
			print(source.size(), " ", copy.size(), " ", copy.get_typed_key_builtin(), " ",
					copy.get_typed_value_builtin(), " ", copy == source)
	ints.assign({1.9: 3.9, 1.1: 4.1})
	print(ints)
	ints.assign(ints)
	print(ints)
	var locked := {1: 2}
	locked.make_read_only()
	locked.assign({})
	print(locked)
	print(Dictionary(bases, TYPE_OBJECT, "RefCounted", B, TYPE_OBJECT, "RefCounted", B))
	print(Dictionary({1: 2}, TYPE_FLOAT, "", null, TYPE_NIL, "", null))


func folders() -> void:
	FileDialog.set_favorite_list(["a", "b/"])
	FileDialog.set_recent_list(["c"])
	print(FileDialog.get_favorite_list(), FileDialog.get_recent_list())
	var node := Node.new()
	node.add_child(Node.new())
	node.free()
	Node.print_orphan_nodes()


func test() -> void:
	arrays()
	resized()
	array_constructors()
	dictionaries()
	folders()
