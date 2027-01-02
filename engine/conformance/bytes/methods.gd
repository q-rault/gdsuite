extends Node
## Calls the methods that only PackedByteArray has, with ordinary and odd values.

const PLACES: Array[int] = [0, 1, 3, 8, 9, 15, 16, 17, -1, 4294967296]
const INTEGERS: Array[int] = [0, 1, -1, 200, -200, 70000, 1 << 40, -9223372036854775807]
const REALS: Array[float] = [0.0, -0.0, 1.0, -2.5, 0.1, 65504.0, 65520.0, 1e6, 6e-5, 6.2e-5, 1e-9, -1e-9, 1e300, INF, -INF, NAN]
const ENCODINGS: Array[String] = ["UTF-8", "windows-1252", "ISO-8859-1", "shift_jis", "what"]
## The same text, as Godot compresses it in each format.
const COMPRESSED: Dictionary[int, String] = {
	FileAccess.COMPRESSION_FASTLZ: "1e6c696e652030206f6620612074657874207468617420726570656174733b20601e0031e0151e0034e0151e0039e0151e013136e0151f013235e0151f0033e0163f0034e0167f0036e016be0038e016fd013130e1173d0032e017410034e01682013136e016c3013139e116040032e11745013235e017410038e01683013332e016c5013336e116070034e11749013434e017410038e01683013532e016c5013537e116070036e117490036e017410037e017830037e017c50038e117070039e117490039e1178b013130e117ce013130e21711013131e217540031e21897013132e217da013133e3181d0034e318600035e30fa302733b20",
	FileAccess.COMPRESSION_DEFLATE: "789c8593c10d03210c045b7109d818034a353c8812e9949c2e3c527e940698f78a653d5e1fcfd79424efbb0c59f3bb643dc6926b9e73accf4d8ebfac7bd9f77207f3d8eb56f67a86f70eff07c46f30bd26a267e4e01041831876824814ad9043830cd9608a1cd42322e94e0e0d321483294a050e4124831c2a65a83445230e9d4876da85265aa7266a842a954ab1976a546dcd781d8e07563637fa03da47b6ac",
	FileAccess.COMPRESSION_ZSTD: "28b52ffd60220435050042061316a0276d80e2e5fd3d263a5035faa4a42493480afb572666d26adbd1d123faae54297fb1b2b3ed9eb8089e551df1768df67cf489d58b2e158834c7700e942690948993640850a041872018042820406366c403a70985ecc61bb223f6068e9b36322cc55b05e24d1ade340d2e1abcc11aac419c6d9aa6691a9ad60417c4411c20e2623826c119b1691a34ad182e82e098888958c427e251450c2862918972e22e84ea04",
	FileAccess.COMPRESSION_GZIP: "1f8b080000000000000a8593c10d03210c045b7109d818034a353c8812e9949c2e3c527e940698f78a653d5e1fcfd79424efbb0c59f3bb643dc6926b9e73accf4d8ebfac7bd9f77207f3d8eb56f67a86f70eff07c46f30bd26a267e4e01041831876824814ad9043830cd9608a1cd42322e94e0e0d321483294a050e4124831c2a65a83445230e9d4876da85265aa7266a842a954ab1976a546dcd781d8e07563637fa03c170918322050000",
	FileAccess.COMPRESSION_BROTLI: "0b028068656c6c6f03",
}

var bytes := PackedByteArray([0, 60, 255, 1, 128, 127, 0, 124, 64, 73, 15, 219, 192, 201, 15, 86, 7])


func _ready() -> void:
	for kind: String in ["u8", "s8", "u16", "s16", "u32", "s32", "u64", "s64", "half", "float", "double"]:
		for place in PLACES:
			print("decode_", kind, " ", place, " ", run(bytes, "decode_" + kind, [place]))
			var written := bytes.duplicate()
			run(written, "encode_" + kind, [place, 77])
			print("encode_", kind, " ", place, " ", written.hex_encode())
		for n: Variant in INTEGERS if kind[0] in "us" else REALS:
			var written := bytes.duplicate()
			run(written, "encode_" + kind, [1, n])
			print(kind, " of ", n, " ", written.hex_encode(), " ", run(written, "decode_" + kind, [1]))
	halves()
	swaps()
	arrays()
	strings()
	variants()
	compressions()
	broken()


func run(on: Variant, method: String, arguments: Array) -> Variant:
	return Callable.create(on, method).callv(arguments)


func halves() -> void:
	var half := PackedByteArray([0, 0])
	for bits: int in [0, 1, 2, 0x3ff, 0x400, 0x3c00, 0x7bff, 0x7c00, 0x7c01, 0x7e00, 0x8000, 0x8001, 0xbc00, 0xfc00, 0xffff]:
		half.encode_u16(0, bits)
		print("half ", bits, " ", half.decode_half(0))


func swaps() -> void:
	for name: String in ["bswap16", "bswap32", "bswap64"]:
		for place in PLACES:
			for count: int in [-1, 0, 1, 2, 3, 9]:
				var swapped := bytes.duplicate()
				run(swapped, name, [place, count])
				print(name, " ", place, " ", count, " ", swapped.hex_encode())
		var whole := bytes.duplicate()
		run(whole, name, [])
		print(name, " ", whole.hex_encode())
		var empty := PackedByteArray()
		run(empty, name, [5])
		print(empty)


