

# A comment before the first token.

extends Node

const Helper = preload("res://inside/part.gd")
const LINES = """one
	two \"quoted\" \\
three""" + "!"
const NUMBERS = [1e-300, 0.1, 1.7976931348623157e308, 1e400, -1e400, 3.3e38, 5e-324, .5, 7., 1_000.25,
	0.30000000000000004, 123456789012345678.0, 2.2250738585072014e-308, -0.0, -7, 0xff, 0b101, 9223372036854775807]
const TEXTS = ["tab\there", 'it\'s', r"raw \n \" kept", "\u00e9\U01F600", "é😀", "\a\u0001\u200e", &"name", ^"a/b:c", "", &""]

var café := 2
@onready var inner = Helper.Inner.new()
@onready var named = [$Left, $Left/if, $"Left/if/Two words", %if, %"if", $Left/if.get_path()]


func _ready() -> void:
	print(LINES, " ", LINES.length())
	for n in NUMBERS: print(var_to_str(n))
	for t in TEXTS: print(typeof(t), " ", var_to_str(t))
	print(PI, " ", TAU, " ", INF, " ", NAN)
	print(named.map(func(n): return n.name if n is Node else n), inner, Helper.Kind, Helper.twice(4), " ", café)
	print(Part.Kind.LARGE, $Left is Part, $Left.level)
	blocks()
	lambdas()
	operators(6, 3)
	files()
	stack()
	for i in 3: fail(i)
	get_tree().quit()


func blocks() -> void:
	var total = 1 + \
		2 + \

		3
	if total == 6 \
			and not false && !false \
			or true:
		print("total ", total)
	elif total: pass
	else:
		pass
	# A comment that isn't at the same place.
			# Nor this one.
	match [total, "a", {"k": 1}]:
		[var n, "a", {"k": 1, ..}] when n > 5:
			print("matched ", n)
		_:
			print("no match")
	var i = 0
	while true:
		i += 1; if i == 2: continue
		if i > 3: break
	print(i, " ", ("yes" if i else "no"), """ last
line""", " after ", """
""".length() \
		+ 1)


func lambdas() -> void:
	var f = func(x): return x + 1
	print([1, 2].map(func(x):
		var y = f.call(x)
		if y > 2:
			return [
				y,
			]
		return y
	), [func(): return 5, func named_one(): return 6].map(
		func(g): return g.call()))
	$Left.changed.connect(func(from, to): print("changed ", from, to))
	$Left.level = 5


func operators(a: int, b: int) -> void:
	print([a + b, a - b, a -1, a * b, a ** b, a / b, a % b, a & b, a | b, a ^ b, ~a, a << b, a >> 1, -a, +a])
	print([a < b, a <= b, a > b, a >= b, a == b, a != b, a in [6], a not in [6], a is int, a is not int, a as float])
	a += 1; a -= 2; a *= 3; a /= 2; a %= 5; a **= 2; a <<= 3; a >>= 1; a &= 13; a |= 2; a ^= 1
	print(a, "%s %d" % ["x", a], self == get_node(^"."))


func files() -> void:
	print(DirAccess.get_files_at("res://"), DirAccess.get_files_at("res://inside"))
	for path in ["res://main.gd", "res://main.gdc", "res://main.gd.remap"]:
		print(path, FileAccess.file_exists(path), ResourceLoader.exists(path), ResourceLoader.exists(path, "Script"))
	print(FileAccess.get_file_as_string("res://main.gd.remap"))
	var script = load("res://inside/part.gd")
	print(script == Helper, script.resource_path, script.get_global_name(), get_script().resource_path)
	print(load("res://inside/none.gd"))


func fail(kind: int) -> void:
	match kind:
		0:
			push_error("told ",
				kind)
			print(get_stack().size())
		1:
			var nothing = null
			print("""a
b""", \
				nothing.x)
		2:
			print([func():
				var list = []
				return list[
					kind
				]][0].call())


func stack() -> void:
	var made = Helper.Traced.new()
	made.value = 4
	waiting(made)
	get_tree().process_frame.emit()
	[2, 1].sort_custom(
		func named(a, b):
			print(get_stack()); return a < b)
	print_debug("one ", 2)
	print(made.value + made.total(
		1,
		get_stack()[0].line))


func waiting(made: Object) -> void:
	await get_tree().process_frame
	print_stack()
	made.value = 5
	print_debug()
