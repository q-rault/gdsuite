extends Node
## What the methods of containers do with typed and read-only ones, resources, deep
## nesting, and callables that go wrong.


class Item:
	extends Resource
	@export var label := "item"
	@export var inner: Resource
	@export var list := [1, [2]]


func _ready() -> void:
	comparing()
	bad_sorts()
	nesting()
	copies()
	typed()
	keys()
	changed_inside()
	failing_callbacks()
	wrong_types()
	same_objects()


func comparing() -> void:
	var a := [NAN]
	var b := [NAN]
	var values := [
		a, b, [1], [1.0], ["a"], [&"a"], {1: NAN}, {1: NAN}, {1: 1}, {1: 1.0}, {"a": 1}, {&"a": 1}, [Vector2(NAN, 0)], [Vector2(NAN, 0)],
		Vector2(NAN, 0), NAN, PackedFloat32Array([NAN]), PackedFloat32Array([NAN]), PackedFloat64Array([0.0]), PackedFloat64Array([-0.0]),
		[PackedFloat32Array([NAN])], [PackedFloat32Array([NAN])], PackedVector2Array([Vector2(NAN, 0)]), PackedVector2Array([Vector2(NAN, 0)]),
		PackedInt32Array([1]), PackedInt32Array([1]), PackedInt64Array([1]), [null], [Callable()], [Signal()], ["a", 1], [&"a", 1], [[a]], [[b]],
	]
	for i in values.size():
		var found := []
		for j in values.size():
			if typeof(values[i]) == typeof(values[j]):
				found.append("%d%s%s%s" % [j, "=" if values[i] == values[j] else "", "h" if hash(values[i]) == hash(values[j]) else "",
						"s" if is_same(values[i], values[j]) else ""])
		print(i, " ", found, " ", values.find(values[i]), " ", values.count(values[i]), " ", values.rfind(values[i]), " ", {values[i]: 1}.size())
	var unique := {}
	for value: Variant in values:
		unique[value] = unique.get(value, 0) + 1
	print(unique.size(), " ", unique.values())
	print({1: 2, 2: 1} == {2: 1, 1: 2}, {1: 2, 2: 1}.hash() == {2: 1, 1: 2}.hash(), {1: 2}.recursive_equal({1: 2}, 101), {1: 2}.recursive_equal({1: 3}, 101))
	for pair: Array in [[[1, 2], [1, 3]], [[1], [1, 0]], [[2], [1, 5]], [["a"], [1]], [[NAN], [1.0]], [[[1]], [[2]]], [[null], [null]]]:
		print(pair[0] < pair[1], pair[0] <= pair[1], pair[0] > pair[1], pair[0] >= pair[1])


func bad_sorts() -> void:
	var numbers := range(40)
	var turn := [0]
	for order: Callable in [
		func(_a: int, _b: int) -> bool: return true,
		func(_a: int, _b: int) -> bool: return false,
		func(a: int, b: int) -> bool: return a <= b,
		func(a: int, b: int) -> bool: return a % 7 < b % 7,
		func(a: int, b: int) -> bool: return (a * 31) % 41 > (b * 31) % 41,
		func(_a: int, _b: int) -> bool:
			turn[0] = (turn[0] * 5 + 3) % 16
			return turn[0] > 7,
	]:
		var sorted := numbers.duplicate()
		sorted.sort_custom(order)
		print(sorted)
	var mixed: Array = [3, "b", 1.5, null, "a", 2, [1], &"c", true, Vector2.ONE, Vector2.ZERO, {}, 1]
	mixed.sort()
	print(mixed)
	print(mixed.max(), mixed.min(), [1, 2.5, 2].max(), ["b", "a"].min(), [[1, 2], [1, 3]].max(), [true, 1].max(), [1, NAN, 2].max(), [NAN, 1].min())
	var by_key := {"b": 1, "a": 2, 3: 0, 1: 5, null: 6, 2.5: 1}
	by_key.sort()
	print(by_key)
	var names := {"b": 1, "a": 2, "c": 3}
	names.sort()
	print(names)
	print([1, 3, 3, 5].bsearch(3), [1, 3, 3, 5].bsearch(3, false), [1, 3, 5].bsearch("x"), [].bsearch(1), [5, 1].bsearch_custom(3, func(a: int, b: int) -> bool: return a > b))


