extends Node
## The methods that methods.gd leaves out, static ones, formats, conversions and paths.

const TEXTS = preload("res://methods.gd").TEXTS
const FORMATS: Array[String] = [
	"%d", "%5d|", "%-5d|", "%05d|", "%+d", "%+05d|", "%x", "%X", "%o", "%08x", "%ud", "%ux", "%uo", "%f", "%.2f", "%8.3f|", "%-8.1f|",
	"%08.2f|", "%+.0f", "%+08.1f|", "%.15f", "%s", "%10s|", "%-10s|", "%c", "%3c|", "%-3c|", "%v", "%.1v", "%7.2v|", "%-7.1v|",
	"%07.2v|", "%%", "%5%", "%q", "%", "%5", "%1.2.3f", "%-05d|", "%+5d|", "%+-6d|",
]
const PATHS: Array[String] = [
	"", "/", ".", "..", "a", "/root/Main/Player", "../Sibling", "A//B/", "a/b:position:x", ":position:x", "/root:a", "%Unique/Child",
	"a:", "a::b", ":", "a/b:c/d", "a:b:",
]

var lines: PackedStringArray = []
var title := "A {name} {text}"


func _ready() -> void:
	statics()
	formats()
	replacements()
	conversions()
	paths()
	buffers()
	refused()
	print("\n".join(lines))
	get_tree().quit()


func show(what: String, result: Variant) -> void:
	lines.append("%d %s %s" % [lines.size(), what, var_to_str(result).c_escape()])


func statics() -> void:
	for n: float in [0.0, 1.0, -1.5, 0.1, 1.0 / 3, 123456.789, 1e15, 1e16, -1e-5, 5e-324, 1.7976931348623157e308, 100000.0, 0.1 + 0.2,
			INF, -INF, NAN]:
		show("num", String.num(n))
		show("num_scientific", String.num_scientific(n))
		for decimals: int in [0, 1, 3, 15, -1, -5]:
			show("num", String.num(n, decimals))
	for n: int in [0, 1, -1, 255, -255, 1023, 1024, 1025, 99999, 102400, 1048577, 5368709120, 1 << 40, 1 << 50, 1 << 60,
			9223372036854775807, -9223372036854775807 - 1]:
		show("num_int64", String.num_int64(n))
		show("num_uint64", String.num_uint64(n))
		show("humanize_size", String.humanize_size(n))
		for base: int in [2, 8, 16, 36, 1, 37, 0, -2]:
			show("num_int64", String.num_int64(n, base))
			show("num_int64", String.num_int64(n, base, true))
			show("num_uint64", String.num_uint64(n, base, true))
	for code: int in [65, 0xE9, 0x20AC, 0x1F389, 0, 0xD800, 0x110000, -1]:
		show("chr", String.chr(code))


func formats() -> void:
	var values := [0, 7, -7, 255, -2147483649, -9223372036854775807 - 1, 65.4, 0.5, -0.0, 2.5, 1e10, INF, -INF, NAN, "x", "text", &"name",
		null, true, Vector2(1.25, -3), Vector3i(1, -20, 300), Vector4(0, INF, -0.5, 1), Color.RED, [], [1, "a"], {"k": 2}, ^"a/b"]
	for format in FORMATS:
		for value: Variant in values:
			if typeof(value) == TYPE_ARRAY or formatted(format, value):
				var given: Array = [value]
				if formatted(format, value):
					show(format, format % given)
	show("%s %s", "%s and %s" % ["a", 2])
	show("%2$s", "%2$s %1$s %2$5s|" % ["a", "b"])
	show("%*d", "%*d|%-*d|%.*f" % [5, 42, 6, 7, 2, 1.23456])
	show("%ud %d", "%ud %d" % [-1, -2])
	show("%s", "%s" % 5)
	show("%s", "%s" % {"a": 1})
	show("%d%%", "%d%%" % 50)
	show("%s", &"name %s" % "x")


## Whether Godot accepts the value: an error ends the function.
func formatted(format: String, value: Variant) -> bool:
	var kind := format.replace("%%", "").trim_suffix("|").right(1)
	if format in ["%%", "%5%", "%q", "%", "%5", "%1.2.3f"]:
		return false
	match kind:
		"v":
			return typeof(value) in [TYPE_VECTOR2, TYPE_VECTOR3I, TYPE_VECTOR4]
		"s":
			return true
		"c":
			return typeof(value) in [TYPE_INT, TYPE_FLOAT] and is_finite(value) and value > 0 and value < 1000 or value is String and value.length() == 1
	return typeof(value) in [TYPE_INT, TYPE_FLOAT] and (kind == "f" or is_finite(value))


