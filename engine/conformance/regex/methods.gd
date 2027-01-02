extends RefCounted
## The methods of both classes, with their wrong uses.

const STEPS := [
	"compile", "search", "search_all", "sub", "replacements", "wrong_replacements", "matches",
	"empty_match", "invalid", "offsets", "classes", "long_texts",
]


func compile() -> void:
	var regex := RegEx.new()
	print(regex.is_valid(), var_to_str(regex.get_pattern()))
	print(regex.compile("(?<a>x)|(?<b>y)|(z)"), regex.is_valid(), regex.get_pattern())
	print(regex.get_group_count(), regex.get_names())
	regex.clear()
	print(regex.is_valid(), regex.get_pattern())
	print(regex.compile("a("), regex.is_valid(), regex.get_pattern())
	print(regex.compile("a)", false), regex.is_valid(), regex.get_pattern())
	print(regex.compile(""), regex.is_valid(), var_to_str(regex.get_pattern()))
	print(regex.compile(&"name"), regex.get_pattern())
	var made := RegEx.create_from_string("b+")
	print(made.is_valid(), made.get_pattern(), made.get_class(), made is RefCounted)
	made = RegEx.create_from_string("b(", false)
	print(made.is_valid(), made.get_pattern())
	made = RegEx.create_from_string("é(")
	print(made.is_valid(), made.get_pattern())


func search() -> void:
	var regex := RegEx.create_from_string("(?<digit>[0-9])(?<letter>[a-z])?")
	var subject := "a1b 2 3c"
	for at in [0, 1, 2, 4, 5, 7, 8, 9, 100]:
		for end in [-5, -1, 0, 1, 2, 5, 8, 9, 100]:
			var found := regex.search(subject, at, end)
			if found:
				print(at, " ", end, " ", found.get_start(), found.get_end(), found.strings, found.names, found.subject)
			else:
				print(at, " ", end, " ", found)
	print(regex.search("none"))
	var wide := RegEx.create_from_string("b").search("é😀b")
	print(wide.get_start(), wide.get_end(), wide.get_string())


func search_all() -> void:
	var regex := RegEx.create_from_string("a*")
	var found := regex.search_all("baac")
	print(found.size(), found.is_typed(), found.get_typed_class_name(), found.get_typed_builtin())
	for one in found:
		print(one.get_start(), one.get_end(), one.get_string())
	for at in [0, 1, 2, 4, 5]:
		for end in [-1, 0, 2, 3, 4, 9]:
			var places := []
			for one in regex.search_all("baac", at, end):
				places.append([one.get_start(), one.get_end()])
			print(at, end, places)
	found = RegEx.create_from_string("x").search_all("baac")
	print(found, found.is_typed())
	# Each search starts again: what is before stays visible.
	for one in RegEx.create_from_string("(?<=a)b|^c|\\Gd").search_all("abcd d"):
		print(one.get_start(), one.get_string())


func sub() -> void:
	var regex := RegEx.create_from_string("(?<first>[a-z])([0-9])?")
	var subject := "a1 b c3"
	for all in [false, true]:
		for at in [0, 1, 3, 6, 7]:
			for end in [-1, 0, 2, 4, 7, 20]:
				print(all, at, end, "|", regex.sub(subject, "<$1>", all, at, end), "|")
	print(regex.sub("", "x"), "|", regex.sub("  ", "x", true), "|")
	for pattern in ["", "b*", "$", "^", "(?<=a)", "\\b", "a|", "(?m)^", "(?m)$"]:
		var empty := RegEx.create_from_string(pattern)
		print(pattern, " ", var_to_str(empty.sub("aab ba\nb", "-", true)), var_to_str(empty.sub("aab", "-")))


func replacements() -> void:
	var regex := RegEx.create_from_string("(?<first>[a-z])(?<second>[0-9])?(!)?")
	for by in [
		"$0", "$1", "${1}", "$1x", "${1}0", "$first", "${first}", "$first!", "$second", "[$2]", "[$3]",
		"$$", "$$1", "\\1", "\\n", "\\", "$1$2$3", "$01", "$03", "${first}${second}", "é😀$0", "$&", "$`", "$'", "$_",
		"$1-$1", "${2}", "$*MARK", "${*MARK}", "${0}", "$00", "$<first>", "$<1>",
	]:
		print(by, " ", regex.sub("a1! b c", by), "|", regex.sub("a1! b c", by, true))


