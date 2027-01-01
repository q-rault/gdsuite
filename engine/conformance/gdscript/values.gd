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


func test() -> void:
	seeded()
	equality()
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
