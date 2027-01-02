extends Node
## Uses files and folders in every way. It only writes in user://t, and in the
## temporary folder of the system for the files that are removed after use.
## In a pack, it only reads what the pack holds.

const T := "user://t"
var home := OS.get_user_data_dir()
var count := 0


func _ready() -> void:
	if OS.get_cmdline_user_args()[0] == "pack":
		for step: String in ["packed", "packed_closed", "packed_folders"]:
			call(step)
		get_tree().quit()
		return
	erase(T)
	say("start", [DirAccess.make_dir_absolute(T), DirAccess.make_dir_absolute(T)])
	for step: String in [
		"numbers", "odd_numbers", "texts", "lines", "odd_lines", "csv", "bad_csv", "values", "modes", "seeking",
		"closed_read", "closed_write", "closed_seek", "closed_size", "wrong_ways", "opening", "compressed",
		"compressed_ends", "compressed_wrong", "broken", "encrypted", "encrypted_wrong", "known", "attributes", "extended",
		"temporary", "folders", "listing", "moving", "recursive", "odd_folders", "links", "drives", "project", "cases",
	]:
		print("# ", step)
		count = 0
		call(step)
	erase(T)
	say("end", [DirAccess.dir_exists_absolute(T)])
	get_tree().quit()


func say(what: String, values: Variant) -> void:
	count += 1
	print(count, " ", what, " ", str(values).replace(home, "HOME").replace(ProjectSettings.globalize_path("res://"), "PROJECT/"))


func erase(path: String) -> void:
	var folder := DirAccess.open(path)
	if folder == null:
		return
	folder.include_hidden = true
	for file in folder.get_files():
		FileAccess.set_read_only_attribute(path.path_join(file), false)
		folder.remove(file)
	for inner in folder.get_directories():
		if folder.is_link(inner):
			folder.remove(inner)
		else:
			erase(path.path_join(inner))
	DirAccess.remove_absolute(path)


func make(name: String, content: Variant) -> String:
	var path := T.path_join(name)
	var file := FileAccess.open(path, FileAccess.WRITE)
	if content is String:
		file.store_string(content)
	else:
		file.store_buffer(content)
	return path


func numbers() -> void:
	var path := T + "/numbers"
	for big: bool in [false, true]:
		var file := FileAccess.open(path, FileAccess.WRITE)
		file.big_endian = big
		say("big", [file.big_endian, file.is_big_endian(), file.get_class(), file.is_open()])
		say("store", [file.store_8(200), file.store_16(40000), file.store_32(4000000000), file.store_64(-2)])
		say("store", [file.store_half(1.5), file.store_float(0.1), file.store_double(0.1), file.store_real(0.1)])
		say("at", [file.get_position(), file.get_length(), file.get_error(), file.eof_reached()])
		file.close()
		say("bytes", FileAccess.get_file_as_bytes(path))
		file = FileAccess.open(path, FileAccess.READ)
		file.set_big_endian(big)
		say("get", [file.get_8(), file.get_16(), file.get_32(), file.get_64()])
		say("get", [file.get_half(), file.get_float(), file.get_double(), file.get_real()])
		say("at", [file.get_position(), file.get_length(), file.get_error(), file.eof_reached()])
		say("past", [file.get_8(), file.eof_reached(), file.get_error(), file.get_position()])


func odd_numbers() -> void:
	var path := T + "/odd"
	var file := FileAccess.open(path, FileAccess.WRITE)
	for n: int in [-1, 256, 70000, 1 << 40, -(1 << 40)]:
		say("store", [file.store_8(n), file.store_16(n), file.store_32(n), file.store_64(n)])
	for n: float in [INF, -INF, NAN, 1e300, 1e-300, -0.0, 65504.0, 65520.0, 1e-5]:
		say("store", [file.store_half(n), file.store_float(n), file.store_double(n)])
	file.flush()
	say("bytes", FileAccess.get_file_as_bytes(path))
	file = FileAccess.open(make("short", PackedByteArray([1, 2, 3])), FileAccess.READ)
	say("short", [file.get_16(), file.get_32(), file.eof_reached(), file.get_64(), file.get_float()])
	say("buffer", [file.get_buffer(0), file.get_buffer(4)])
	file.seek(0)
	say("buffer", [file.eof_reached(), file.get_buffer(2), file.get_buffer(20), file.get_error()])
	say("negative", file.get_buffer(-1))


func texts() -> void:
	var path := T + "/texts"
	var file := FileAccess.open(path, FileAccess.WRITE)
	say("store", [file.store_string(""), file.store_string("a é\n"), file.store_line(""), file.store_line("日本 😀")])
	say("store", [file.store_pascal_string("héllo"), file.store_pascal_string("")])
	file = null
	say("bytes", FileAccess.get_file_as_bytes(path))
	say("string", FileAccess.get_file_as_string(path).length())
	say("error", FileAccess.get_open_error())
	file = FileAccess.open(path, FileAccess.READ)
	say("lines", [file.get_line(), file.get_line(), file.get_line(), file.get_position()])
	say("pascal", [file.get_pascal_string(), file.get_pascal_string(), file.eof_reached()])
	file.seek(3)
	say("text", [file.get_as_text().length(), file.get_position(), file.eof_reached(), file.get_error()])
	say("files", [FileAccess.get_file_as_string("user://none"), FileAccess.get_open_error()])
	say("files", [FileAccess.get_file_as_bytes("user://none"), FileAccess.get_open_error()])
	say("empty", [FileAccess.get_file_as_string(make("empty", "")), FileAccess.get_open_error()])
	file = FileAccess.open(T + "/empty", FileAccess.READ)
	say("empty", [file.eof_reached(), file.get_as_text(), file.get_line(), file.eof_reached(), file.get_length()])