func replacements() -> void:
	show("format", "{0} {1} {0} {2}".format(["a", 2]))
	show("format", "{_} {_} x".format(["a", 2]))
	show("format", "Hi {name}, {age} {missing}".format({"name": "Godette", &"age": 4.5, 7: null}))
	show("format", "%0 %1".format(["a", "b"], "%_"))
	show("format", "? and ?".format(["a", "b"], "?"))
	show("format", "x".format(["a"], ""))
	show("format", "{a} {b} {0}".format([["a", 1], ["b", Vector2.ONE], ["short"], "z"]))
	show("format", "{title} {process_priority} {nothing}".format(self))
	show("format", "{a}".format(5))
	var nothing: Variant = null
	show("format", "{a}".format(nothing))
	show("format", &"{a}".format({"a": [1, "b"]}))
	show("join", ", ".join(["a", "b", "c"]))
	show("join", ", ".join([]))
	show("join", "".join(PackedStringArray(["x", "", "y"])))
	show("join", ", ".join(["only"]))
	show("join", ", ".join([1, &"b", ^"c"]))
	show("join", &"-".join(["a", "b"]))


func conversions() -> void:
	for text in TEXTS:
		show("int", int(text))
		show("float", float(text))
		show("NodePath", NodePath(text) if not text.contains("::") else ^"")
		show("char", text + char(0x41) + "b")
	for text: String in ["1e400", "-1e-400", "1e511", "1e99999", "0.1", "3.14159265358979323846", "9007199254740993", "  \t\n42", "\r42", "+-1",
			"1.7976931348623157e308", "4.9e-324", "000000000000000000000001", "12345678901234567890.5", "0.00000000000000000000012345", "1.2.3", "e5",
			"inf", "nan", "1e+5", "1e+", "-", "5e-1e2", "9223372036854775807", "9223372036854775808", "-9223372036854775809", "1-2", "0-2", "--3"]:
		show("float", text.to_float())
		show("int", text.to_int())
	show("matches", "a.b".match("a?b"))
	show("compare", ["b" < "a", "a" < "aa", "B" < "a", "é" > "z", "a" == &"a", "x" in "axb", "" in "abc", "a" + "b"])


func paths() -> void:
	for text in PATHS:
		var path := NodePath(text)
		show("path", path)
		show("is_empty", path.is_empty())
		show("is_absolute", path.is_absolute())
		show("hash", path.hash())
		show("get_name_count", path.get_name_count())
		show("get_subname_count", path.get_subname_count())
		show("get_concatenated_names", path.get_concatenated_names())
		show("get_concatenated_subnames", path.get_concatenated_subnames())
		show("get_as_property_path", path.get_as_property_path())
		for i in range(-1, 4):
			show("get_name", path.get_name(i))
			show("get_subname", path.get_subname(i))
			show("slice", path.slice(i))
			for end: int in [0, 1, 2, -1, -2, 10]:
				show("slice", path.slice(i, end))
	show("same", ^"a//b" == ^"a/b")
	show("same", NodePath("a//b") == NodePath("a/b/"))
	show("same", NodePath("/a") == NodePath("a"))


func buffers() -> void:
	for text in TEXTS:
		if text.is_empty():
			# Windows refuses it, and only Windows.
			continue
		if text.to_utf8_buffer().size() == text.length():
			for encoding: String in ["us-ascii", "ISO-8859-1", "UTF-8", "windows-1252"]:
				show(encoding, text.to_multibyte_char_buffer(encoding))
		show("UTF-8", text.to_multibyte_char_buffer("UTF-8"))
	show("nowhere", "text".to_multibyte_char_buffer("nowhere"))
	show("name", &"text".to_multibyte_char_buffer("UTF-8"))


func refused() -> void:
	var text := "text"
	for i: int in [-1, 4, 100]:
		show("unicode_at", text.unicode_at(i))
	for i: int in [5, -3, 0]:
		show("erase", text.erase(i, -1))
		show("erase", text.erase(-1, i))
	show("hex_decode", "abc".hex_decode())
	show("hex_decode", "a!".hex_decode())
	show("hex_to_int", "12g".hex_to_int())
	show("hex_to_int", "-8000000000000000".hex_to_int())
	show("hex_to_int", "-8000000000000001".hex_to_int())
	show("hex_to_int", "7fffffffffffffff".hex_to_int())
	show("bin_to_int", ("1" + "0".repeat(63)).bin_to_int())
	show("bin_to_int", ("-1" + "0".repeat(63)).bin_to_int())
	show("bin_to_int", "102".bin_to_int())
	show("repeat", text.repeat(-3))
	show("xml_unescape", "&#99999999999999999999;&#55;&#;&#x;&#xg;&gt&".xml_unescape())
	show("uri_decode", "%ff%C3%A9%E3%81x%F0%9F%8E%89%00after".uri_decode())
	show("uri_decode", "%ED%A0%80 %C0%80 %F5%80%80%80 %E3%41 %F0%9F%41 %E3".uri_decode())
	for format: String in ["%", "%5", "%q", "%1.2.3f", "%d %d", "%d", "%v", "%c", "%*d", "%2$d"]:
		for value: Variant in ["text", 3, -1, 0xD800, 0x110000, [], Vector2.ONE, null]:
			wrong(format, value)
	for code: int in [0, -1, 0xD800, 0x110000]:
		wrong_character(code)
	show("end", text)


func wrong(format: String, value: Variant) -> void:
	show(format, format % [value])


func wrong_character(code: int) -> void:
	show("char", char(code))
