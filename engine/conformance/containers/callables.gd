extends Node
## What callables and signals tell about themselves.

signal plain
signal with_arguments(a: int, b: String)

const QUESTIONS: Array[String] = [
	"is_null", "is_custom", "is_standard", "is_valid", "get_object", "get_object_id", "get_method", "get_argument_count",
	"get_bound_arguments_count", "get_bound_arguments", "get_unbound_arguments_count", "hash",
]
const SIGNAL_QUESTIONS: Array[String] = ["is_null", "get_object", "get_object_id", "get_name", "get_connections", "has_connections"]

var calls: PackedStringArray = []


class Plain:
	signal changed

	func three(_a: int, _b: int = 2, _c: int = 3) -> int:
		return 3

	static func shared(_a: int) -> String:
		return "shared"

	func own_lambda() -> Callable:
		return func inner(a: int) -> int: return three(a)


func takes(a: Variant = null, b: Variant = null, c: Variant = null) -> void:
	calls.append("takes(%s, %s, %s)" % [a, b, c])


func rest_of(first: int, ...rest: Array) -> int:
	calls.append("rest_of(%s, %s)" % [first, rest])
	return rest.size()


func _ready() -> void:
	var plain_object := Plain.new()
	var freed := Node.new()
	var freed_method := freed.get_name
	var freed_signal := freed.renamed
	freed.free()
	var list := [1, 2]
	var base := takes
	var candidates: Dictionary[String, Callable] = {
		"empty": Callable(),
		"null object": Callable(null, "x"),
		"null created": Callable.create(null, "x"),
		"method": takes,
		"variadic": rest_of,
		"missing method": Callable(self, "missing"),
		"engine method": get_child,
		"variadic engine method": call,
		"free": Callable(self, "free"),
		"object method": plain_object.three,
		"static": Plain.shared,
		"static from script": Callable(Plain, "shared"),
		"not static": Callable(Plain, "three"),
		"new": Callable(Plain, "new"),
		"freed": freed_method,
		"list": list.push_back,
		"list created": Callable.create([1, 2], "push_back"),
		"list missing": Callable.create([1, 2], "nothing"),
		"text": "abc".substr,
		"number": Callable.create(5, "abs"),
		"lambda": func(a: int, b: int) -> int: return a + b,
		"named lambda": func named(_a: int) -> void: pass,
		"self lambda": func(a: int) -> void: takes(a),
		"inner lambda": plain_object.own_lambda(),
		"utility": absf,
		"variadic utility": print,
		"script utility": len,
		"script range": range,
		"bound": base.bind(1, "two"),
		"bound none": base.bind(),
		"bound list": base.bindv([1, [2]]),
		"bound empty list": base.bindv([]),
		"bound twice": base.bind(1).bind(2, 3),
		"unbound": base.unbind(2),
		"unbound twice": base.unbind(2).unbind(1),
		"bound then unbound": base.bind(1, 2).unbind(1),
		"unbound then bound": base.unbind(1).bind(1, 2, 3),
		"unbound more": base.unbind(3).bind(7),
		"both": base.bind("x").unbind(2).bind("y", "z", "w").unbind(1),
		"bound too much": base.bind(1, 2, 3, 4),
		"bound missing": Callable(self, "missing").bind(1),
		"bound empty": Callable().bind(1),
		"unbound empty": Callable().unbind(1),
		"bound freed": freed_method.bind(2),
		"bound variadic": rest_of.bind(1, 2, 3),
		"bound text": "abc".substr.bind(1),
		"emit": plain.emit,
		"emit by name": Callable.create(plain, "emit"),
	}
	for key in candidates:
		var callable := candidates[key]
		print(key, ": ", told(str(callable)))
		for question in QUESTIONS:
			if question == "hash" and ("lambda" in key or not (key in ["list", "list created", "empty", "text", "number", "utility", "null object"])):
				continue
			var answer: Variant = Callable.create(callable, question).call()
			print("  ", question, " ", answer != 0 if question == "get_object_id" else told(str(answer)))
	equality(candidates)
	refused(base)
	signals(plain_object, freed_signal)
	connections(plain_object, freed_method)
	emissions()
	no_rpc(freed_method)
	print("\n".join(calls))


## Without the ids, which change.
func told(text: String) -> String:
	var out := ""
	var parts := text.split("#")
	for i in parts.size():
		var digits := 0
		while i and digits < parts[i].length() and parts[i][digits] in "-0123456789":
			digits += 1
		out += "#ID" + parts[i].substr(digits) if i else parts[i]
	return out


func equality(candidates: Dictionary) -> void:
	var others: Array[Callable] = [
		Callable(), takes, takes.bind(5, 6), takes.bind(1), takes.unbind(2), takes.bind(2).bind(1, 2), absf, print, [1, 2].push_back,
		[1, 2].append, [1, 2].push_front, [1, 3].push_back, "abc".substr, Plain.shared, Callable(null, "x"), Callable(null, "y"), takes.bind(),
	]
	for key: String in candidates:
		var same := []
		for i in others.size():
			if candidates[key] == others[i]:
				same.append(i)
			if (candidates[key] == others[i]) != ({candidates[key]: 1}.has(others[i])):
				same.append("key %d" % i)
			if (candidates[key] == others[i]) != ([candidates[key]].has(others[i])):
				same.append("element %d" % i)
		print("same as ", key, ": ", same)
	print(plain == plain, plain == with_arguments, Signal() == Signal(), plain == Signal(self, "plain"), {plain: 1}.has(plain))


