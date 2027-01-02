extends RefCounted
## Patterns made at random, always the same ones.

const Show = preload("show.gd")
const STEPS := ["numbers", "ranges", "weights", "patterns"]
const ATOMS := [
	"a", "b", "c", "ab", ".", "\\w", "\\d", "[ab]", "[^a]", "\\b", "^", "$", "\\1", "\\2", "(?1)", "\\s", "1", "[a-c1]", "\\B", "(?=a)", "(?!b)", "(?<=a)", "(?<!b)", "(?i)", "[^\\d]", "\\K",
]
const REPEATS := ["", "", "", "", "*", "+", "?", "{2}", "{1,2}", "*?", "+?", "??", "*+", "++", "{0,3}?", "{2,}"]
const OPENS := ["(", "(", "(", "(?:", "(?:", "(?>", "(?=", "(?!", "(?|", "(?<=", "(?<!", "(?i:", "(?(1)", "(?(?=a)"]
const COUNT := 1500

var random := RandomNumberGenerator.new()


func numbers() -> void:
	print(random.seed != 0, RandomNumberGenerator.new().randi() != RandomNumberGenerator.new().randi())
	for start in [0, 1, -1, 26, 9223372036854775807, 1.9]:
		random.seed = start
		print(random.seed, " ", random.state, " ", random.randi(), " ", random.state)
		random.state = start
		print(random.seed, " ", random.state, " ", random.randi(), " ", random.randi())
		var out := PackedStringArray()
		for at in 2000:
			out.append(String.num_scientific(random.randf() if at % 2 else random.randfn()))
		print(hash(out), " ", out.slice(0, 8))
	random.seed = 5
	var saved := random.state
	var first := random.randf()
	random.state = saved
	print(first == random.randf(), random.get_seed(), random.get_state())
	random.set_seed(6)
	random.set_state(7)
	print(random.seed, random.state)
	random.randomize()
	print(random.seed != 6)
	for property in random.get_property_list():
		print(property.name, " ", property.type, " ", property.usage)


func ranges() -> void:
	random.seed = 3
	for pair in [[0, 1], [1, 10], [10, 1], [-5, 5], [7, 7], [-2147483648, 2147483647], [0, 4294967296], [0.5, 2.9], [1e10, 1e-10], [INF, 0], [0, 0]]:
		print(pair, " ", random.randi_range(pair[0], pair[1]), " ", random.randf_range(pair[0], pair[1]), " ", random.randfn(pair[0], pair[1]), " ", random.randfn(pair[0]))
	var sum := 0.0
	for at in 2000:
		sum += random.randf_range(-3, 4) + random.randfn(1, 0.1)
	print(String.num_scientific(sum))


func weights() -> void:
	random.seed = 4
	for given: Variant in [[1, 2, 3], [0, 1, 0], [0.5], [0, 0], PackedFloat32Array([5, 1])]:
		var out := []
		for at in 20:
			out.append(random.rand_weighted(given))
		print(given, out)
	print(random.rand_weighted([]))
	print(random.rand_weighted([1, -0.5, 2]))


func patterns() -> void:
	random.seed = 26
	for at in COUNT:
		var pattern := "(a|b)?" + alternatives(3) if at % 3 else alternatives(3)
		var regex := RegEx.create_from_string(pattern, false)
		if not regex.is_valid():
			print(pattern, " no")
			continue
		var out := PackedStringArray()
		for subject in ["abcab1", "aabba B1 a", "ba\nab"]:
			out.append(Show.found(regex, subject))
		print(pattern, " ", " / ".join(out), " ", var_to_str(regex.sub("abab1b", "<$0>", true)))


func pick(from: Array) -> String:
	return from[random.randi() % from.size()]


func alternatives(depth: int) -> String:
	var out := sequence(depth)
	while random.randi() % 3 == 0:
		out += "|" + sequence(depth)
	return out


func sequence(depth: int) -> String:
	var out := ""
	for at in random.randi() % 4:
		if depth and random.randi() % 3 == 0:
			var open := pick(OPENS)
			out += open + (sequence(depth - 1) + "|" + sequence(depth - 1) if open.begins_with("(?(") else alternatives(depth - 1)) + ")"
		else:
			out += pick(ATOMS)
		out += pick(REPEATS)
	return out