func lines() -> void:
	for content: String in ["a\nb", "a\nb\n", "a\r\nb\r\n", "a\rb\r", "\n\n", "", "\r", "a\r\r\nb", "\uFEFFa\n\uFEFFb"]:
		var file := FileAccess.open(make("lines", content), FileAccess.READ)
		for i in 8:
			if file.eof_reached():
				break
			say("line", [content.c_escape(), file.get_line().c_escape(), file.get_position(), file.get_error()])


func odd_lines() -> void:
	var file := FileAccess.open(make("lines", PackedByteArray([97, 0, 98, 10, 0xff, 99, 10, 0xc3, 10, 100])), FileAccess.READ)
	while not file.eof_reached():
		say("line", file.get_line())
	say("text", file.get_as_text())


func csv() -> void:
	var path := T + "/csv"
	var file := FileAccess.open(path, FileAccess.WRITE)
	say("store", file.store_csv_line(["a", "b c", "d,e", "f\"g", "h\ni", ""]))
	say("store", file.store_csv_line(["a", "b;c", "d,e"], ";"))
	say("store", [file.store_csv_line([]), file.store_csv_line([""]), file.store_csv_line(["\""])])
	file.close()
	say("text", FileAccess.get_file_as_string(path).c_escape())
	file = FileAccess.open(path, FileAccess.READ)
	say("line", [file.get_csv_line(), file.get_csv_line(";"), file.get_csv_line(), file.get_csv_line(), file.get_csv_line()])
	say("line", [file.eof_reached(), file.get_csv_line(), file.eof_reached(), file.get_csv_line()])
	for content: String in ["a,\"b", "a\"b\"c,d", "\"a\"\"b\",c", "\"\"\"\",", ",,", "a, \"b, c\" ,d", "é,日"]:
		file = FileAccess.open(make("csv", content), FileAccess.READ)
		say("parse", [content, file.get_csv_line(), file.eof_reached()])


func bad_csv() -> void:
	var file := FileAccess.open(make("csv", "a,b"), FileAccess.READ_WRITE)
	for delimiter: String in ["", ",,", "\"", "é"]:
		say("delimiter", file.get_csv_line(delimiter))
		file.seek_end()
		say("delimiter", file.store_csv_line(["a", "b"], delimiter))


func values() -> void:
	var path := T + "/values"
	var all := [null, 1, -5.5, "text", Vector2(1, 2), [1, "a", {b = 2}], PackedByteArray([1, 2, 3]), Color.RED, ^"a/b"]
	var file := FileAccess.open(path, FileAccess.WRITE)
	for value: Variant in all:
		say("store", file.store_var(value))
	file.big_endian = true
	say("store", [file.store_var("end"), file.store_var(Resource.new(), true)])
	file.close()
	say("hash", FileAccess.get_file_as_bytes(path).slice(0, 300))
	file = FileAccess.open(path, FileAccess.READ)
	for value: Variant in all:
		say("get", file.get_var())
	file.big_endian = true
	say("get", [file.get_var(), file.get_var(true) is Resource, file.get_position() == file.get_length()])
	say("past", [file.get_var(), file.eof_reached()])
	file = FileAccess.open(make("values", PackedByteArray([9, 0, 0, 0, 2, 0, 0, 0])), FileAccess.READ)
	say("short", file.get_var())
	file = FileAccess.open(make("values", PackedByteArray([4, 0, 0, 0, 99, 0, 0, 0])), FileAccess.READ)
	say("wrong", file.get_var())


func modes() -> void:
	var path := make("modes", "0123456789")
	var file := FileAccess.open(path, FileAccess.READ_WRITE)
	say("read", [file.get_8(), file.get_8(), file.get_position()])
	say("write", [file.store_string("ab"), file.get_position(), file.get_8(), file.get_error()])
	file.seek_end()
	say("end", [file.store_string("xy"), file.get_length(), file.get_position()])
	file.seek(0)
	say("text", [file.get_as_text(), file.get_position()])
	say("resize", [file.resize(5), file.get_length(), file.resize(8), file.get_length()])
	say("bytes", file.get_as_text().to_utf8_buffer())
	file = FileAccess.open(path, FileAccess.WRITE_READ)
	say("new", [file.get_length(), file.store_string("new text"), file.get_position()])
	file.seek(4)
	say("read", [file.get_buffer(10).get_string_from_utf8(), file.eof_reached(), file.get_error()])
	say("write", [file.store_string("!"), file.get_as_text()])
	file = FileAccess.open(path, FileAccess.READ)
	say("only read", [file.store_8(65), file.get_error(), file.get_8(), file.get_error()])
	file = FileAccess.open(path, FileAccess.WRITE)
	say("only write", [file.store_8(65), file.get_8(), file.get_error(), file.get_length()])
	say("resize", [file.resize(-1), file.resize(0), file.get_length()])
	for mode: int in [0, 4, 5, 6, 8, 9]:
		say("mode", [mode, FileAccess.open(path, mode), FileAccess.get_open_error()])