func refused(base: Callable) -> void:
	var none := ""
	print(Callable(self, none), Callable.create(self, none), Callable.create(5, none))
	for count: int in [0, -1, 4294967297]:
		print(base.unbind(count) == base)
	print(base.callv([1]), base.bind(1).unbind(1).callv([2, 3]), base.callv([1, 2, 3, 4]))
	print(Callable(self, "missing").callv([]), Callable().callv([1]), Callable().is_valid())
	print(type_string.callv([TYPE_INT]), rest_of.callv([1, 2, 3]), rest_of.bind(4, 5).call(1))
	base.call_deferred(1)
	base.bind(2).unbind(1).call_deferred("deferred", "gone")


func signals(plain_object: Plain, freed_signal: Signal) -> void:
	var candidates: Dictionary[String, Signal] = {
		"empty": Signal(), "own": plain, "arguments": with_arguments, "engine": tree_exited, "object": plain_object.changed,
		"missing": Signal(self, "missing"), "freed": freed_signal, "no name": Signal(self, ""),
	}
	var target := takes
	for key in candidates:
		var of := candidates[key]
		print(key, ": ", told(str(of)))
		for question in SIGNAL_QUESTIONS:
			var answer: Variant = Callable.create(of, question).call()
			print("  ", question, " ", answer != 0 if question == "get_object_id" else told(str(answer)))
		print("  ", of.is_connected(target), of.connect(target), of.connect(target), of.is_connected(target), of.has_connections())
		print("  ", told(str(of.get_connections())))
		of.emit(1)
		of.emit()
		of.disconnect(target)
		of.disconnect(target)
		print("  ", of.is_connected(target), of.has_connections(), of.get_connections())
		of.emit(2)


func connections(plain_object: Plain, freed_method: Callable) -> void:
	var of := with_arguments
	var flags := 0
	for callable: Callable in [
		Callable(), Callable(null, "x"), freed_method, freed_method.bind(1), Callable(self, "missing"), Callable(self, "missing").bind(1),
		[].push_back, Callable.create([], "nothing"), print, takes.bind(1), takes, takes.unbind(1), plain_object.three, add_to_group,
	]:
		print(told(str(callable)), " ", of.connect(callable, flags), " ", of.is_connected(callable), " ", of.get_connections().size())
		flags += 32
	for connection in of.get_connections():
		print(told(str(connection)))
		print(connection.signal == of, " ", connection.flags)
	print(emit_signal(&"with_arguments", 1, "b"))
	for connection in of.get_connections():
		of.disconnect(connection.callable)
	print(of.has_connections())
	# Counted ones are only gone after as many calls.
	print(of.connect(takes, CONNECT_REFERENCE_COUNTED), of.connect(takes, CONNECT_REFERENCE_COUNTED), of.connect(takes), of.get_connections().size())
	of.emit(5, "once")
	of.disconnect(takes)
	print(of.is_connected(takes))
	of.disconnect(takes)
	print(of.is_connected(takes))
	of.disconnect(takes)
	print(connect(&"missing", takes), is_connected(&"missing", takes), has_connections(&"missing"), has_connections(&"ready"))
	disconnect(&"missing", takes)
	disconnect(&"ready", takes)
	disconnect(&"ready", Callable())
	print(is_connected(&"ready", Callable()))


func emissions() -> void:
	print(emit_signal(&"plain"), emit_signal(&"missing"), emit_signal(&"tree_exited"), emit_signal(&"with_arguments", 1, ""))
	for count in 4:
		plain.connect(takes.unbind(count) if count else Callable(takes), CONNECT_APPEND_SOURCE_OBJECT | CONNECT_ONE_SHOT)
		print(plain.get_connections().size(), " ", told(str(plain.get_connections()[0].flags)))
		plain.emit("a", "b")
		print(plain.get_connections().size())
	plain.connect(takes, CONNECT_DEFERRED | CONNECT_APPEND_SOURCE_OBJECT)
	plain.emit("later")
	plain.disconnect(takes)
	tree_exited.connect(takes)
	print(emit_signal(&"tree_exited"))
	tree_exited.disconnect(takes)
	print(emit_signal(&"tree_exited"))
	Signal(self, "plain").emit()
	calls = PackedStringArray(Array(calls).map(told))


func no_rpc(freed_method: Callable) -> void:
	for callable: Callable in [Callable(), freed_method, print, [].push_back, print.bind(1), print.unbind(2), Callable(null, "x")]:
		fail_rpc(callable)
		fail_rpc_id(callable)


func fail_rpc(callable: Callable) -> void:
	callable.rpc(1)


func fail_rpc_id(callable: Callable) -> void:
	callable.rpc_id(1)
