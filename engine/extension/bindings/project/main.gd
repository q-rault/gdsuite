extends Node

signal told(value: Variant)

func _on_walked(distance: int, from: Vector2) -> void:
	print("signal ", distance, " ", from)

func named(text: String) -> String:
	return "named " + text

func _ready() -> void:
	classes()
	nodes()
	counted()
	values()
	calls()

func classes() -> void:
	for type: StringName in [&"Walker", &"Tally", &"Exchange"]:
		print(type, " ", ClassDB.class_exists(type), " ", ClassDB.get_parent_class(type), " ",
				ClassDB.can_instantiate(type), " ", ClassDB.class_get_api_type(type))
		for p in ClassDB.class_get_property_list(type, true):
			print("  ", p)
		for s in ClassDB.class_get_signal_list(type, true):
			print("  ", s)
		print("  ", ClassDB.class_get_integer_constant_list(type, true))
		for m in ClassDB.class_get_method_list(type, true):
			if not m.flags & METHOD_FLAG_VIRTUAL or m.name == "_describe":
				m.erase("id")
				print("  ", m)
	print(Walker.LIMIT, " ", ClassDB.is_parent_class(&"Walker", &"CanvasItem"))
	var all := ClassDB.get_class_list()
	print(all.find("Walker") - all.find("Node2D") > 0, " ", ClassDB.get_inheriters_from_class(&"Node2D").has("Walker"))

func nodes() -> void:
	var walker: Walker = $Walker
	print(walker, " ", walker.get_class(), " ", walker is Walker, " ", walker is Node2D, " ", walker.is_class("CanvasItem"))
	print(walker.step, " ", walker.title, " ", walker.speed, " ", walker.frames)
	walker.watch()
	print(walker.walk(2), " ", walker.position)
	walker.speed = 99
	print(walker.speed, " ", walker.get("speed"), " ", walker.get("nothing"))
	walker.set("step", 4)
	print(walker.step, " ", "step" in walker, " ", walker.has_method("walk"), " ", walker.has_signal("walked"))
	print(walker.children(), " ", walker.ask())
	var runner: Runner = $Runner
	print(runner.run(), " ", runner.title, " ", runner.ask())
	var made := Walker.new()
	print(made.step, " ", made.title.is_empty(), " ", made.get_parent())
	add_child(made)
	made.free()
	print(is_instance_valid(made))

func counted() -> void:
	var tally := Tally.new()
	print(tally, " ", tally.count, " ", tally.add(3) == tally, " ", tally.count)
	print(tally.note("a", 1), " ", tally.note(2, [tally.count]))
	var again := tally
	print(again.holders(), " ", again.get_reference_count())
	tally = null
	print("one left ", again.count)
	again = null
	print("none left")
	var made := Walker.counter()
	print(made, " ", made.get_class())
	made.count += 1
	var weak: WeakRef = weakref(made)
	made = null
	print(weak.get_ref())

func values() -> void:
	var all := [null, true, -5, 1.5, "text", Vector2(1, 2), Vector2i(3, 4), Rect2(1, 2, 3, 4),
		Rect2i(5, 6, 7, 8), Vector3(1, 2, 3), Vector3i(4, 5, 6), Transform2D(0.5, Vector2(1, 2)),
		Vector4(1, 2, 3, 4), Vector4i(1, 2, 3, 4), Plane(1, 0, 0, 2), Quaternion(0, 1, 0, 0),
		AABB(Vector3(1, 2, 3), Vector3(4, 5, 6)), Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9)),
		Transform3D(Basis(), Vector3(1, 2, 3)), Projection(Transform3D()), Color(0.1, 0.2, 0.3, 0.4),
		&"name", ^"a/b:c", RID(), {1: "one", "two": [2]}, [1, [2, "x"]], PackedByteArray([1, 255]),
		PackedInt32Array([1, -2]), PackedInt64Array([1 << 40]), PackedFloat32Array([0.5, 0.1]),
		PackedFloat64Array([0.1]), PackedStringArray(["a", "é"]), PackedVector2Array([Vector2(1, 2)]),
		PackedVector3Array([Vector3(1, 2, 3)]), PackedColorArray([Color.RED]), PackedVector4Array([Vector4(1, 2, 3, 4)])]
	for v: Variant in all:
		var back: Variant = Exchange.same(v)
		print(Exchange.describe(v), " ", typeof(back) == typeof(v), " ", back == v)
	print(is_same(Exchange.same(all), all), " ", Exchange.same(self) == self)
	print(Exchange.math(Transform3D(Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9)), Vector3(1, 1, 1)), Vector3(1, 0, 2)))
	print(Exchange.basis(Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9))))
	print(Exchange.flat(Transform2D(0, Vector2(8, 9)), Color(0.25, 0, 0), Rect2i(1, 2, 3, 4)))
	var bytes := PackedByteArray([1, 255])
	print(Exchange.bytes(bytes, [0.5, 1.25]), " ", bytes)
	print(Exchange.words(["a", "b"], [Vector2(5, 6)]), " ", Exchange.words([], []))
	var list := [1, 2]
	var pairs := {"old": 1}
	Exchange.change(list, pairs)
	print(list, " ", pairs, " ", is_same(pairs.added, list))
	print(Exchange.sum([1, 2, 3] as Array[int]), " ", Exchange.squares(4), " ", Exchange.squares(2).is_typed())
	print(Exchange.text("héllo", &"n", ^"x/y"))

func calls() -> void:
	print(Exchange.invoke(named, ["a"]), " ", Exchange.invoke(func(a, b): return a * b, [3, 4]))
	var adder := Exchange.adder(10)
	print(adder.call(1, 2), " ", adder.is_valid(), " ", adder.is_custom(), " ", [1, 2].map(adder))
	print(adder == adder, " ", adder == Exchange.adder(10))
	told.connect(func(v): print("told ", v))
	Exchange.emit(told, {"k": self == self})
	print(Exchange.rename($Walker/Child, "Renamed") == $Walker, " ", $Walker.get_child(0).name)
	print(Exchange.run(self, &"named"))
	var tree := Exchange.make()
	print(tree.name, " ", tree.get_child(0).name, " ", tree.get_node("Inside").position)
	tree.free()
	print(Exchange.singletons())
	get_tree().create_timer(0.05).timeout.connect(get_tree().quit)
