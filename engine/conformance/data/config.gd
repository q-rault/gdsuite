extends RefCounted
## ConfigFile, and the reading of values from text with its errors.

const Held = preload("held.gd")
const T := "user://t"
const STEPS := [
	"values", "missing", "removing", "order", "texts", "names", "saving", "encrypted", "wrong_keys", "no_file",
	"parsing", "wrong", "wrong_files", "raw", "objects",
]


func show(config: ConfigFile) -> void:
	for section in config.get_sections():
		for key in config.get_section_keys(section):
			var value: Variant = config.get_value(section, key)
			print("  [", section, "] ", key, " = ", type_string(typeof(value)), " ", var_to_str(value))


func filled() -> ConfigFile:
	var config := ConfigFile.new()
	config.set_value("player", "name", "Zoé \"the\" 1\\2")
	config.set_value("player", "score", 12)
	config.set_value("player", "ratio", 0.1)
	config.set_value("player", "at", Vector2(1, -2.5))
	config.set_value("other", "list", [1, "a", {"b": &"c", 2: ^"d/e:f"}])
	config.set_value("other", "lines", "a\nb\tc")
	config.set_value("", "first", true)
	config.set_value("other", "color", Color.RED)
	config.set_value("other", "bytes", PackedByteArray([1, 2, 255]))
	config.set_value("other", "words", PackedStringArray(["a", "b c"]))
	config.set_value("other", "basis", Basis.from_euler(Vector3(0.1, 0.2, 0.3)))
	config.set_value("other", "numbers", [INF, -INF, NAN, -0.0, 1e300, 1e-300, 9223372036854775807])
	var typed: Array[int] = [1, 2]
	config.set_value("other", "typed", typed)
	var pairs: Dictionary[String, Vector2i] = {"a": Vector2i(1, 2)}
	config.set_value("other", "pairs", pairs)
	return config


func values() -> void:
	var config := filled()
	print(config.get_class(), " ", config.is_class("RefCounted"))
	show(config)
	print(config.get_sections(), type_string(typeof(config.get_sections())))
	print(config.get_section_keys("player"))
	print(config.has_section("player"), config.has_section("none"), config.has_section(""))
	print(config.has_section_key("player", "name"), config.has_section_key("player", "none"), config.has_section_key("none", "name"))
	print(config.get_value("player", "none", 5), config.get_value("none", "none", "x"), config.get_value("player", "score", 5))
	# An array is the same one, not a copy.
	var list: Array = config.get_value("other", "list")
	list.append("more")
	print(config.get_value("other", "list"))
	config.set_value("player", "score", "changed")
	print(config.get_section_keys("player"), config.get_value("player", "score"))
	config.set_value(&"name", &"key", 1)
	print(config.get_value("name", "key"))
	config.clear()
	print(config.get_sections(), "|", config.encode_to_text(), "|")


func missing() -> void:
	var config := filled()
	print(config.get_value("player", "none"))
	print(config.get_value("none", "none", null))
	print(config.get_section_keys("none"))
	config.erase_section("none")
	config.erase_section_key("none", "a")
	config.erase_section_key("player", "a")
	config.set_value("none", "none", null)
	config.set_value("player", "none", null)
	print(config.get_sections())


func removing() -> void:
	var config := filled()
	config.erase_section_key("player", "score")
	print(config.get_section_keys("player"))
	config.set_value("player", "name", null)
	config.erase_section_key("player", "at")
	print(config.get_section_keys("player"))
	config.erase_section_key("player", "ratio")
	print(config.get_sections())
	config.erase_section("")
	print(config.get_sections())
	config.set_value("player", "score", 1)
	print(config.get_sections())


func order() -> void:
	var config := ConfigFile.new()
	for section: String in ["z", "a", "", "m", "a"]:
		for key: String in ["2", "1"]:
			config.set_value(section, key, section + key)
	print(config.encode_to_text())


func texts() -> void:
	print(filled().encode_to_text())
	var again := ConfigFile.new()
	print(again.parse(filled().encode_to_text()))
	show(again)
	print(again.encode_to_text() == filled().encode_to_text())