func seeking() -> void:
	var file := FileAccess.open(make("seeking", "0123456789"), FileAccess.READ)
	file.seek(4)
	say("at", [file.get_position(), file.get_8()])
	file.seek_end(-3)
	say("at", [file.get_position(), file.get_8()])
	file.seek(50)
	say("past", [file.get_position(), file.eof_reached(), file.get_8(), file.eof_reached()])
	file.seek(0)
	say("back", [file.get_position(), file.eof_reached(), file.get_error(), file.get_8()])
	file.seek(-5)
	say("before", [file.get_position(), file.get_error()])
	file.seek_end(-50)
	say("before", [file.get_position(), file.get_error()])
	say("paths", [file.get_path(), file.get_path_absolute()])
	file.flush()
	file = FileAccess.open(make("seeking", "ab"), FileAccess.WRITE)
	file.seek(4)
	say("hole", [file.store_8(99), file.get_length()])
	file.close()
	say("hole", FileAccess.get_file_as_bytes(T + "/seeking"))


func shut() -> FileAccess:
	var file := FileAccess.open(make("shut", "abc"), FileAccess.READ_WRITE)
	file.close()
	file.close()
	return file


func closed_read() -> void:
	var file := shut()
	say("open", [file.is_open(), file.get_error(), file.get_path(), file.get_path_absolute()])
	say("get", [file.get_8(), file.get_16(), file.get_double()])


func closed_write() -> void:
	var file := shut()
	say("store", [file.store_8(1), file.store_string("a"), file.store_line("b"), file.store_string("")])
	say("store", [file.store_var(1), file.store_buffer(PackedByteArray())])


func closed_seek() -> void:
	var file := shut()
	file.seek(1)
	file.seek_end()
	say("at", file.get_position())


func closed_size() -> void:
	var file := shut()
	say("size", file.get_length())
	say("size", file.resize(1))
	file.flush()


func wrong_ways() -> void:
	make("way", "abc")
	for way: String in ["user://t/way/x", "user://t", "user://t/none/x", "user://none", "", "user://", "res://", "way"]:
		say("read", [way, FileAccess.open(way, FileAccess.READ), FileAccess.get_open_error()])
		say("exists", [way, FileAccess.file_exists(way), DirAccess.dir_exists_absolute(way)])
	for way: String in ["user://t/way/x", "user://t", "user://t/none/x", "user://t/way/"]:
		say("write", [way, FileAccess.open(way, FileAccess.WRITE) != null, FileAccess.get_open_error()])
	for way: String in ["user://t/./way", "user://t/../t/way", "user://t//way", "user://t\\way", home + "/t/way"]:
		var file := FileAccess.open(way, FileAccess.READ)
		say("same", [way, file != null and file.get_as_text() == "abc", FileAccess.file_exists(way)])
		if file:
			say("same", [file.get_path(), file.get_path_absolute()])


func opening() -> void:
	say("uid", [FileAccess.open("uid://none", FileAccess.READ), FileAccess.get_open_error(), FileAccess.file_exists("uid://none")])
	for name: String in ["con", "aux.txt", "a. ", "b.", "lpt1", "com10"]:
		say("name", [name, FileAccess.open(T.path_join(name), FileAccess.WRITE) != null, FileAccess.get_open_error()])
		say("name", [name, FileAccess.file_exists(T.path_join(name)), DirAccess.make_dir_absolute(T.path_join(name))])


func compressed() -> void:
	var content := "some text that comes again and again. ".repeat(300)
	for mode: int in [0, 1, 2, 3]:
		var path := T + "/compressed%d" % mode
		var file := FileAccess.open_compressed(path, FileAccess.WRITE, mode)
		say("store", [file.get_class(), file.store_string(content), file.store_8(33), file.get_position(), file.get_length()])
		file.seek(2)
		say("store", [file.store_string("ME"), file.get_position(), file.get_length(), file.eof_reached(), file.get_error()])
		say("paths", [file.get_path(), file.get_path_absolute(), file.is_open(), file.resize(3)])
		file.flush()
		file.close()
		say("closed", [file.get_path(), file.get_path_absolute(), file.is_open()])
		var bytes := FileAccess.get_file_as_bytes(path)
		say("head", [bytes.slice(0, 16), bytes.slice(-4)])
		if mode == 0:
			say("bytes", [bytes.size(), FileAccess.get_md5(path)])
		file = FileAccess.open_compressed(path, FileAccess.READ)
		say("read", [file.get_length(), file.get_buffer(8).get_string_from_utf8(), file.get_position()])
		file.seek(4090)
		say("read", [file.get_buffer(12).get_string_from_utf8(), file.get_position()])
		file.seek(11000)
		say("read", [file.get_buffer(1000).size(), file.eof_reached(), file.get_error(), file.get_position()])
		file.seek(0)
		say("whole", [file.get_as_text().md5_text(), file.get_position(), file.eof_reached()])
		file.seek_end()
		say("end", [file.get_position(), file.eof_reached(), file.get_8(), file.eof_reached()])


