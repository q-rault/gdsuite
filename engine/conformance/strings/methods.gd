extends Node
## Calls every method of String and StringName with ordinary and odd values.

const S = TYPE_STRING
const I = TYPE_INT
const B = TYPE_BOOL
## The code of a character.
const C = TYPE_MAX

const TEXTS: Array[String] = [
	"", "a", "Hello, World!", "hello world", "HelloWorld2DNode", "some_snake_case", "kebab-case-2x", "  \t padded \n ",
	"res://folder/sub.dir/file.tar.gz", "C:\\Users\\me\\..\\file.txt", "user://a/./b/../../../c", "//server/share/dir/file",
	"/root/Node2D:position:x", "../a//b/", "0042.500", "-17", "+3", "-0x1F", "0b1011", "-0b101", "1.5e3", "-2.25E-2xyz", "1e", ".5",
	"123456789012345678901234567890", "-9223372036854775808", "0xFFFFFFFFFFFFFFFFF", "deadBEEF", "#ff8800cc", "abcabcABC",
	"192.168.0.1", "256.1.1.1", "::1", "2001:db8::ff00:42:8329", "::ffff:10.0.0.1", "1:2:3:4:5:6:7:8", "éàÜß ﬁ ǅ İı Σς", "日本語🎉",
	"<a href=\"x\">1 & 2</a>", "&lt;b&gt; &amp;amp; &#65;&#x42;&#x0; &quot;", "a%20b+c%2Fd%zz%4", "line1\n\tline2\n\n\t\tline3\nend",
	"\tone\n\t\ttwo\n three", "tab\\tnew\\nline\\\\n\\'\\\"", "quote\"s' and \\ back\a\b\f\v\r", "file10", "file9", "file010",
	".hidden", "_private", "__x", "con:aux?*", "a,b,,c,", "1.5;2;;x;3e2", "%s {0} {_}", "é", "Ünïcödé_identifier", "9lives", "...",
]
const PARTS: Array[String] = [
	"", "a", "b", "l", "o", "/", ".", ",", " ", ";", "abc", "ABC", "World", "HELLO", "é", "É", "file*", "*.t?r.*", "?", "file10", "File9",
	"_", ":", "://", "0", "=>", "日", "\n", "aa", "Hello, World!", ".hidden", "_private", "utf-8", "c,", "Hlo", "lowercase", "//x",
]
const NUMBERS: Array[int] = [0, 1, -1, 3, 12, -4, 2, 60, -60, 5]
const CODES: Array[int] = [97, 47, 233, 32, 0, 0x1F389, 65, 108]

## The types of the arguments of each method, and how many it needs.
var methods := {
	"casecmp_to": [1, S],
	"nocasecmp_to": [1, S],
	"naturalcasecmp_to": [1, S],
	"naturalnocasecmp_to": [1, S],
	"filecasecmp_to": [1, S],
	"filenocasecmp_to": [1, S],
	"length": [0],
	"substr": [1, I, I],
	"get_slice": [2, S, I],
	"get_slicec": [2, C, I],
	"get_slice_count": [1, S],
	"find": [1, S, I],
	"findn": [1, S, I],
	"count": [1, S, I, I],
	"countn": [1, S, I, I],
	"rfind": [1, S, I],
	"rfindn": [1, S, I],
	"match": [1, S],
	"matchn": [1, S],
	"begins_with": [1, S],
	"ends_with": [1, S],
	"is_subsequence_of": [1, S],
	"is_subsequence_ofn": [1, S],
	"bigrams": [0],
	"similarity": [1, S],
	"replace": [2, S, S],
	"replacen": [2, S, S],
	"replace_char": [2, C, C],
	"replace_chars": [2, S, C],
	"remove_char": [1, C],
	"remove_chars": [1, S],
	"repeat": [1, I],
	"reverse": [0],
	"insert": [2, I, S],
	"erase": [1, I, I],
	"capitalize": [0],
	"to_camel_case": [0],
	"to_pascal_case": [0],
	"to_snake_case": [0],
	"to_kebab_case": [0],
	"split": [0, S, B, I],
	"rsplit": [0, S, B, I],
	"split_floats": [1, S, B],
	"to_upper": [0],
	"to_lower": [0],
	"left": [1, I],
	"right": [1, I],
	"strip_edges": [0, B, B],
	"strip_escapes": [0],
	"lstrip": [1, S],
	"rstrip": [1, S],
	"get_extension": [0],
	"get_basename": [0],
	"path_join": [1, S],
	"unicode_at": [1, I],
	"indent": [1, S],
	"dedent": [0],
	"hash": [0],
	"md5_text": [0],
	"sha1_text": [0],
	"sha256_text": [0],
	"md5_buffer": [0],
	"sha1_buffer": [0],
	"sha256_buffer": [0],
	"is_empty": [0],
	"contains": [1, S],
	"containsn": [1, S],
	"is_absolute_path": [0],
	"is_relative_path": [0],
	"simplify_path": [0],
	"get_base_dir": [0],
	"get_file": [0],
	"xml_escape": [0, B],
	"xml_unescape": [0],
	"uri_encode": [0],
	"uri_decode": [0],
	"uri_file_decode": [0],
	"c_escape": [0],
	"c_unescape": [0],
	"json_escape": [0],
	"validate_node_name": [0],
	"validate_filename": [0],
	"is_valid_ascii_identifier": [0],
	"is_valid_unicode_identifier": [0],
	"is_valid_identifier": [0],
	"is_valid_int": [0],
	"is_valid_float": [0],
	"is_valid_hex_number": [0, B],
	"is_valid_html_color": [0],
	"is_valid_ip_address": [0],
	"is_valid_filename": [0],
	"to_int": [0],
	"to_float": [0],
	"hex_to_int": [0],
	"bin_to_int": [0],
	"lpad": [1, I, S],
	"rpad": [1, I, S],
	"pad_decimals": [1, I],
	"pad_zeros": [1, I],
	"trim_prefix": [1, S],
	"trim_suffix": [1, S],
	"to_ascii_buffer": [0],
	"to_utf8_buffer": [0],
	"to_utf16_buffer": [0],
	"to_utf32_buffer": [0],
	"to_wchar_buffer": [0],
	"hex_decode": [0],
}

var lines: PackedStringArray = []


func _ready() -> void:
	for method: String in methods:
		for text in TEXTS:
			try(text, method)
			if text.length() < 5:
				try(StringName(text), method)
	print("\n".join(lines))


func try(text: Variant, method: String) -> void:
	var types: Array = methods[method].slice(1)
	var at := TEXTS.find(text)
	for count in range(methods[method][0], types.size() + 1):
		for turn in (1 if count == 0 else 12 if count == 1 else 9):
			var arguments := []
			for i in count:
				var choice: Array = {S: PARTS, I: NUMBERS, B: [true, false], C: CODES}[types[i]]
				arguments.append(choice[(at + turn * (i * 2 + 1)) % choice.size()])
			var result: Variant = Callable.create(text, method).callv(arguments)
			lines.append("%s %d %s %d.%d %s %s" % [type_string(typeof(text)), at, method, count, turn, str(arguments).c_escape(),
					var_to_str(result).c_escape()])