func names() -> void:
	var config := ConfigFile.new()
	for name: String in ["a b", "a=b", "a;b", "é", "a\"b", "a\\b", "a/b.c", "[x]", "", "tab\t", "line\nx", "😀"]:
		config.set_value("s" + name, name, name)
	print(config.encode_to_text())
	print(config.save(T + "/names"))
	print(FileAccess.get_file_as_string(T + "/names"))
	for way: String in ["load", "parse"]:
		var again := ConfigFile.new()
		print(again.call(way, T + "/names" if way == "load" else config.encode_to_text()))
		for section in again.get_sections():
			print(section.c_escape(), " ", str(again.get_section_keys(section)).c_escape())


func saving() -> void:
	var config := filled()
	print(config.save(T + "/a.cfg"))
	print(FileAccess.get_file_as_string(T + "/a.cfg"))
	var again := ConfigFile.new()
	again.set_value("before", "kept", 1)
	again.set_value("player", "name", "old")
	print(again.load(T + "/a.cfg"))
	show(again)
	print(ConfigFile.new().save(T + "/empty.cfg"), FileAccess.get_file_as_bytes(T + "/empty.cfg").size())
	print(again.load(T + "/empty.cfg"), again.get_sections())


func encrypted() -> void:
	var config := filled()
	var key := PackedByteArray()
	key.resize(32)
	key.fill(7)
	print(config.save_encrypted(T + "/key.cfg", key), config.save_encrypted_pass(T + "/pass.cfg", "pässword"))
	print(FileAccess.get_file_as_bytes(T + "/key.cfg").slice(0, 28).hex_encode())
	var again := ConfigFile.new()
	print(again.load_encrypted(T + "/key.cfg", key), again.encode_to_text() == config.encode_to_text())
	again.clear()
	print(again.load_encrypted_pass(T + "/pass.cfg", "pässword"), again.encode_to_text() == config.encode_to_text())
	var file := FileAccess.open_encrypted_with_pass(T + "/pass.cfg", FileAccess.READ, "pässword")
	print(file.get_as_text() == config.encode_to_text())


func wrong_keys() -> void:
	var config := filled()
	var key := PackedByteArray([1, 2, 3])
	print(config.save_encrypted(T + "/short.cfg", key), FileAccess.get_file_as_bytes(T + "/short.cfg").size())
	print(config.load_encrypted(T + "/key.cfg", key))
	key.resize(32)
	print(config.load_encrypted(T + "/key.cfg", key))
	print(config.load_encrypted_pass(T + "/pass.cfg", "other"))
	print(config.load_encrypted_pass(T + "/a.cfg", "other"))


func no_file() -> void:
	var config := ConfigFile.new()
	print(config.load(T + "/none.cfg"), config.load("res://none.cfg"), config.load(""))
	print(config.load_encrypted(T + "/none.cfg", PackedByteArray()), config.load_encrypted_pass(T + "/none.cfg", "a"))
	print(config.save(T + "/none/a.cfg"), config.save_encrypted(T + "/none/a.cfg", PackedByteArray()))
	print(config.save_encrypted_pass(T + "/none/a.cfg", "a"))