func compressed_ends() -> void:
	for size: int in [0, 1, 15, 16, 4095, 4096, 4097, 8192]:
		var path := T + "/ends"
		var file := FileAccess.open_compressed(path, FileAccess.WRITE)
		file.store_buffer("x".repeat(size).to_utf8_buffer())
		file = null
		say("bytes", [size, FileAccess.get_md5(path), FileAccess.get_size(path)])
		file = FileAccess.open_compressed(path, FileAccess.READ)
		say("read", [file.get_length(), file.get_buffer(size).size(), file.eof_reached(), file.get_8(), file.eof_reached()])


func compressed_wrong() -> void:
	var path := T + "/wrong"
	say("both", [FileAccess.open_compressed(path, FileAccess.READ_WRITE), FileAccess.get_open_error()])
	say("none", [FileAccess.open_compressed(path, FileAccess.READ), FileAccess.get_open_error()])
	var file := FileAccess.open_compressed(path, FileAccess.WRITE)
	say("read", file.get_8())
	file.seek(5)
	file.close()
	file.close()
	say("closed", [file.get_length(), file.get_position(), file.eof_reached(), file.store_8(1)])
	say("closed", file.get_8())
	file.seek(0)
	file.seek_end()
	file.flush()
	file = FileAccess.open_compressed(path, FileAccess.READ)
	say("write", file.store_8(1))
	file.seek(9)
	file.flush()
	say("plain", [FileAccess.open_compressed(make("plain", "plain text"), FileAccess.READ), FileAccess.get_open_error()])
	file = FileAccess.open_compressed(path, FileAccess.WRITE, FileAccess.COMPRESSION_BROTLI)
	file.store_string("text")
	file.close()
	say("open", [file.is_open(), file.get_length()])
	file = null
	say("bytes", FileAccess.get_file_as_bytes(path))


