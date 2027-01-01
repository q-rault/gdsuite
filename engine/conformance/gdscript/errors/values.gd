# Operators, conversions, members and indexes of the wrong type.
class Point:
	var x: int = 1
	var name := "point"
	var list: Array[int] = [1]
	var node: Node
	var half: float:
		set(value):
			half = value / 2
	var loose
	static var total: int = 3
	const LIMIT = 4


func each(calls: Array):
	for f in calls:
		print("-> ", f.call())


func operators(a, b, n, nothing, zero):
	each([
		func(): return a + b,
		func(): return a - n,
		func(): return a < b,
		func(): return a == b,
		func(): return a and b,
		func(): return -a,
		func(): return ~a,
		func(): return not a,
		func(): return a in b,
		func(): return b in n,
		func(): return b / 0,
		func(): return b % 0,
		func(): return b / 0.0 > 1,
		func(): return 1 << -b,
		func(): return nothing + 1,
		func(): return nothing < 1,
		func(): return [a] + nothing,
		func(): return Vector2i(1, 1) / zero,
		func(): return Vector2(1, 1) % b,
		func(): return "%d" % a,
		func(): return "%d %d" % [b],
		func(): return "%d" % [b, 2],
		func(): return "%y" % b,
		func(): return "%c" % (a + a),
		func(): return "%" % b,
		func(): return "%*d" % [a, 1],
		func(): return "%v" % b,
		func(): return "%d and %d" % [b, a],
		func(): return b << 70,
	])


func conversions(text, number, list, object):
	each([
		func():
			var x: int = text
			return x,
		func():
			var x: int = 2.5 if number else text
			return x,
		func():
			var x: String = number
			return x,
		func():
			var x: Array[int] = list
			return x,
		func():
			var x: Node = object
			return x,
		func():
			var x: Point = number
			return x,
		func():
			var x: Point = object
			return x,
		func():
			var x: Vector2 = Vector2i(1, 2)
			x = text
			return x,
		func():
			for i: int in [1, 2.5, text]:
				print(i)
			return "end",
		func(): return text as int,
		func(): return list as int,
		func(): return object as Node,
		func(): return number as Node,
		func(): return list as Vector2,
		func() -> int: return text,
		func() -> Array[int]: return list,
		func() -> Node: return object,
		func() -> Array[int]: return number,
		func(): assert(number == 2, "the message"),
		func(): assert(number == 2),
	])


func members(point, dict, vector, text, nothing, type):
	each([
		func(): return point.missing,
		func(): point.missing = 1,
		func(): point.x = text,
		func(): point.x = "12",
		func(): return point.x,
		func(): point.x = [],
		func(): point.name = 5,
		func(): point.list = [1],
		func(): point.node = point,
		func(): point.half = 3,
		func(): return point.half,
		func(): point.half = text,
		func(): point.LIMIT = 1,
		func(): point.total = text,
		func(): point["x"] = [],
		func(): return point["missing"],
		func(): return point[0],
		func(): return dict.missing,
		func(): return dict["missing"],
		func(): return dict[""],
		func(): return vector.z,
		func(): vector.z = 1,
		func(): vector.x = text,
		func(): return vector.x,
		func(): return text.x,
		func(): text.x = 1,
		func(): return nothing.x,
		func():
			var x = null
			x.y = 1,
		func(): return type.missing,
		func(): type.total = [],
	])


func indexes(list, dict, vector, text, packed: PackedInt32Array):
	var typed: Array[int] = [1, 2]
	var direct := [1, 2]
	each([
		func(): return list[5],
		func(): return list[-5],
		func(): return list["a"],
		func(): return direct[5],
		func(): return direct[text],
		func(): return typed[2],
		func(): list[5] = 1,
		func(): list["a"] = 1,
		func(): direct[5] = 1,
		func(): typed[5] = 1,
		func(): typed[0] = text,
		func(): return typed,
		func(): return packed[5],
		func(): packed[5] = 1,
		func(): packed[0] = text,
		func(): return vector[2],
		func(): return vector["q"],
		func(): vector[2] = 1,
		func(): vector["q"] = 1,
		func(): vector[0] = text,
		func(): return text[9],
		func(): return text["a"],
		func(): dict[list][0] = 1,
		func(): return list[1][0],
		func(): return list[2][0],
		func(): return list[1][0],
		func(): return list[2][0],
	])


# Not calls or loops on a freed object: without a debugger, Godot reads memory
# that is no longer its own, and can crash.
func freed():
	var untyped: Variant = Node.new()
	var node: Node = untyped
	untyped.free()
	each([
		func(): return untyped == null,
		func(): return untyped is Node,
		func(): return untyped as Node,
		func(): return is_instance_valid(untyped),
		func():
			var x: Node = untyped
			return x == null,
		func():
			var x: Node = node
			return x == null,
		func() -> Node: return untyped,
		func(): return (func(n: Node): return n).call(untyped),
		func(): return "x" in untyped,
	])
	print(reads(untyped))
	print(tests(untyped))
	print(casts(untyped))
	print(keeps(untyped))
	print(gives(untyped))
	print(takes(untyped))
	print(finds(untyped))


func reads(gone):
	return gone.name


func tests(gone):
	return gone is Node


func casts(gone):
	return gone as Node


func keeps(gone):
	var x: Node = gone
	return x == null


func gives(gone) -> Node:
	return gone


func takes(gone):
	return (func(n: Node): return n).call(gone)


func finds(gone):
	return "x" in gone


# The setter runs all the same, with what the engine makes of the value.
func setters(node, text, list):
	each([
		func(): node.process_priority = text,
		func(): return node.process_priority,
		func(): node.position = Vector2(3, 4),
		func(): node.position = text,
		func(): return node.position,
		func(): node.visible = text,
		func(): return node.visible,
		func(): node.visible = list,
		func(): return node.visible,
		func(): node.scale = Vector2i(2, 3),
		func(): return node.scale,
		func(): return node.set("process_priority", "8"),
		func(): return node.process_priority,
		func(): return node.set("missing", 1),
		func(): return node.get("missing"),
	])
	node.free()


func test():
	operators("a", 1, 2.5, null, 0)
	conversions("text", 1, [1], RefCounted.new())
	members(Point.new(), {}, Vector2(1, 2), "text", null, Point)
	indexes([1, 5, null], {}, Vector2(1, 2), "text", [1])
	setters(Node2D.new(), "7", [])
	freed()