func parsing() -> void:
	for source: String in [
		"", "\n\n", "a=1", "a=1\n", "a = 1 b = 2", "a=1;b=2\nc=3", "; comment", ";c\n[s];d\nk=v", "[s]k=1", "[ s ]\nk=1",
		"[]\nk=1", "[a]\nk=1\n[]\nl=2", "[a]\nk=1\n[a]\nl=2\nk=3", "=5", "a=null", "a=1\na=null", "a b c=1", "\"a b\"=1", "x\"a\"=1", "\"a\"x=1",
		"[a\\]b]\nk=1", "[a\\\\]\nk=1", "[a.b/c d]\nk=1", "[é]\né=\"é\"", "a=\"x\ny\"\nb=2", "a=[1,\n2,\n]\nb=1", "a={\n\"b\": 1,\n}", "a=Vector2(1,2)b=3",
		"a=#ff0000\nb=1", "a=#f00\n", "a=&\"n\"", "a=@\"n\"", "a=^\"n\"", "a=NodePath(\"n\")", "a=true", "a=inf_neg\nb=-inf\nc=nan", "a=-5.5e-3", "a=1e\nb=1", "a=1.5e\nb=1",
		"a=PackedByteArray(\"AQID\")", "a=PackedByteArray(\"AQ ==\")", "a=PackedByteArray(\"AQ\n==\")", "a=PackedByteArray(\"AQID \")",
		"a=PackedByteArray()", "a=PackedStringArray(\"a\",)", "a=Array[int]([1, 2.5])", "a=Array[Foo]([1])", "a=Array[Resource]([null])",
		"a=Dictionary[int, String]({1: \"a\"})", "a=Dictionary[Resource, Resource]({})", "a=Dictionary[Foo, int]({\"a\": 2})", "a=RID()", "a=Signal()", "a=Callable()",
		"a=\"\\u00e9\\U01f600\\ud83d\\ude00\\q\"", "  [s]  \n  k  =  1  ", "a=1]b=2", "a=1\n\tb=2",
	]:
		var config := ConfigFile.new()
		print(source.c_escape(), " -> ", config.parse(source))
		show(config)


func wrong() -> void:
	for source: String in [
		"a", "a=", "a=\n", "a=]", "a=)", "a=:", "a=,", "a=.", "a==", "a=(", "a=}", "a=?", "a=é", "a=-", "a=-x", "a=tru", "[s", "[s\\]", "[s\nk=1", "\"a", "\"a\\", "a=\"x", "a=\"\\", "a=\"\\u12\"",
		"a=\"\\u12", "a=\"\\ud800\"", "a=\"\\ud800x\"", "a=\"\\ud800\\ud800\"", "a=\"\\udc00\"", "a=\"\\ud800\\n\"", "a=&x", "a=&\"x", "\n\na=[1\n2]", "a=[", "a=[1", "a=[1,", "a=[1,?", "a=[1,]]", "a=[1 2", "a={", "a={1",
		"a={1:", "a={1:2", "a={1:2,", "a={1 2}", "a={1:2 3}", "a={:", "a={1:}", "a={?", "a={1?", "a={1:2?", "a=Vector2", "a=Vector2(", "a=Vector2(1", "a=Vector2(1)", "a=Vector2(1,2,3)", "a=Vector2(x)", "a=Vector2(1 2)",
		"a=Vector2(1,", "a=Vector2(\"1\", 2)", "a=Vector2i(1)", "a=Rect2(1)", "a=Rect2i(1)", "a=Vector3(1)", "a=Vector3i(1)", "a=Vector4(1)", "a=Vector4i(1)", "a=Transform2D(1)", "a=Plane(1)", "a=Quaternion(1)", "a=AABB(1)", "a=Basis(1)",
		"a=Transform3D(1)", "a=Projection(1)", "a=Color(1)", "a=NodePath", "a=NodePath(1", "a=NodePath(\"a\"", "a=NodePath(\"a\" 1", "a=RID", "a=RID(x", "a=RID(1", "a=Signal", "a=Signal(1", "a=Callable", "a=Callable(1",
		"a=Object", "a=Object(", "a=Object(1", "a=Object(RefCounted", "a=Object(RefCounted,", "a=Object(RefCounted,1", "a=Object(RefCounted,\"a\"", "a=Object(RefCounted,\"a\" 1", "a=Object(RefCounted,\"a\":", "a=Object(RefCounted,\"script\":null 2", "a=Object(RefCounted,?",
		"a=Object(Nothing", "a=Resource", "a=Resource(", "a=Resource(1", "a=Resource(\"a\",", "a=Resource(\"a\",1", "a=Resource(\"a\",\"b\")", "a=Resource(\"uid://a\",\"uid://b\")", "a=Resource(\"uid://a\")", "a=Resource(\"\")", "a=Resource(\"res://held.gd\"", "a=ExtResource(\"1\")", "a=SubResource(1)",
		"a=Array", "a=Array[", "a=Array[1", "a=Array[int", "a=Array[int]", "a=Array[int](", "a=Array[int](1", "a=Array[int]([1", "a=Array[int]([1]", "a=Array[int]([1] 2", "a=Array[Resource", "a=Array[Resource,", "a=Array[Resource(1", "a=Array[SubResource]([])", "a=Array[Resource(\"res://held.gd\")",
		"a=Dictionary", "a=Dictionary[", "a=Dictionary[1", "a=Dictionary[int", "a=Dictionary[int]", "a=Dictionary[int,", "a=Dictionary[int,1", "a=Dictionary[int,int", "a=Dictionary[int,int]", "a=Dictionary[int,int](", "a=Dictionary[int,int](1", "a=Dictionary[int,int]({", "a=Dictionary[int,int]({}", "a=Dictionary[int,int]({} 1",
		"a=Dictionary[Resource]", "a=Dictionary[int,Resource,", "a=PackedByteArray", "a=PackedByteArray(", "a=PackedByteArray(\"A\")", "a=PackedByteArray(\"AQID\"", "a=PackedByteArray(\"AQID\",", "a=PackedByteArray(x", "a=PackedByteArray(1,x", "a=PackedByteArray(1 2", "a=PackedByteArray(1,\"a\")", "a=PackedByteArray([",
		"a=PackedStringArray", "a=PackedStringArray(1", "a=PackedStringArray(\"a\" 1", "a=PackedStringArray(\"a\"", "a=PackedInt32Array", "a=PackedInt32Array(a", "a=PackedInt32Array(1;2\n 3)", "a=PackedVector2Array(1 2", "a=\"b\nc\" d\ne", "\"a\"[s]=1", "a[s]=?",
	]:
		var config := ConfigFile.new()
		print(source.c_escape(), " -> ", config.parse(source), " ", config.get_sections())