func broken() -> void:
	var table := PackedByteArray([71, 67, 80, 70, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
	say("block 0", [FileAccess.open_compressed(make("broken", table), FileAccess.READ), FileAccess.get_open_error()])
	for mode: int in [FileAccess.COMPRESSION_DEFLATE, FileAccess.COMPRESSION_GZIP]:
		var file := FileAccess.open_compressed(T + "/broken", FileAccess.WRITE, mode)
		file.store_string("abc".repeat(100))
		file.close()
		var bytes := FileAccess.get_file_as_bytes(T + "/broken")
		for at in range(20, bytes.size() - 4):
			bytes[at] = 255
		say("bytes", [FileAccess.open_compressed(make("broken", bytes), FileAccess.READ), FileAccess.get_open_error()])


func encrypted() -> void:
	var path := T + "/encrypted"
	var key := PackedByteArray(range(32))
	var iv := PackedByteArray(range(16))
	for content: String in ["", "abc", "0123456789abcdef", "text ".repeat(50)]:
		var file := FileAccess.open_encrypted(path, FileAccess.WRITE, key, iv)
		say("store", [file.get_class(), file.store_string(content), file.get_position(), file.get_length(), file.eof_reached()])
		say("paths", [file.get_path(), file.get_path_absolute(), file.is_open(), file.resize(1)])
		file.flush()
		file.close()
		say("closed", [file.get_path(), file.get_path_absolute(), file.is_open(), file.get_length(), file.get_position()])
		say("bytes", FileAccess.get_file_as_bytes(path))
		file = FileAccess.open_encrypted(path, FileAccess.READ, key)
		say("read", [file.get_length(), file.get_as_text(), file.get_position(), file.eof_reached()])
		file.seek(2)
		say("read", [file.get_line(), file.eof_reached(), file.get_error()])
		file.seek(500)
		say("past", file.get_position())
		file.seek_end(-1)
		say("end", [file.get_position(), file.get_8(), file.get_8(), file.eof_reached()])
	var file := FileAccess.open_encrypted_with_pass(path, FileAccess.WRITE, "pass é")
	file.store_line("secret")
	file = null
	say("size", FileAccess.get_size(path))
	file = FileAccess.open_encrypted_with_pass(path, FileAccess.READ, "pass é")
	say("pass", file.get_line())


func encrypted_wrong() -> void:
	var path := T + "/encrypted"
	var key := PackedByteArray(range(32))
	say("key", [FileAccess.open_encrypted(path, FileAccess.READ, PackedByteArray([1])), FileAccess.get_open_error()])
	say("key", [FileAccess.open_encrypted(path, FileAccess.READ, key), FileAccess.get_open_error()])
	say("pass", [FileAccess.open_encrypted_with_pass(path, FileAccess.READ, "other"), FileAccess.get_open_error()])
	say("none", [FileAccess.open_encrypted_with_pass(T + "/none", FileAccess.READ, "a"), FileAccess.get_open_error()])
	say("plain", [FileAccess.open_encrypted(make("plain", "plain"), FileAccess.READ, key), FileAccess.get_open_error()])
	var bytes := FileAccess.get_file_as_bytes(path)
	say("short", [FileAccess.open_encrypted(make("plain", bytes.slice(0, -4)), FileAccess.READ, key), FileAccess.get_open_error()])
	var file := FileAccess.open_encrypted(path, FileAccess.WRITE, key)
	say("read", file.get_8())
	file = null
	file = FileAccess.open_encrypted(path, FileAccess.READ, key)
	say("write", file.store_8(3))
	file.flush()


func known() -> void:
	var path := make("known", "content")
	say("hash", [FileAccess.get_md5(path), FileAccess.get_sha256(path)])
	say("hash", [FileAccess.get_md5(T), FileAccess.get_sha256(T + "/none")])
	var now := Time.get_ticks_msec() * 0 + FileAccess.get_modified_time(path)
	say("times", [now > 1700000000, abs(FileAccess.get_access_time(path) - now) < 100, FileAccess.get_modified_time(T) >= now - 100])
	say("sizes", [FileAccess.get_size(path), FileAccess.get_size(make("known", ""))])
	say("none", [FileAccess.get_modified_time(T + "/none"), FileAccess.get_access_time(T + "/none")])
	say("none", [FileAccess.get_size(T + "/none"), FileAccess.get_size(T)])


func attributes() -> void:
	var path := make("attributes", "content")
	say("before", [FileAccess.get_hidden_attribute(path), FileAccess.get_read_only_attribute(path)])
	say("set", [FileAccess.set_hidden_attribute(path, true), FileAccess.set_read_only_attribute(path, true)])
	say("after", [FileAccess.get_hidden_attribute(path), FileAccess.get_read_only_attribute(path)])
	say("write", [FileAccess.open(path, FileAccess.WRITE) != null, FileAccess.get_open_error()])
	say("remove", DirAccess.remove_absolute(path))
	make("attributes2", "")
	say("replace", DirAccess.rename_absolute(T + "/attributes2", path))
	say("unset", [FileAccess.set_read_only_attribute(path, false), FileAccess.set_hidden_attribute(path, false)])
	say("none", [FileAccess.get_hidden_attribute(T + "/none"), FileAccess.get_read_only_attribute(T + "/none")])
	say("none", [FileAccess.set_hidden_attribute(T + "/none", true), FileAccess.set_read_only_attribute(T + "/none", true)])
	say("unix", FileAccess.set_unix_permissions(path, FileAccess.UNIX_READ_OWNER | FileAccess.UNIX_WRITE_OWNER))
	say("unix", FileAccess.get_unix_permissions(path))
	say("unix", FileAccess.get_unix_permissions(T + "/none"))
	say("unix", FileAccess.set_unix_permissions(T + "/none", 0))


func extended() -> void:
	var path := make("extended", "content")
	say("before", FileAccess.get_extended_attributes_list(path))
	say("set", FileAccess.set_extended_attribute(path, "one", PackedByteArray([1, 2, 3])))
	say("set", FileAccess.set_extended_attribute_string(path, "two", "té"))
	say("set", FileAccess.set_extended_attribute_string(path, "empty", ""))
	say("list", FileAccess.get_extended_attributes_list(path))
	say("get", [FileAccess.get_extended_attribute(path, "one"), FileAccess.get_extended_attribute(path, "two")])
	say("get", [FileAccess.get_extended_attribute_string(path, "two"), FileAccess.get_extended_attribute_string(path, "three")])
	say("remove", [FileAccess.remove_extended_attribute(path, "one"), FileAccess.remove_extended_attribute(path, "one")])
	say("list", [FileAccess.get_extended_attributes_list(path), FileAccess.get_extended_attributes_list(T + "/none")])
	say("no name", [FileAccess.get_extended_attribute(path, ""), FileAccess.get_extended_attribute_string(path, "")])
	say("no name", [FileAccess.set_extended_attribute(path, "", PackedByteArray()), FileAccess.remove_extended_attribute(path, "")])
	say("none", FileAccess.set_extended_attribute(T + "/none/none", "one", PackedByteArray([1])))


func temporary() -> void:
	var file := FileAccess.create_temp(FileAccess.WRITE_READ, "pre", ".txt")
	var path := file.get_path_absolute()
	say("temp", [path.get_file().begins_with("pre-"), path.get_extension(), FileAccess.file_exists(path), FileAccess.get_open_error()])
	say("temp", [file.store_string("abc"), file.get_as_text()])
	file = null
	say("gone", FileAccess.file_exists(path))
	file = FileAccess.create_temp(FileAccess.WRITE, "", "", true)
	path = file.get_path_absolute()
	file = null
	say("kept", [FileAccess.file_exists(path), DirAccess.remove_absolute(path)])
	say("wrong", [FileAccess.create_temp(FileAccess.WRITE, "a/b"), FileAccess.get_open_error()])
	say("wrong", [FileAccess.create_temp(FileAccess.WRITE, "a", "b:"), FileAccess.get_open_error()])
	var folder := DirAccess.create_temp("pre")
	path = folder.get_current_dir()
	say("folder", [path.get_file().begins_with("pre-"), folder.make_dir("in"), DirAccess.dir_exists_absolute(path), DirAccess.get_open_error()])
	folder = null
	say("gone", DirAccess.dir_exists_absolute(path))
	folder = DirAccess.create_temp("", true)
	path = folder.get_current_dir()
	folder = null
	say("kept", [DirAccess.dir_exists_absolute(path), DirAccess.remove_absolute(path)])
	say("wrong", [DirAccess.create_temp("a?"), DirAccess.get_open_error()])


func folders() -> void:
	var folder := DirAccess.open(T)
	say("open", [folder.get_class(), folder.get_current_dir(), folder.get_current_dir(false), DirAccess.get_open_error()])
	say("make", [folder.make_dir("a"), folder.make_dir("a"), folder.make_dir("b/c"), folder.make_dir("user://t/b"), folder.make_dir("")])
	say("change", [folder.change_dir("a"), folder.get_current_dir()])
	say("change", [folder.change_dir("../b"), folder.get_current_dir()])
	say("change", [folder.change_dir("none"), folder.get_current_dir()])
	say("change", [folder.change_dir(".."), folder.change_dir("."), folder.change_dir(""), folder.get_current_dir()])
	say("change", [folder.change_dir("user://t/a/"), folder.get_current_dir(), folder.change_dir("user://"), folder.get_current_dir()])
	say("out", [folder.change_dir(".."), folder.get_current_dir()])
	say("out", [folder.change_dir("res://"), folder.get_current_dir()])
	folder.change_dir("user://t")
	say("exists", [folder.dir_exists("a"), folder.dir_exists("none"), folder.file_exists("a"), folder.dir_exists("user://t/a")])
	make("file", "abc")
	say("exists", [folder.file_exists("file"), folder.dir_exists("file"), folder.file_exists("../t/file"), folder.dir_exists(".")])
	say("into a file", [folder.make_dir("file"), folder.make_dir("file/a"), folder.change_dir("file")])
	say("remove", [folder.remove("a"), folder.remove("a"), folder.remove("file"), folder.remove("b")])
	say("none", [DirAccess.open("user://none"), DirAccess.get_open_error(), DirAccess.open(T) != null, DirAccess.get_open_error()])
	folder = DirAccess.open(home + "/t")
	say("system", [folder.get_current_dir(), folder.change_dir(".."), folder.get_current_dir()])
	say("system", [folder.get_space_left() > 0, folder.get_filesystem_type().length() > 0, folder.is_bundle(T)])
	say("case", [folder.is_case_sensitive("t"), folder.is_case_sensitive("none")])
	say("same", [folder.is_equivalent("t", "./t"), folder.is_equivalent("t", "."), folder.is_equivalent("x", "x"), folder.is_equivalent("x", "./x")])


func listing() -> void:
	var folder := DirAccess.open(T)
	for name: String in ["l", "l/b", "l/a", "l/Z", "l/é"]:
		folder.make_dir(name)
	for name: String in ["l/2", "l/10", "l/c.txt", "l/C2.txt", "l/.dot", "l/hid"]:
		make(name, "")
	say("hide", FileAccess.set_hidden_attribute(T + "/l/hid", true))
	folder.change_dir("l")
	say("flags", [folder.include_navigational, folder.include_hidden, folder.current_is_dir(), folder.get_next()])
	for flags: int in 4:
		folder.include_navigational = flags & 1 != 0
		folder.set_include_hidden(flags & 2 != 0)
		say("files", [folder.get_include_navigational(), folder.get_include_hidden(), folder.get_files()])
		say("folders", folder.get_directories())
		say("begin", folder.list_dir_begin())
		var found := []
		var name := folder.get_next()
		while name:
			found.append([name, folder.current_is_dir()])
			name = folder.get_next()
		found.sort()
		say("found", found)
		say("after", [folder.get_next(), folder.list_dir_begin(), folder.get_next().is_empty()])
		folder.list_dir_end()
		say("end", folder.get_next())
	say("at", [DirAccess.get_files_at(T + "/l"), DirAccess.get_directories_at(T + "/l")])
	say("none", [DirAccess.get_files_at(T + "/none"), DirAccess.get_directories_at("user://none")])
	erase(T + "/l")
	say("gone", [folder.list_dir_begin(), folder.get_files()])


func moving() -> void:
	var folder := DirAccess.open(T)
	make("one", "one")
	make("two", "two")
	folder.make_dir("in")
	say("copy", [folder.copy("user://t/one", "user://t/in/one"), FileAccess.get_file_as_string("user://t/in/one")])
	say("copy", [folder.copy("user://t/one", "user://t/two", 0x1a4), FileAccess.get_file_as_string("user://t/two")])
	say("copy", folder.copy("user://t/one", "user://t/one"))
	say("copy", folder.copy("user://t/none", "user://t/two"))
	say("copy", folder.copy("user://t/one", "user://t/none/two"))
	say("copy", [DirAccess.copy_absolute("user://t/one", "user://t/three"), FileAccess.file_exists("user://t/three")])
	say("rename", [folder.rename("one", "four"), folder.get_files()])
	say("rename", [folder.rename("four", "two"), folder.get_files(), FileAccess.get_file_as_string("user://t/two")])
	say("rename", [folder.rename("none", "two"), folder.get_files()])
	say("rename", [folder.rename("in", "out"), folder.get_directories(), folder.rename("three", "out"), folder.rename("out", "three")])
	folder.make_dir("empty")
	folder.make_dir("full")
	say("rename", [folder.rename("empty", "full"), folder.get_directories()])
	make("case", "")
	say("case", [folder.rename("case", "CASE"), folder.get_files()])
	say("rename", [DirAccess.rename_absolute("user://t/CASE", "user://t/five"), folder.get_files()])
	say("remove", [DirAccess.remove_absolute("user://t/out"), DirAccess.remove_absolute("user://t/out/one"), DirAccess.remove_absolute("user://t/out/")])


func recursive() -> void:
	var folder := DirAccess.open(T)
	say("make", [folder.make_dir_recursive("r/s/t"), folder.make_dir_recursive("r/s/t"), folder.dir_exists("r/s/t")])
	say("make", [folder.make_dir_recursive("user://t/r//v/../w"), folder.make_dir_recursive(""), DirAccess.get_directories_at(T + "/r")])
	say("make", [DirAccess.make_dir_recursive_absolute(home + "/t/x/y"), DirAccess.get_directories_at(T + "/x")])
	say("make", [DirAccess.make_dir_recursive_absolute("user://t/x\\z"), DirAccess.get_directories_at(T + "/x")])
	make("file", "")
	say("file", folder.make_dir_recursive("file/a"))


func odd_folders() -> void:
	var folder := DirAccess.open("user://")
	for way: String in ["t/", "./t", "t/.", "t//", "user://t/.", "T"]:
		say("change", [way, folder.change_dir(way), folder.get_current_dir()])
		folder.change_dir("user://")
	folder = DirAccess.open("")
	say("here", [folder != null, folder.get_current_dir()])
	folder = DirAccess.open("res://")
	say("project", [folder.get_current_dir(), folder.get_files(), folder.file_exists("files.gd"), folder.file_exists("res://files.gd")])
	say("relative", [FileAccess.file_exists("files.gd"), FileAccess.get_size("files.gd") > 0, DirAccess.dir_exists_absolute(".")])
	var file := FileAccess.open("project.godot", FileAccess.READ)
	say("relative", [file.get_path(), file.get_path_absolute(), file.get_line()])


func links() -> void:
	var folder := DirAccess.open(T)
	make("target", "abc")
	folder.make_dir("inside")
	say("none", [folder.is_link("target"), folder.is_link("none"), folder.read_link("none").ends_with("none")])
	say("plain", folder.read_link("target").get_file())
	if folder.create_link(home + "/t/target", "link") != OK:
		return
	say("link", [folder.is_link("link"), folder.read_link("link"), folder.file_exists("link"), FileAccess.get_file_as_string(T + "/link")])
	say("link", [folder.create_link(home + "/t/inside", "way"), folder.is_link("way"), folder.dir_exists("way"), folder.get_directories()])
	say("link", [folder.create_link(home + "/t/inside", "way"), folder.remove("way"), folder.dir_exists("inside")])
	say("link", [folder.remove("target"), folder.file_exists("link"), FileAccess.file_exists(T + "/link"), folder.remove("link")])


func drives() -> void:
	if OS.get_name() != "Windows":
		return
	var folder := DirAccess.open(T)
	say("drives", [DirAccess.get_drive_count(), folder.get_current_drive(), DirAccess.open(home).get_current_drive()])
	for i: int in DirAccess.get_drive_count():
		say("drive", [DirAccess.get_drive_name(i), DirAccess.get_drive_label(i)])
	say("none", [DirAccess.get_drive_name(-1), DirAccess.get_drive_label(99)])
	folder = DirAccess.open("C:")
	say("root", [folder.get_current_dir(), folder.get_current_dir(false), folder.get_filesystem_type(), folder.change_dir("..")])
	folder.include_navigational = true
	say("root", [folder.get_directories().has("."), folder.dir_exists("C:/"), folder.dir_exists("c:\\")])


func project() -> void:
	say("files", [FileAccess.file_exists("res://files.gd"), FileAccess.file_exists("res://none"), FileAccess.get_size("res://project.godot") > 0])
	say("folders", [DirAccess.get_files_at("res://"), DirAccess.dir_exists_absolute("res://"), DirAccess.dir_exists_absolute("res://none")])
	var file := FileAccess.open("res://project.godot", FileAccess.READ)
	say("open", [file.get_path(), file.get_path_absolute(), file.get_line(), file.get_length() == FileAccess.get_size("res://project.godot")])


func cases() -> void:
	make("Case.txt", "abc")
	for way: String in ["user://t/case.txt", "user://T/Case.txt", "res://FILES.gd", home + "/t/case.txt"]:
		var file := FileAccess.open(way, FileAccess.READ)
		say("case", [way, file != null, FileAccess.file_exists(way)])


func packed() -> void:
	var path := "res://inside/b.txt"
	var file := FileAccess.open(path, FileAccess.READ)
	say("open", [file.get_class(), file.is_open(), file.get_path(), file.get_path_absolute(), FileAccess.get_open_error()])
	say("read", [file.get_line(), file.get_position(), file.eof_reached(), file.get_length(), file.get_error()])
	say("read", [file.get_line(), file.get_position(), file.eof_reached(), file.get_error(), file.get_8()])
	file.seek(3)
	say("seek", [file.get_position(), file.eof_reached(), file.get_buffer(4).get_string_from_utf8()])
	file.seek_end(-4)
	say("seek", [file.get_position(), file.get_16(), file.get_as_text(), file.get_position()])
	file.seek(100)
	say("past", [file.get_position(), file.eof_reached(), file.get_error(), file.get_8()])
	file.big_endian = true
	file.seek(0)
	say("big", [file.big_endian, file.get_16(), file.get_32()])
	say("write", [file.store_8(1), file.resize(1)])
	file.flush()
	say("files", [FileAccess.file_exists(path), FileAccess.file_exists("res://inside"), FileAccess.file_exists("res://none")])
	say("files", [FileAccess.file_exists("res://inside/../inside/b.txt"), FileAccess.file_exists("inside/b.txt"), FileAccess.file_exists("/inside/b.txt")])
	for way: String in [path, "res://inside", "res://"]:
		say("known", [FileAccess.get_size(way), FileAccess.get_modified_time(way), FileAccess.get_access_time(way), FileAccess.get_unix_permissions(way)])
		say("known", [FileAccess.get_hidden_attribute(way), FileAccess.get_read_only_attribute(way), FileAccess.get_extended_attribute(way, "a")])
		say("known", [FileAccess.get_extended_attribute_string(way, "a"), FileAccess.get_extended_attributes_list(way)])
		say("set", [FileAccess.set_hidden_attribute(way, true), FileAccess.set_read_only_attribute(way, true), FileAccess.set_unix_permissions(way, 1)])
		say("set", [FileAccess.set_extended_attribute(way, "a", PackedByteArray()), FileAccess.remove_extended_attribute(way, "a")])
	say("hash", [FileAccess.get_md5(path), FileAccess.get_file_as_string(path), FileAccess.get_file_as_bytes("res://inside/a.txt")])
	say("none", [FileAccess.open("res://none", FileAccess.READ), FileAccess.get_open_error()])


func packed_closed() -> void:
	var file := FileAccess.open("res://inside/b.txt", FileAccess.READ)
	file.close()
	say("closed", [file.is_open(), file.get_length(), file.get_position(), file.get_path()])
	say("closed", file.get_8())
	file.big_endian = true
	file.seek(1)


func packed_folders() -> void:
	var folder := DirAccess.open("res://")
	say("open", [folder.get_class(), folder.get_current_dir(), folder.get_files(), folder.get_directories()])
	say("change", [folder.change_dir("inside"), folder.get_current_dir(), folder.change_dir("none"), folder.get_current_dir()])
	say("list", folder.list_dir_begin())
	var name := folder.get_next()
	while name:
		say("entry", [name, folder.current_is_dir()])
		name = folder.get_next()
	say("exists", [folder.file_exists("a.txt"), folder.file_exists("deep"), folder.dir_exists("deep"), folder.dir_exists("a.txt"), folder.file_exists("res://files.gd")])
	say("exists", [folder.file_exists("deep/c.txt"), folder.dir_exists("res://inside/deep/"), folder.dir_exists("../inside"), folder.dir_exists("/inside")])
	say("change", [folder.change_dir("deep"), folder.get_files(), folder.get_current_dir(), folder.change_dir("../.."), folder.get_current_dir()])
	say("change", [folder.change_dir("inside/deep"), folder.change_dir(".."), folder.get_current_dir(), folder.change_dir("res://inside"), folder.get_current_dir()])
	say("refused", [folder.make_dir("a"), folder.remove("a.txt"), folder.rename("a.txt", "b"), folder.get_space_left(), folder.get_filesystem_type()])
	say("links", [folder.is_link("a.txt"), folder.read_link("a.txt"), folder.create_link("a.txt", "z"), folder.get_current_drive()])
	say("same", [folder.is_case_sensitive("a.txt"), folder.is_equivalent("a.txt", "./a.txt"), folder.is_equivalent("a", "a")])
	say("at", [DirAccess.get_files_at("res://inside"), DirAccess.get_directories_at("res://"), DirAccess.dir_exists_absolute("res://inside")])
	say("copy", [DirAccess.make_dir_absolute("user://t"), folder.copy("res://inside/a.txt", "user://t/a"), FileAccess.get_file_as_string("user://t/a")])
	say("remove", [DirAccess.remove_absolute("user://t/a"), DirAccess.remove_absolute("user://t"), DirAccess.open("res://none"), DirAccess.get_open_error()])
