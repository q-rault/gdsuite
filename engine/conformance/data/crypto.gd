extends RefCounted
## Base64, hashes, codes of authentication and AES.

const STEPS := [
	"base64", "wrong_base64", "variants", "wrong_variants", "hashes", "wrong_hashes", "hmac", "wrong_hmac", "aes", "aes_parts", "wrong_aes", "crypto",
]


func bytes(size: int) -> PackedByteArray:
	var found := PackedByteArray()
	for i in size:
		found.append((i * 37 + 11) % 256)
	return found


func base64() -> void:
	for size in 7:
		var text := Marshalls.raw_to_base64(bytes(size))
		print(text, " ", Marshalls.base64_to_raw(text))
	print(Marshalls.raw_to_base64(bytes(300)))
	for text: String in ["", "a", "é😀", "some longer text"]:
		print(Marshalls.utf8_to_base64(text), " ", Marshalls.base64_to_utf8(Marshalls.utf8_to_base64(text)))
	for text: String in ["AQID\nBAUG", "AQID\r\nBAUG", "AQID  \nBAUG", "AQID  ", "  \nAQID", "A\nQID", "AQ=\n=", "\n", " ", "AQID\r\n"]:
		print(text.c_escape(), " ", Marshalls.base64_to_raw(text))


func wrong_base64() -> void:
	for text: String in ["A", "AQ", "AQI", "AQ=", "A===", "====", "AQ==A", "AQ ==", "A?ID", "AQIDé", "é", "AQID\rBAUG", " AQID", "AQID A", "=AQI", "AQID=", "AQIDA=", "AR==", "gICA", "wyg="]:
		print(text.c_escape(), " ", Marshalls.base64_to_raw(text))
		print(Marshalls.base64_to_utf8(text))
		print(Marshalls.base64_to_variant(text))


func variants() -> void:
	for value: Variant in [null, 1, "a", [1, {"b": Vector2(1, 2)}], PackedInt32Array([1, 2]), 1.5, &"n"]:
		var text := Marshalls.variant_to_base64(value)
		print(text, " ", var_to_str(Marshalls.base64_to_variant(text)))
	var resource := Resource.new()
	resource.resource_name = "named"
	var text := Marshalls.variant_to_base64(resource, true)
	print(text)
	print(Marshalls.base64_to_variant(text, true).resource_name)


func wrong_variants() -> void:
	print(Marshalls.base64_to_variant(Marshalls.variant_to_base64(Resource.new(), true)))
	print(Marshalls.base64_to_variant("AQI="))
	var list := []
	list.append(list)
	print(Marshalls.variant_to_base64(list).length())
	list.clear()


func hashes() -> void:
	for type in 3:
		var context := HashingContext.new()
		print(context.start(type), context.finish().hex_encode())
		print(context.start(type), context.update(bytes(10)), context.update(bytes(100)), context.finish().hex_encode())
		print(context.start(type), context.update("abc".to_utf8_buffer()), context.finish().hex_encode())
	print("abc".md5_text(), "abc".sha1_text(), "abc".sha256_text())


func wrong_hashes() -> void:
	var context := HashingContext.new()
	print(context.update(bytes(1)), context.finish())
	var type := 3
	print(context.start(type))
	type = -1
	print(context.start(type))
	print(context.start(0), context.start(1), context.update(PackedByteArray()), context.finish().hex_encode())
	print(context.finish())


func hmac() -> void:
	for type in [HashingContext.HASH_SHA1, HashingContext.HASH_SHA256]:
		for size: int in [1, 20, 63, 64, 65, 200, 8191, 8192]:
			var context := HMACContext.new()
			print(size, context.start(type, bytes(size)), context.update(bytes(5)), context.update(bytes(70)), context.finish().hex_encode())
			print(Crypto.new().hmac_digest(type, bytes(size), bytes(75)).hex_encode())
	var empty := HMACContext.new()
	print(empty.start(1, bytes(3)), empty.finish().hex_encode(), empty.start(2, bytes(3)), empty.finish().hex_encode())


func wrong_hmac() -> void:
	var context := HMACContext.new()
	print(context.update(bytes(1)), context.finish())
	for type in [0, 3, -1]:
		print(context.start(type, bytes(3)))
		print(Crypto.new().hmac_digest(type, bytes(3), bytes(3)))
	print(context.start(1, PackedByteArray()))
	print(context.start(1, bytes(3)), context.start(1, bytes(3)), context.update(PackedByteArray()), context.finish().hex_encode())
	print(Crypto.new().hmac_digest(1, bytes(3), PackedByteArray()), Crypto.new().hmac_digest(1, PackedByteArray(), bytes(3)))


func aes() -> void:
	for size: int in [16, 32]:
		for cbc: bool in [false, true]:
			var context := AESContext.new()
			var iv := bytes(16) if cbc else PackedByteArray()
			var modes := [AESContext.MODE_CBC_ENCRYPT, AESContext.MODE_CBC_DECRYPT] if cbc else [AESContext.MODE_ECB_ENCRYPT, AESContext.MODE_ECB_DECRYPT]
			print(context.start(modes[0], bytes(size), iv))
			var hidden := context.update(bytes(48))
			context.finish()
			print(hidden.hex_encode())
			print(context.start(modes[1], bytes(size), iv), context.update(hidden) == bytes(48))
			context.finish()


func aes_parts() -> void:
	for mode: int in [AESContext.MODE_ECB_ENCRYPT, AESContext.MODE_ECB_DECRYPT, AESContext.MODE_CBC_ENCRYPT, AESContext.MODE_CBC_DECRYPT]:
		var context := AESContext.new()
		print(context.start(mode, bytes(32), bytes(16) if mode >= 2 else PackedByteArray()))
		print(context.update(bytes(16)).hex_encode(), " ", context.update(PackedByteArray()), " ", context.update(bytes(32)).hex_encode())
		context.finish()
		context.finish()


func wrong_aes() -> void:
	var context := AESContext.new()
	print(context.update(bytes(16)), context.get_iv_state())
	var mode := 4
	print(context.start(mode, bytes(16)))
	mode = -1
	print(context.start(mode, bytes(16)))
	for size: int in [0, 15, 24, 33]:
		print(context.start(0, bytes(size)))
	print(context.start(2, bytes(16)), context.start(2, bytes(16), bytes(15)), context.start(3, bytes(16), bytes(17)))
	print(context.start(0, bytes(16), bytes(3)), context.start(0, bytes(16)))
	print(context.update(bytes(15)), context.update(bytes(16)).hex_encode())
	context.finish()
	print(context.update(bytes(16)))


func crypto() -> void:
	var made := Crypto.new()
	print(made.get_class(), made.generate_random_bytes(0), made.generate_random_bytes(20).size(), made.generate_random_bytes(5000).size())
	print(made.generate_random_bytes(16) == made.generate_random_bytes(16))
	var size := -1
	print(made.generate_random_bytes(size))
	print(made.constant_time_compare(bytes(5), bytes(5)), made.constant_time_compare(bytes(5), bytes(6)), made.constant_time_compare(bytes(2), PackedByteArray([1, 2])))
	print(made.constant_time_compare(PackedByteArray(), PackedByteArray()))
