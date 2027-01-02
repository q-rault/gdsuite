# What a PackedDataContainer keeps of an array or a dictionary.

func show(value: Variant, indent := ""):
	if value is PackedDataContainer or value is PackedDataContainerRef:
		print(indent, value.get_class(), " ", value.size())
		for item in value:
			show(item, indent + "  ")
	else:
		print(indent, type_string(typeof(value)), " ", value)

func test():
	var container: Variant = PackedDataContainer.new()
	var source := [1, 2.5, 1 << 40, 0.1, "text", &"name", ^"/a/b:c", null, true, Vector2(1, 2), Rect2(1, 2, 3, 4),
		Vector3(1, 2, 3), Plane(1, 2, 3, 4), Quaternion(), AABB(), Basis(), Transform3D(), Transform2D(),
		PackedByteArray([1, 2]), PackedStringArray(["a"]), PackedColorArray([Color.RED]), Resource.new(), RID(),
		[], {}, [1, [2, [3]]], {"b": 1, "a": [1, 2], 3: {"x": null}, 1.5: 0}]
	print(container.pack(source), " ", container.size())
	source[0] = 99
	show(container)
	print(container[0], " ", container[1.9], " ", container[18][1])
	var table = container[26]
	var names := ["b", "a", "x", "only"]
	print(table[names[0]], " ", table[names[1]][1], " ", table[3][names[2]], " ", table[1.5])
	var keys := []
	for key in table:
		keys.append(key)
	print(keys)

	var held = container[18]
	held.append(7)
	print(held, " ", container[18])
	print(container.pack({"only": [4]}), " ", container.size(), " ", container[names[3]][0])
	# A part keeps what it was taken from, and reads it again.
	print(container.pack([]), " ", container.size())
	for item in container:
		print("never ", item)
	var other: PackedDataContainer = container
	for item in other:
		print("never ", item)
