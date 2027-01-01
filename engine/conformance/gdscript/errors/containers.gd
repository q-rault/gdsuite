# Errors of arrays and dictionaries, which don't end the function.
func each(calls: Array):
	for f in calls:
		print("-> ", f.call())


func arrays(text):
	var typed: Array[int] = [1, 2]
	var nodes: Array[Node] = []
	var fixed := [1, 2]
	fixed.make_read_only()
	each([
		func(): typed.append(text),
		func(): typed.push_front(text),
		func(): typed.append(2.9),
		func(): typed.append_array([3, text, 4]),
		func(): return typed.insert(0, text),
		func(): return typed.insert(9, 1),
		func(): return typed.insert(-1, 7),
		func(): typed.fill(text),
		func(): typed.erase(text),
		func(): return typed.find(text),
		func(): return typed.has(text),
		func(): return typed.count(text),
		func(): typed.set(0, text),
		func(): return typed,
		func(): nodes.append(RefCounted.new()),
		func(): nodes.append(1),
		func(): nodes.append(null),
		func(): return nodes,
		func(): typed.remove_at(9),
		func(): return typed.pop_at(9),
		func(): return [].pop_at(0),
		func(): return [].pop_back(),
		func(): return [].front(),
		func(): return [].back(),
		func(): return [].pick_random(),
		func(): return [].max(),
		func(): return typed.get(9),
		func(): return typed.get(-1),
		func(): return [1, 2, 3].slice(2, 1),
		func(): fixed.append(1),
		func(): fixed.clear(),
		func(): return fixed.resize(1),
		func(): return fixed.pop_back(),
		func(): return fixed.insert(0, 1),
		func(): fixed.sort(),
		func(): fixed[0] = 1,
		func(): return fixed,
		func(): return [1].map(func(): return 1),
		func(): return [1, 2].filter(func(s: String): return s),
		func(): return [1, 2].reduce(func(a): return a),
		func(): return [1].any(Callable()),
		func(): return [1].all(text.missing),
	])


func dictionaries(text, one):
	var typed: Dictionary[String, int] = {"a": 1}
	var fixed := {"a": 1}
	fixed.make_read_only()
	each([
		func(): typed[one] = 1,
		func(): typed["b"] = text,
		func(): typed.b = text,
		func(): return typed.set("b", text),
		func(): return typed.has(one),
		func(): return typed.get(one),
		func(): return typed.get(one, 5),
		func(): return typed.erase(one),
		func(): return typed.get_or_add("c", text),
		func(): typed.merge({"d": text}),
		func(): typed.merge({"e": 5}),
		func(): return typed,
		func(): fixed.a = 2,
		func(): fixed["a"] = 2,
		func(): fixed.clear(),
		func(): return fixed.erase("a"),
		func(): fixed.merge({}),
		func(): return fixed,
	])


func literals(text):
	var list: Array[int] = [1, text, 3]
	print(list)
	var dict: Dictionary[String, int] = {"a": text, "b": 2}
	print(dict)


func zero(n):
	print(posmod(1, n))


func test():
	arrays("text")
	dictionaries("text", 1)
	literals("text")
	push_error("an error ", 1)
	push_warning("a warning ", 2)
	printerr("to stderr")
	zero(0)
