extends RefCounted

enum { A = 4, UNUSED = C, B }
enum { C = A + 1 }
enum Named { D = B, E }

class Holder:
	signal never
	signal once

	func _notification(what: int) -> void:
		if what == NOTIFICATION_PREDELETE:
			print("freed")

	func deep(n: int) -> int:
		return 0 if n == 0 else 1 + deep(n - 1)

	func wait_twice() -> void:
		print(deep(100))
		await once
		print(deep(100))
		var _local := Holder.new()
		await never
		print("unreachable")


func seeded() -> void:
	seed(12345)
	for i in 4:
		print(randi(), " ", randf())
	for i in 4:
		print(randf_range(-3.0, 10.0), " ", randi_range(-5, 5), " ", randi_range(7, 2))
	for i in 3:
		print(snappedf(randfn(1.0, 2.0), 0.000001))
	var items: Array = range(10)
	items.shuffle()
	print(items, items.pick_random())


func equality() -> void:
	print([1, 2].has(1.0), [1] == [1.0], 1.0 in [1], ["a"].has(&"a"), ["a"] == [&"a"])
	print({1: 2} == {1: 2.0}, {"a": 1} == {&"a": 1}, null == Callable(), null == RID())
	print([NAN] == [NAN], [NAN].has(NAN), {1: NAN} == {1: NAN})


func conversions() -> void:
	var basis := Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9))
	var t := Transform3D(basis, Vector3(10, 11, 12))
	print(Projection(t), Transform3D(Projection(t)))
	var flat: Transform2D = t
	var deep: Transform3D = Transform2D(Vector2(1, 2), Vector2(3, 4), Vector2(5, 6))
	var turned: Transform3D = Quaternion(0, 1, 0, 0)
	var placed: Transform3D = basis
	print(flat, deep, turned, placed)


func paths() -> void:
	for path: NodePath in [^"/root/A/b:c:d", ^"../x", ^":pos:x", ^"", ^"/"]:
		print(path, " ", path.is_absolute(), path.is_empty(), path.get_name_count(), path.get_subname_count())
		for i in path.get_name_count():
			print(path.get_name(i))
		for i in path.get_subname_count():
			print(path.get_subname(i))
		print(path.get_as_property_path(), " ", path.slice(1), " ", path.slice(0, 1), " ", path.slice(-2, -1))
	print(^"a/b:c:d".get_concatenated_names(), ^"a/b:c:d".get_concatenated_subnames())


func identifiers() -> void:
	var node := Node.new()
	var id := node.get_instance_id()
	print(is_instance_id_valid(id), instance_from_id(id) == node, is_instance_id_valid(5), instance_from_id(5))
	node.free()
	print(is_instance_id_valid(id), instance_from_id(id))
	var counted := RefCounted.new()
	id = counted.get_instance_id()
	print(is_instance_id_valid(id), instance_from_id(id) == counted)
	print(counted.get_reference_count())
	counted = null
	print(is_instance_id_valid(id))
	for c: Callable in [Callable(), paths, paths.bind(1), func(): pass, print, Callable(self, &"no")]:
		print(c.is_custom(), c.is_standard())
	for tag: String in ["editor", "debug", "template", "release", "single", "double", "64", "pc", "web", "nothing"]:
		print(tag, OS.has_feature(tag))


func test() -> void:
	seeded()
	equality()
	conversions()
	paths()
	identifiers()
	print(A, B, C, Named)
	print(JSON.parse_string("[1, 2.5, {\"a\": null, \"b\": \"\\n\"}]"))
	var holder := Holder.new()
	var watched: WeakRef = weakref(holder)
	@warning_ignore("missing_await")
	holder.wait_twice()
	holder.once.emit()
	print(watched.get_ref() == holder)
	holder = null
	print(watched.get_ref())