func arrays() -> void:
	var numbers := PackedByteArray()
	for n: float in [1.0, -2.5, 0.1, 4.0, 5.0, 6.5, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0]:
		var at := numbers.size()
		numbers.resize(at + 4)
		numbers.encode_float(at, n)
	for type: String in ["int32", "int64", "float32", "float64", "vector2", "vector3", "vector4", "color"]:
		for given: PackedByteArray in [numbers, numbers.slice(0, 8), numbers.slice(0, 7), PackedByteArray()]:
			print("to_", type, "_array ", var_to_str(run(given, "to_" + type + "_array", [])))
	for packed: Variant in [
		PackedInt32Array([1, -2]), PackedInt64Array([1, -2]), PackedFloat32Array([0.1, NAN]), PackedFloat64Array([0.1, INF]),
		PackedStringArray(["a", "", "h\u00e9"]), PackedVector2Array([Vector2(1, 2)]), PackedVector3Array([Vector3(1, 2, 3)]),
		PackedColorArray([Color.RED]), PackedVector4Array([Vector4(1, 2, 3, 4)]), PackedInt32Array(),
	]:
		print("to_byte_array ", packed.to_byte_array().hex_encode())


func strings() -> void:
	for hex: String in [
		"", "68656c6c6f", "68c3a96c6c6f", "6800650000", "ff0041", "efbbbf68", "e9f1", "c3", "fffe6800e900", "feff006800e9", "6800e9003dd800de",
		"68000000e90000000100010041000000", "00d8000041000000", "000011004100", "41424344454647", "0000", "82a0", "93fa967b",
	]:
		var given := hex.hex_decode()
		print(hex, " ascii ", given.get_string_from_ascii().c_escape())
		print(hex, " utf8 ", given.get_string_from_utf8().c_escape())
		if not "d8000041" in hex:
			print(hex, " utf16 ", given.get_string_from_utf16().c_escape())
		print(hex, " utf32 ", given.get_string_from_utf32().c_escape())
		print(hex, " hex ", given.hex_encode())
	for s: String in ["hello", "h\u00e9llo \u65e5", "\U01f600"]:
		print(s.to_wchar_buffer().get_string_from_wchar(), s.to_utf16_buffer().get_string_from_utf16(), s.to_utf32_buffer().get_string_from_utf32())
	# Godot crashes on Linux when the first character gets longer.
	for encoding in ENCODINGS:
		for hex: String in ["", "68656c6c6f", "68e9", "6882a0", "680069"]:
			if encoding == "shift_jis" and hex == "68e9" or encoding == "UTF-8" and hex in ["68e9", "6882a0"]:
				continue
			print(encoding, " ", hex, " ", hex.hex_decode().get_string_from_multibyte_char(encoding).c_escape())


func variants() -> void:
	var room := PackedByteArray()
	room.resize(24)
	for v: Variant in [null, true, 5, 1 << 40, 0.5, 0.1, "text", "a longer text than there is room", Vector3(1, 2, 3), [1, 2], {1: 2}, self]:
		for place: int in [0, 4, 7, 23, 24, 30, -1]:
			var written := room.duplicate()
			print("encode_var ", typeof(v), " ", place, " ", written.encode_var(place, v))
			if not v is Object:
				print(written.hex_encode())
				print(written.has_encoded_var(place), " ", written.decode_var(place), " ", written.decode_var_size(place))


func compressions() -> void:
	var lines := ""
	for i in 40:
		lines += "line %d of a text that repeats; " % (i * i)
	var noise := PackedByteArray()
	for i in 3000:
		noise.append((i * 2654435761) >> 24 if i % 700 < 600 else i)
	var long := PackedByteArray()
	for i in 24:
		long.append_array(noise)
	for given: PackedByteArray in [PackedByteArray(), PackedByteArray([7]), bytes, lines.to_utf8_buffer(), noise, long]:
		var packed := given.compress()
		print("fastlz ", given.size(), " ", packed.size(), " ", hash(packed), " ", packed.slice(0, 40).hex_encode())
		for mode: int in [0, 1, 2, 3, 4, 5]:
			packed = given.compress(mode)
			print(mode, " ", packed.is_empty())
			print(packed.decompress(given.size(), mode) == given, " ", packed.decompress(given.size() + 20, mode).size())
			print(packed.decompress(given.size() - 1, mode).size() if mode != 0 or given.size() > 17 else 0)
			if given.size() < 70000:
				print(packed.decompress_dynamic(-1, mode) == given, " ", packed.decompress_dynamic(given.size() - 1, mode).size())
	for mode in COMPRESSED:
		var given := COMPRESSED[mode].hex_decode()
		for size: int in [5000, 16, 5, 0, -1]:
			# Godot gives bytes that were never written.
			if mode == FileAccess.COMPRESSION_FASTLZ and size == 5:
				continue
			print(mode, " ", size, " ", given.decompress(size, mode).get_string_from_utf8().sha1_text())
			print(mode, " ", size, " ", given.decompress_dynamic(size, mode).get_string_from_utf8().sha1_text())


func broken() -> void:
	for mode in COMPRESSED:
		var given := COMPRESSED[mode].hex_decode()
		for at: int in [0, 1, 2, 3, 4, 5, 6, 7, 20, 60]:
			if at >= given.size():
				continue
			print(mode, " cut ", at, " ", given.slice(0, at).decompress(5000, mode).size())
			if mode != FileAccess.COMPRESSION_BROTLI:
				print(mode, " cut ", at, " ", given.slice(0, at).decompress_dynamic(-1, mode).size())
			for changed: int in [0, 255]:
				var wrong := given.duplicate()
				wrong[at] = changed
				print(mode, " wrong ", at, " ", changed, " ", hash(wrong.decompress(5000, mode)))
				if mode != FileAccess.COMPRESSION_BROTLI:
					print(mode, " wrong ", at, " ", changed, " ", hash(wrong.decompress_dynamic(-1, mode)))
	print(PackedByteArray([255, 255, 255]).decompress_dynamic(-1, FileAccess.COMPRESSION_BROTLI))
