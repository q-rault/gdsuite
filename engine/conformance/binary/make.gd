extends SceneTree
## Writes the binary files of this project. Run by compare.py in a copy of it:
## godot --headless --script make.gd

const ItemScript = preload("res://item.gd")
const PLACES = {"uid://binary0world": "res://world.scn", "uid://binary0moved": "res://folder/moved.res"}

func save(what: Resource, path: String, flags := 0):
	if ResourceSaver.save(what, path, flags) != OK:
		push_error("can't save ", path)
		quit(1)

func value_item(label: String) -> ItemScript:
	var item := ItemScript.new()
	item.label = label
	item.resource_name = "named " + label
	item.set_meta("note", Vector3i(1, -2, 3))
	var vector := Vector3(0.1, -2.5, 1e6)
	var basis := Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9.5))
	item.list = [null, true, false, 0, -1, 2147483647, -2147483648, 2147483648, -9223372036854775807 - 1, 0.1, 0.5,
		-0.0, INF, -INF, 1e15, 0.1 + 0.2, "", "text é 😀\n", &"name", ^"", ^".", ^"/root/a b", ^"../x:position:x", ^":rotation",
		Vector2(0.1, 2), Vector2i(-1, 2147483647), Rect2(1, 2, 3.5, 4), Rect2i(-1, 2, 3, 4), vector, Vector3i(-7, 8, 9),
		Vector4(1, 2, 3, 0.1), Vector4i(1, -2, 3, 4), Transform2D(0.3, Vector2(4, 5)), Plane(1, 2, 3, 4),
		Quaternion(0.1, 0.2, 0.3, 0.4), AABB(vector, Vector3.ONE), basis, Transform3D(basis, vector),
		Projection(Vector4(1, 2, 3, 4), Vector4(5, 6, 7, 8), Vector4(9, 10, 11, 12), Vector4(13, 14, 15, 16)),
		Color(0.1, 2, -1, 0.5), [1, [2, [3]]], {1: {"two": [3]}}, PackedByteArray([1, 2, 3]), PackedVector2Array()]
	item.table = {"b": 1, &"a": 2, 3: "three", Vector2i(1, 2): [], null: null, 1.5: {}}
	item.words = [&"one", &"two"]
	item.costs = {"z": 1, "a": 0.1}
	item.bytes = PackedByteArray([0, 255, 128, 7, 9])
	item.ints = PackedInt32Array([1, -2, 2147483647])
	item.longs = PackedInt64Array([1, -2, 9223372036854775807])
	item.singles = PackedFloat32Array([0.1, -2.5])
	item.doubles = PackedFloat64Array([0.1, 1.0 / 3.0])
	item.strings = PackedStringArray(["", "é", "long enough"])
	item.points = PackedVector2Array([Vector2(0.1, 2), Vector2(-3, 4)])
	item.corners = PackedVector3Array([vector])
	item.fours = PackedVector4Array([Vector4(1, 2, 3, 4)])
	item.colors = PackedColorArray([Color(0.1, 0.2, 0.3), Color.RED])
	return item

func named(label: String) -> ItemScript:
	var item := ItemScript.new()
	item.label = label
	return item

func child(node: Node, name: String, parent: Node, root: Node) -> Node:
	node.name = name
	parent.add_child(node)
	node.owner = root
	return node

func pack(root: Node) -> PackedScene:
	var scene := PackedScene.new()
	if scene.pack(root) != OK:
		push_error("can't pack ", root.name)
	root.free()
	return scene

func saved(root: Node, path: String, flags := 0) -> PackedScene:
	save(pack(root), path, flags)
	return load(path)

