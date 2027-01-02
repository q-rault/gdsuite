extends RefCounted
## JSON: its texts, its errors and its resources.

const T := "user://t"
const STEPS := [
	"texts", "numbers", "indented", "order", "keys", "others", "circular", "deep", "parsing", "wrong", "object", "resources", "saving",
	"bad_resource",
]


func texts() -> void:
	for value: Variant in [
		null, true, false, 0, -5, 9223372036854775807, "", "a\"b\\c/d\n\t\r\b\f\v é😀'", &"name", ^"a/b:c", [], {}, [[]], [{}], {"a": []},
		[1, "a", null, 2.5], {"a": 1, "b": [1, 2]}, char(1) + char(31) + char(127),
	]:
		print(JSON.stringify(value))


func numbers() -> void:
	for n: float in [
		0.0, -0.0, 1.0, 1.5, 0.1, 0.1 + 0.2, 1.0 / 3.0, 100.0, 1e15, 1e16, 1e17, 123456789012345678.0, 1e22, 1e100, 1e-5, 1.5e-7, 1e-14, 1e-15, 1e-16, 1e-20, 1e-100, 1e-320,
		1.7976931348623157e308, INF, -INF, NAN, NAN, PI, -PI * 1e10, 99999.99999, 0.00012345678901234567, 16777217.0, 3.0000000000000004, 1000.0, 999.9999999999999,
	]:
		print(JSON.stringify(n), " ", JSON.stringify(n, "", true, true), " ", JSON.stringify([n], "", false, false))


func indented() -> void:
	var value: Variant = {"b": [1, [2, 3], {}], "a": {"d": [], "c": {"x": null}}}
	for indent: String in ["", " ", "\t", "--", "\n"]:
		print(JSON.stringify(value, indent))
		print(JSON.stringify(value, indent, false))


func order() -> void:
	var value := {"b": 1, "a": 2, "B": 3, "é": 4, "": 5, "a10": 6, "a2": 7, 3: 8, 1: 9, 2.5: 10, true: 11, null: 12, &"ab": 13, ^"x": 14, Vector2(1, 2): 15}
	print(JSON.stringify(value))
	print(JSON.stringify(value, "", false))
	print(value.keys())


func keys() -> void:
	print(JSON.stringify({1: 1, 1.0: 2, "1": 3, null: 4, [1]: 5, {"a": 1}: 6, "q\"": 7, Color.RED: 8}))


func others() -> void:
	for value: Variant in [
		Vector2(1, 2), Vector3i(1, 2, 3), Color(1, 0.5, 0), Rect2(1, 2, 3, 4), Basis.IDENTITY, Transform2D.IDENTITY, PackedByteArray([1, 2]), PackedInt32Array([1, 2]), PackedInt64Array([1, 2]),
		PackedFloat32Array([0.1, 1]), PackedFloat64Array([0.1, 1]), PackedStringArray(["a", "b"]), PackedVector2Array([Vector2(1, 2)]), PackedColorArray([Color.RED]), PackedInt32Array(),
		PackedByteArray(), RID(), Callable(), Signal(), [Vector2(1, 2)], {"a": PackedInt32Array([1])},
	]:
		print(JSON.stringify(value), JSON.stringify(value, " "))


func circular() -> void:
	var list := [1]
	list.append(list)
	print(JSON.stringify(list))
	list.clear()
	var dict := {"a": 1}
	dict["b"] = {"c": dict}
	print(JSON.stringify(dict, " "))
	dict.clear()
	var twice := [1]
	print(JSON.stringify([twice, twice]))


func deep() -> void:
	var list := []
	var text := ""
	for i in 1100:
		list = [list]
		text += "["
	print(JSON.stringify(list).length(), " ", JSON.stringify(list, " ").length())
	var json := JSON.new()
	print(json.parse(text), json.get_error_message())
	print(json.parse("[".repeat(512) + "]".repeat(512)), json.parse("[".repeat(513) + "]".repeat(513)))
	print(json.parse("{\"a\":".repeat(600) + "1" + "}".repeat(600)))
	while not list.is_empty():
		list = list[0]