func nesting() -> void:
	var a := []
	var b := []
	for i in 60:
		a = [a]
		b = [b]
	print(a == b)
	print(a.hash() == b.hash())
	var deep := a.duplicate(true)
	print(deep == a, " ", is_same(deep, a))
	for i in 60:
		a = [a]
	print(str(a.duplicate(true)).length())
	var d := {}
	for i in 110:
		d = {1: d}
	print(str(d.duplicate(true)).length(), " ", str(d.duplicate_deep()).length())
	var loop := [1]
	loop.append(loop)
	print(loop.duplicate().size(), " ", loop.has(loop), " ", loop.find(loop))
	loop.clear()


func copies() -> void:
	var item := Item.new()
	item.inner = Item.new()
	item.inner.label = "inner"
	var node := Node.new()
	var list := [item, [item], {item: item.inner}, node, PackedInt32Array([1])]
	var map := {"item": item, "list": [item], node: node}
	for mode: Variant in [null, false, true, 0, 1, 2]:
		var copy: Array
		var other: Dictionary
		if mode is int:
			copy = list.duplicate_deep(mode)
			other = map.duplicate_deep(mode)
		elif mode == null:
			copy = list.duplicate()
			other = map.duplicate()
		else:
			copy = list.duplicate(mode)
			other = map.duplicate(mode)
		print(mode, " ", [copy[0] == item, copy[1][0] == item, copy[0] == copy[1][0], is_same(copy[1], list[1]), copy[2].keys()[0] == item,
				copy[2].values()[0] == item.inner, copy[0].inner == item.inner, is_same(copy[0].list, item.list), copy[3] == node, is_same(copy[4], list[4])])
		print("  ", [other.item == item, other.list[0] == item, other.item == other.list[0], is_same(other.list, map.list), other.has(node)])
		print("  ", list.slice(0, 2, 1, mode is bool and mode)[0] == item, is_same(list.slice(1, 2, 1, mode is bool and mode)[0], list[1]))
	node.free()


func typed() -> void:
	var numbers: Array[int] = [1, 2]
	var names: Array[StringName] = []
	var items: Array[Item] = []
	var resources: Array[Resource] = []
	var plain := [1]
	for array: Array in [numbers, names, items, resources, plain]:
		print(array.is_typed(), " ", array.get_typed_builtin(), " ", array.get_typed_class_name(), " ", array.get_typed_script() == Item)
		print([numbers, names, items, resources, plain].map(func(other: Array) -> bool: return array.is_same_typed(other)))
		print(array.duplicate().is_same_typed(array), array.slice(0).is_same_typed(array), array.filter(func(_a: Variant) -> bool: return true).is_same_typed(array),
				array.map(func(a: Variant) -> Variant: return a).is_typed(), array.duplicate(true).is_same_typed(array))
	var a: Dictionary[int, Item] = {}
	var b: Dictionary[int, Resource] = {}
	var c: Dictionary[int, Item] = {1: null}
	var d := {}
	for map: Dictionary in [a, b, c, d]:
		print([a, b, c, d].map(func(other: Dictionary) -> Array:
			return [map.is_same_typed(other), map.is_same_typed_key(other), map.is_same_typed_value(other)]))
		print(map.keys().get_typed_builtin(), map.values().get_typed_class_name(), map.merged({2: null}).is_same_typed(map))
	refuse(numbers)
	refuse(names)
	refuse(items)
	refuse_pairs(a)
	refuse_pairs({1: 2})