func _initialize():
	DirAccess.make_dir_absolute("res://folder")
	DirAccess.make_dir_absolute("res://.godot")
	var small := Node2D.new()
	small.name = "Small"
	child(Node.new(), "Inside", small, small)
	var inside := pack(small)

	var shared := named("shared")
	save(shared, "res://shared.res")
	shared = load("res://shared.res")
	var item := value_item("plain")
	# Copies of these two are in engine/tests/binary, for the Rust tests.
	var bare := Resource.new()
	bare.set_meta("list", item.list)
	bare.set_meta("table", item.table)
	bare.set_meta("colors", PackedColorArray([Color.RED]))
	bare.set_meta("strings", PackedStringArray(["a", "é"]))
	save(bare, "res://values.res")
	var nodes := Node2D.new()
	nodes.name = "Nodes"
	nodes.visibility_changed.connect(nodes.queue_redraw, CONNECT_PERSIST)
	var branch := child(Node.new(), "Branch", nodes, nodes)
	var leaf: Node2D = child(Node2D.new(), "Leaf", branch, nodes)
	leaf.position = Vector2(1, 2)
	leaf.add_to_group("leaves", true)
	save(pack(nodes), "res://nodes.scn", ResourceSaver.FLAG_COMPRESS)
	item.next = named("inner")
	item.others = [item.next, shared, named("last")]
	item.scene = inside
	save(item, "res://plain.res")

	item = value_item("compressed")
	# More than one block, and a number that doesn't repeat.
	for i in 3000:
		item.ints.append(hash(i))
	item.strings.append("same ".repeat(3000))
	save(item, "res://compressed.res", ResourceSaver.FLAG_COMPRESS)
	item = value_item("swapped")
	# Godot reads their bytes in the wrong order, which makes very large numbers.
	item.doubles = PackedFloat64Array()
	save(item, "res://swapped.res", ResourceSaver.FLAG_SAVE_BIG_ENDIAN)
	item = named("relative")
	item.next = shared
	save(item, "res://relative.res", ResourceSaver.FLAG_RELATIVE_PATHS)
	item = named("inner file")
	item.next = named("its inner")
	save(item, "res://inner.res")
	save(item, "res://inner.tres")
	save(named("mapped"), "res://folder/export.res", ResourceSaver.FLAG_COMPRESS)

	# A file that moved after the one that uses it was saved.
	save(named("moved"), "res://before.res")
	item = named("holder")
	item.next = load("res://before.res")
	save(item, "res://holder.res")
	DirAccess.rename_absolute("res://before.res", "res://folder/moved.res")
	var bytes := FileAccess.get_file_as_bytes("res://holder.res")
	var old := "res://before.res".to_utf8_buffer()
	var at := 0
	while bytes.slice(at, at + old.size()) != old:
		at += 1
	bytes.encode_s64(at + old.size() + 1, ResourceUID.text_to_id("uid://binary0moved"))
	FileAccess.open("res://holder.res", FileAccess.WRITE).store_buffer(bytes)
	var cache := FileAccess.open("res://.godot/uid_cache.bin", FileAccess.WRITE)
	cache.store_32(PLACES.size())
	for uid in PLACES:
		ResourceUID.add_id(ResourceUID.text_to_id(uid), PLACES[uid])
		cache.store_64(ResourceUID.text_to_id(uid))
		cache.store_32(len(PLACES[uid]))
		cache.store_buffer(PLACES[uid].to_utf8_buffer())
	cache.close()

	var Part := load("res://part.gd")
	var part: Node2D = Part.new()
	part.name = "Part"
	part.position = Vector2(1, 2)
	part.add_to_group("parts", true)
	var tip: Node2D = child(Node2D.new(), "Tip", part, part)
	tip.unique_name_in_owner = true
	part.target = tip
	part.item = named("of the part")
	var scene := saved(part, "res://part.scn")

	# A scene that inherits it, as the editor saves one.
	var text := FileAccess.open("res://heir.tscn", FileAccess.WRITE)
	text.store_string("""[gd_scene format=3]

[ext_resource type="PackedScene" path="res://part.scn" id="1"]

[node name="Heir" node_paths=PackedStringArray("crowd") instance=ExtResource("1")]
crowd = [NodePath("Tip"), NodePath("Late")]
limits = {"low": [5]}

[node name="Tip" parent="." index="0" groups=["marked"]]
position = Vector2(7, 7)

[node name="Late" type="Node2D" parent="." index="1"]
""")
	text.close()
	save(load("res://heir.tscn"), "res://heir.scn", ResourceSaver.FLAG_COMPRESS)

	text = FileAccess.open("res://world.tscn", FileAccess.WRITE)
	text.store_string("""[gd_scene format=3]

[ext_resource type="Script" path="res://world.gd" id="1"]
[ext_resource type="PackedScene" path="res://part.scn" id="2"]
[ext_resource type="PackedScene" path="res://heir.scn" id="3"]
[ext_resource type="Script" path="res://item.gd" id="4"]

[sub_resource type="Resource" id="inner"]
script = ExtResource("4")
label = "inside the scene"

[node name="World" type="Node"]
script = ExtResource("1")
built_in = SubResource("inner")
spawn = ExtResource("3")

[node name="Part" parent="." instance=ExtResource("2")]

[node name="Tip" parent="Part" index="0" groups=["marked"]]
position = Vector2(3, 4.5)

[node name="Heir" parent="." instance=ExtResource("3")]
position = Vector2(-1, 0)
unique_name_in_owner = true

[node name="Early" type="Node2D" parent="." index="0"]

[node name="Tip" type="Node2D" parent="Early"]
unique_name_in_owner = true

[connection signal="struck" from="Part" to="." method="_on_struck" binds= ["bound"]]
[connection signal="struck" from="Heir" to="." method="_on_heir_struck" unbinds=1]

[editable path="Part"]
""")
	text.close()
	save(load("res://world.tscn"), "res://world.scn")
	quit()