func wrong_replacements() -> void:
	var regex := RegEx.create_from_string("(?<first>[a-z])([0-9])?")
	for by in [
		"$", "a$", "$4", "${4}", "$first1", "${first", "${first!}", "${", "${}", "$ ", "$-", "$é", "${1", "${1:-x}",
		"${1:+a:b}", "$99999999999", "$65536", "${nothing}", "<$nothing>", "$*", "$*mark", "${*mark}", "${*MARK", "$10",
		"${1x}", "$+", "$<first", "$<>", "${ 1}", "${1 }",
	]:
		print(by, " ", regex.sub("a1 b c", by), "|")
		print(by, " ", regex.sub("12", by, true), "|")


func matches() -> void:
	var found := RegEx.create_from_string("(?<a>x)?(?<b>y)(z)?").search("-yz")
	print(found.get_subject(), found.get_group_count(), found.get_names(), found.get_strings())
	print(found.subject, found.names, found.strings, typeof(found.strings), typeof(found.get_strings()))
	for name in [0, 1, 2, 3, 4, -1, -5, "a", "b", &"b", "c", "", 1.9, 2.0, null, [], true, 4294967298, Vector2.ZERO]:
		print(name, " ", var_to_str(found.get_string(name)), found.get_start(name), " ", found.get_end(name))
	print(found.get_class(), found is RefCounted, found.get("subject"), found.get("names"))
	var twice := RegEx.create_from_string("(?|(?<a>x)|(?<a>y))").search("y")
	print(twice.names, twice.strings)
	var back := RegEx.create_from_string("(?=ab\\K)")
	print(back.is_valid())
	var kept := RegEx.create_from_string("ab\\Kc").search("abc")
	print(kept.get_start(), kept.get_end(), kept.get_string())


func empty_match() -> void:
	var found := RegExMatch.new()
	print(var_to_str(found.subject), found.names, found.strings, found.get_group_count())
	print(var_to_str(found.get_string()), found.get_start(), found.get_end(), found.get_start("a"))


func invalid() -> void:
	var regex := RegEx.new()
	print(regex.get_group_count())
	print(regex.get_names())
	print(regex.search("a"))
	print(regex.search_all("a"))
	print(regex.sub("a", "b"), "|")
	print(regex.search("a", -1))
	print(regex.search_all("a", -1))
	print(regex.sub("a", "b", true, -1), "|")
	regex.compile("[", false)
	print(regex.search("a"))


func offsets() -> void:
	var regex := RegEx.create_from_string("a")
	print(regex.search("a", -1))
	print(regex.search_all("a", -2).is_typed())
	print(regex.sub("a", "b", false, -3), "|")
	# A constant is made a whole number earlier, in another way.
	var far := 1e10
	print(regex.search("a", far))
	print(regex.search("a", 0, far) != null)
	print(regex.search("a", 4294967296) != null, regex.search("a", 0, 4294967296) != null)
	print(regex.search("a", 1.9), regex.search("aa", 1.9).get_start())


func classes() -> void:
	for name in ["RegEx", "RegExMatch"]:
		print(ClassDB.class_exists(name), ClassDB.can_instantiate(name), ClassDB.get_parent_class(name))
		var made: Object = ClassDB.instantiate(name)
		print(made.get_class(), made.is_class("RefCounted"), made.has_method("search"), made.has_method("get_string"))
		for property in made.get_property_list():
			print(property.name, " ", property.type, " ", property.usage, " ", property.hint_string)
	var regex: Variant = RegEx.create_from_string("a")
	print(regex.call("search", "ba").get_start())
	print("search" in regex, "subject" in regex.search("a"))


func long_texts() -> void:
	var subject := "ab ".repeat(20000)
	var regex := RegEx.create_from_string("\\w+")
	print(regex.search_all(subject).size(), " ", regex.sub(subject, "x", true).length())
	print(RegEx.create_from_string("(a|b| )*$").search(subject).get_end())
	print(RegEx.create_from_string("(?:a|b| )*+$").search(subject).get_end())
	print(RegEx.create_from_string(".*c").search(subject.left(1000)))