func refuse(array: Array) -> void:
	for value: Variant in ["text", 1.5, null, Resource.new(), Item.new(), [1], true]:
		array.push_back(value)
		array.push_front(value)
		array.insert(0, value)
		array.fill(value)
		array.erase(value)
		print(array.size(), array.has(value), array.find(value), array.rfind(value), array.count(value), array.bsearch(value))
		array.append_array([value, 7])
		array.assign([value])
		array.clear()


func refuse_pairs(map: Dictionary) -> void:
	for value: Variant in ["text", 1.5, null, Resource.new(), Item.new(), [1], true]:
		print(map.set(1, value), map.set(value, null), map.has(value), map.get(value, 5) is int, map.erase(value), map.find_key(value), map.has_all([value]))
		print(map.get_or_add(value, null), " ", map.size())
		map.merge({value: value}, true)
		map.assign({value: value})
		map.clear()


func keys() -> void:
	var a := [1, "a"]
	var map := {a: 1, {"k": &"v"}: 2, Vector2(0, -0.0): 3, NAN: 4, "text": 5, 1: 6}
	print(map.get([1, "a"]), map.get([1, &"a"]), map.get([1.0, "a"]), map.get({"k": "v"}), map.get({&"k": &"v"}), map.get(Vector2.ZERO), map.get(NAN),
			map.get(&"text"), map.get(1.0), map.get(true), map.get(^"text"))
	map[&"text"] = 7
	print(map.keys().map(func(key: Variant) -> String: return type_string(typeof(key))))
	map.make_read_only()
	print(map.get_or_add("new", 9), map.size(), map.get_or_add("text", 9), map.erase("text"), map.set("text", 1))
	map.clear()
	map.sort()
	map.merge({1: 1})
	map.assign({})
	var copy := map.duplicate()
	copy.clear()
	print(copy.is_read_only(), copy, map.merged({8: 8}).size())


func changed_inside() -> void:
	var list := [1, 2, 3]
	print(list.map(func(a: int) -> int:
		list[2] = a * 10
		return a), list)
	print(list.filter(func(a: int) -> bool:
		list[0] += a
		return true), list)
	print(list.reduce(func(sum: int, a: int) -> int: return sum + a), list.reduce(func(sum: int, a: int) -> int: return sum + a, 100), [].reduce(print), [].reduce(print, 1))
	print([1, 2, 3].any(func(a: int) -> bool: return a > 2), [].any(print), [].all(print), [1, 2].all(func(a: int) -> int: return a))


func failing_callbacks() -> void:
	var short := func() -> bool: return true
	var wrong := func(_a: Node, _b: Node = null) -> bool: return true
	var list := [2, 1, 3]
	print(list.filter(short), list.map(short), list.any(short), list.all(short), list.reduce(short), list.find_custom(short), list.rfind_custom(short))
	print(list.filter(wrong), list.map(wrong), list.any(wrong), list.all(wrong), list.reduce(wrong), list.find_custom(wrong), list.rfind_custom(wrong))
	list.sort_custom(short)
	print(list, list.bsearch_custom(2, wrong))
	list.sort_custom(Callable())
	print(list)


func same_objects() -> void:
	var node := Node.new()
	var list := [node, self, null, RefCounted.new()]
	print(list.find(node), list.find(null), list.find(self), list.count(null), list.has(get_parent()))
	node.free()
	print(list.find(null), list.count(null), list.has(null), {null: 1}.has(list[0]), [list[0]] == [null], list[0] == null)


func wrong_types() -> void:
	for call: Callable in [wrong_index, wrong_text, wrong_list, wrong_count]:
		call.call()


func wrong_index() -> void:
	var at: Variant = "x"
	print([1].get(at))


func wrong_text() -> void:
	var value: Variant = {1: 2}
	print(PackedStringArray(["a"]).has(value))


func wrong_list() -> void:
	var value: Variant = 5
	var list: Variant = [1]
	print(list.append_array(value))


func wrong_count() -> void:
	var list: Variant = [1]
	print(list.slice())