func wrong_files() -> void:
	for source: String in ["a=1\n\n[s]\nb=é", "\"é", "[é", "a=[1,\n\n2 3]", "a=Resource(\"é\")"]:
		var file := FileAccess.open(T + "/wrong.cfg", FileAccess.WRITE)
		file.store_string(source)
		file.close()
		var config := ConfigFile.new()
		print(config.load(T + "/wrong.cfg"), " ", config.get_sections())


func raw() -> void:
	# Bytes that aren't UTF-8, a zero, and a mark of the order of bytes.
	for bytes: PackedByteArray in [
		"é=\"é\"\n[é]\n\"é\"=1".to_utf8_buffer(), PackedByteArray([97, 61, 34, 233, 98, 34]), PackedByteArray([91, 233, 93, 10, 98, 61, 49]),
		PackedByteArray([97, 61, 49, 0, 10, 98, 61, 50]), PackedByteArray([97, 61, 34, 98, 0, 34]), PackedByteArray([239, 187, 191, 97, 61, 49]),
		"a=\"\\u00e9\"\nb=\"\\u4e00x\"\nc=\"\\U01f600\"".to_utf8_buffer(), "a=1\r\nb=\"x\r\ny\"\r\n".to_utf8_buffer(),
	]:
		var file := FileAccess.open(T + "/raw.cfg", FileAccess.WRITE)
		file.store_buffer(bytes)
		file.close()
		var config := ConfigFile.new()
		print(config.load(T + "/raw.cfg"))
		show(config)


func objects() -> void:
	var held := Held.new()
	held.number = 9
	held.inner = Resource.new()
	held.inner.resource_name = "inner"
	var config := ConfigFile.new()
	config.set_value("o", "held", held)
	config.set_value("o", "none", [null])
	config.set_value("o", "script", Held)
	print(config.encode_to_text())
	print(config.save(T + "/objects.cfg"))
	var again := ConfigFile.new()
	print(again.load(T + "/objects.cfg"))
	var found: Resource = again.get_value("o", "held")
	print(found.get_script() == Held, found.number, found.words, found.inner.resource_name, again.get_value("o", "script") == Held)