func parsing() -> void:
	for source: String in [
		"null", "true", "false", "1", "-1", "1.5", "1e3", "1E+3", "-1.5e-3", "0123", "1.", ".5", "\"a\"", "\"\\\"\\\\\\/\\b\\f\\n\\r\\t\"", "\"\\u00e9\\ud83d\\ude00\"", "\"é😀\"", "[]", "[1,2]",
		"[1,]", "{}", "{\"a\":1}", "{\"a\":1,}", "{\"a\":1,\"a\":2}", " [ 1 , 2 ] ", "\n\n{\n\"a\"\n:\n1\n}\n", "[1e]", "[1.5e]", "1.5e", "12345678901234567890", "1e400", "-1e400", "[true,false,null]", "\"a\nb\"", "\t1", "1\r\n", "-0",
		"[[[1]]]", "{\"a\":{\"b\":[{}]}}", "\"\\u0041\"", "0.1", "0.30000000000000004", "123456789012345678", "1 ", "\"\\u001f\"",
	]:
		var json := JSON.new()
		print(source.c_escape(), " -> ", json.parse(source), " ", type_string(typeof(json.data)), " ", var_to_str(json.data), " ", json.get_error_line(), json.get_error_message())
		print(var_to_str(JSON.parse_string(source)))


func wrong() -> void:
	var json := JSON.new()
	for source: String in [
		"", " ", "\n\n", "nul", "True", "a1", "?", "é", "+1", "-", "-a", "[-]", "[-", "'a'", "\"a", "\"a\\", "\"\\x\"", "\"\\u12\"", "\"\\u12", "\"\\ud800\"", "\"\\ud800x\"", "\"\\ud800\\u0041\"", "\"\\udc00\"", "\"\\ud800\\u12",
		"[", "[1", "[1 2]", "[1,,2]", "[,1]", "]", "}", ":", ",", "{", "{1:2}", "{\"a\"", "{\"a\"}", "{\"a\" 1}", "{\"a\":", "{\"a\":}", "{\"a\":1", "{\"a\":1 \"b\":2}", "{\"a\":1,", "{,}", "{\"a\":1]", "[1}", "1 2", "1]", "[1] x", "{} {}", "\"a\" \"b\"",
		"1\n2", "[1,\n\n2\n3]", "{\n\"a\": 1,\n\"b\"\n 2}", "[\"a\nb\" 1]", "1 ?", "[1,2]]", "\"\\ud800\\", "nan", "[1 ?", "{\"a\" ?", "{?", "[", "{\"a\":1}\n\n?",
	]:
		print(source.c_escape(), " -> ", json.parse(source), " ", json.get_error_line(), " ", json.get_error_message(), " ", json.data)
		print(JSON.parse_string(source))


func object() -> void:
	var json := JSON.new()
	print(json.get_class(), " ", json.is_class("Resource"), " ", json.data, "|", json.get_parsed_text(), "|", json.get_error_line(), "|", json.get_error_message(), "|")
	print(json.parse("[1]", true), json.get_parsed_text(), json.data)
	print(json.parse("[2"), json.get_parsed_text(), json.data, json.get_error_message())
	print(json.parse("[3]"), json.get_parsed_text(), json.data, json.get_error_line(), json.get_error_message())
	print(json.parse("[4] 5", true), json.get_parsed_text(), json.data, json.get_error_line(), json.get_error_message())
	json.data = {"a": 1}
	print(json.data, "|", json.get_parsed_text(), "|", json.get_data())
	json.set_data(Vector2(1, 2))
	print(json.get("data"))
	json.set("data", [1])
	print(json.data)
	var list := [1]
	json.data = list
	list.append(2)
	print(json.data)
	var copy: JSON = json.duplicate()
	list.append(3)
	print(copy.data, json.data, copy.get_parsed_text())


func resources() -> void:
	var json: JSON = load("res://good.json")
	print(json.get_class(), " ", json.resource_path, " ", json.data, " [", json.get_parsed_text(), "]")
	print(load("res://good.json") == json, ResourceLoader.exists("res://good.json"), ResourceLoader.exists("res://good.json", "JSON"))
	print(ResourceLoader.load("res://good.json", "JSON") == json, ResourceLoader.load("res://good.json", "", ResourceLoader.CACHE_MODE_IGNORE) == json)
	print(JSON.parse_string(FileAccess.get_file_as_string("res://good.json")))


func saving() -> void:
	var json := JSON.new()
	json.data = {"b": [1, 0.1, 1.0 / 3], "a": Vector2(1, 2)}
	print(ResourceSaver.get_recognized_extensions(json))
	print(ResourceSaver.save(json, T + "/a.json"))
	print(FileAccess.get_file_as_string(T + "/a.json"))
	json.parse("[1,   2]", true)
	print(ResourceSaver.save(json, T + "/b.json"), FileAccess.get_file_as_string(T + "/b.json"))
	var again: JSON = load(T + "/b.json")
	print(again.data, again.resource_path)
	print(ResourceSaver.save(json, T + "/none/b.json"))
	for path: String in ["/a.tres", "/a.res"]:
		print(ResourceSaver.save(json, T + path))
		print((load(T + path) as JSON).data)


func bad_resource() -> void:
	print(load("res://bad.json"))
	print(load("res://none.json"))
