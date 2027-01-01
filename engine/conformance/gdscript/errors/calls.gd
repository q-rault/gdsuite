# What a call that can't start says, and what its caller does then.
class Base:
	func two(a, b = 2):
		return [a, b]

	func typed(_a: int, _b: Node = null) -> String:
		return "done"

	static func shared(a: int):
		return a


class Child extends Base:
	var wrong: int = (func(): return [].pop_back()).call()
	var after := 5

	func two(a, b = 2):
		return super(a, b)


@abstract class Shape:
	pass


func each(calls: Array):
	for f in calls:
		print("-> ", f.call())


func default_int() -> int:
	return one()


func one():
	var x = null
	return x.get_class()


func default_array() -> Array[int]:
	var x = null
	return x.size()


func default_vector() -> Vector2:
	var x = {}
	return x.missing


func default_object() -> Node:
	var x = 1
	return x.missing()


func default_variant():
	var x = "text"
	return x.missing


func counts(b):
	each([
		func(): return b.two(),
		func(): return b.two(1, 2, 3),
		func(): return b.typed(),
		func(): return b.missing(),
		func(): return b.typed("1"),
		func(): return b.typed(1, b),
		func(): return b.typed(1.5),
		func(): return b.call("two"),
		func(): return b.call("typed", "1"),
		func(): return b.call("typed", 1, 2),
		func(): return b.call("missing"),
		func(): return b.callv("typed", ["1"]),
		func(): return b.shared("a"),
	])


func callables(b):
	var gone = Node.new()
	var freed = gone.get_child_count
	gone.free()
	each([
		func(): return b.typed.call(),
		func(): return b.typed.call("1"),
		func(): return b.typed.bind(1).call("1"),
		func(): return b.typed.unbind(1).call("1", 2),
		func(): return b.typed.unbind(2).call(1),
		func(): return b.typed.callv(["1"]),
		func(): return b.typed.unbind(3).callv(["1"]),
		func(): return (func(a: int) -> int: return a).callv(["1"]),
		func(): return Callable().call(),
		func(): return Callable(b, "missing").call(),
		func(): return freed.call(),
		func(): return (func(a: int): return a).call("x"),
		func(): return (func(a): return a).call(),
		func(): return len.call(5),
		func(): return sin.call("x"),
	])


func classes(script, native, shape):
	each([
		func(): return script.two(1),
		func(): return script.missing(),
		func(): return script.shared(),
		func(): return script.new(1) is Base,
		func(): return native.get_name(),
		func(): return shape.new(),
		func(): return shape.missing,
	])


func builtins(text, number, list):
	each([
		func(): return text.missing(),
		func(): return text.find(),
		func(): return text.find(1),
		func(): return text.length(1),
		func(): return number.length(),
		func(): return list.push_back(),
		func(): return list.slice("a"),
		func(): return list.slice("a", []),
		func(): return list.resize("x"),
		func(): return list,
		func(): return floor(text),
		func(): return sin(text),
		func(): return lerp(1, text, 0.5),
		func(): return lerp(text, 1, 0.5),
		func(): return clamp(1, text, 2),
		func(): return min(1, text),
		func(): return snapped(1, text),
		func(): return ord(text),
		func(): return char(text),
		func(): return range(1, 5, number - 1),
		func(): return Color8(1, 2, text),
		func(): return Vector2(text, 1),
		func(): return Vector2(1, list),
		func(): return int(list),
		func(): return wrap(text, 1, 2),
	])


func objects(node, other, counted):
	each([
		func(): return node.add_child(),
		func(): return node.add_child(5),
		func(): return node.add_child(counted),
		func(): return node.get_child("a"),
		func(): return node.set_name(5),
		func(): return node.add_child(null),
		func(): node.add_child(node),
		func(): return node.get_child(3),
		func(): return node.get_node("zz"),
		func(): return node.get_node("/root"),
		func(): return node.get_path(),
		func(): return node.get_tree(),
		func(): node.remove_child(other),
		func(): node.set_name(""),
		func(): node.emit_signal("nothing"),
		func(): node.connect("nothing", print),
		func(): node.reparent(node),
		func(): node.move_child(node, 2),
		func(): node.add_to_group(""),
		func(): node.get_meta("nothing"),
		func(): counted.free(),
	])
	node.free()
	other.free()
	var typed_node: Node = node
	each([
		func(): return node.get_child_count(),
		func(): return node.name,
		func(): node.name = "x",
		func(): return typed_node.get_child_count(),
	])
	typed_node = null
	each([
		func(): return typed_node.get_child_count(),
		func(): return typed_node.name,
		func(): typed_node.name = "x",
	])


func named(b):
	print(b.two, " ", Callable(self, "named"), " ", print, " ", Callable())
	print(Callable(Node, "new"), " ", b.two.bind(1))
	Callable(self, "gone").call()


func order(list):
	var told := func(x):
		list.append(x)
		return list
	told.call(1).push_back(told.call(2).size())
	print(list)


func test():
	print(default_int(), default_array(), default_vector(), default_object(), default_variant())
	print(default_array().get_typed_builtin())
	print(Child.new().after, Child.new().wrong)
	counts(Base.new())
	counts(Child.new())
	callables(Base.new())
	classes(Base, Node, Shape)
	builtins("text", 1, [1])
	objects(Node.new(), Node.new(), RefCounted.new())
	named(Base.new())
	order([])
