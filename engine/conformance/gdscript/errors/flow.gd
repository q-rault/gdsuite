# Where execution goes on: lambdas, coroutines, signals, loops and recursion.
signal plain
signal number(n)

var calls := 0


func fails():
	var x = null
	print("before")
	x.call("y")
	print("never")


func later() -> int:
	await plain
	fails()
	var list = []
	return list[3]


func nested():
	print("nested ", await later())


func waits_for_freed():
	var node = Node.new()
	node.free()
	await node
	print("never")


func forgets_await():
	var x: Variant = self
	var value = x.later()
	print("never ", value)


func deep(n: int) -> int:
	calls += 1
	return deep(n + 1)


func in_match(x):
	match x:
		1:
			print("one")
		var y when y.missing:
			print("never")
		_:
			print("never")


func in_loops(list):
	for i in list:
		if i > 1:
			list[i + 5] = i
		print(i)


func in_while(x):
	var i = 0
	while x[i]:
		i += 1


func in_condition(x):
	if x.a:
		pass
	elif x.b:
		pass


func iterates(x):
	for i in x:
		print(i)


class Iterator:
	func _iter_init(_state):
		return true

	func _iter_get(_state):
		return 1

	func _iter_next(_state):
		return false


class Setters:
	var value: int:
		set(v):
			value = v
			print("set ", v)
			print([][v])
			print("never")
		get:
			print({}.missing)
			return 5


func test():
	fails()
	nested()
	later()
	waits_for_freed()
	forgets_await()
	plain.emit()
	print("emitted")
	number.connect(func(): print("no argument"))
	number.connect(func(s: String): print(s))
	number.connect(func(n):
		print("gets ", n)
		n.missing()
	)
	number.connect(func(n): print("still gets ", n))
	number.emit(1)
	number.emit()
	in_match(1)
	in_match(Vector2())
	in_loops([1, 2, 3])
	in_while([1, 1])
	in_condition({"a": false})
	iterates(true)
	iterates(Iterator.new())
	iterates(null)
	var setters := Setters.new()
	setters.value = 1
	print(setters.value)
	var unused = Callable(self, "later").call()
	print(unused)
	deep(0)
	print(calls)
	print("end")
