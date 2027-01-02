extends Node

const ItemScript = preload("res://item.gd")
const PartScript = preload("res://part.gd")
const Show = preload("res://show.gd")
const More = preload("res://more.gd")
const Copies = preload("res://copies.gd")

var files: Array[String] = []

func save(title: String, what: Resource, path := "", flags := 0):
	var error := ResourceSaver.save(what, path, flags)
	print(title, " ", path, ": ", error)
	if error == OK and path and not path in files:
		files.append(path)

func both(title: String, what: Resource, name: String, flags := 0):
	save(title, what, "user://%s.tres" % name, flags)
	save(title, what, "user://%s.res" % name, flags)

func values() -> Array:
	var vector := Vector3(0.1, -2.5, 1e6)
	var basis := Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9.5))
	return [null, true, false, 0, -1, 2147483647, -2147483648, 2147483648, -9223372036854775807 - 1, 0.1, 0.5,
		-0.0, INF, -INF, 1e15, 1e16, 1e-5, 123456789.125, 0.1 + 0.2, 3.3e38, "", "text é 😀\n\"\\", &"name", ^"", ^".", ^"/root/a b",
		^"../x:position:x", ^":rotation", Vector2(0.1, 2), Vector2i(-1, 2147483647), Rect2(1, 2, 3.5, 4), Rect2i(-1, 2, 3, 4), vector,
		Vector3i(-7, 8, 9), Vector4(1, 2, 3, 0.1), Vector4i(1, -2, 3, 4), Transform2D(0.3, Vector2(4, 5)), Plane(1, 2, 3, 4),
		Quaternion(0.1, 0.2, 0.3, 0.4), AABB(vector, Vector3.ONE), basis, Transform3D(basis, vector),
		Projection(Vector4(1, 2, 3, 4), Vector4(5, 6, 7, 8), Vector4(9, 10, 11, 12), Vector4(13, 14, 15, 16)),
		Color(0.1, 2, -1, 0.5), [1, [2, [3]]], {1: {"two": [3]}}, PackedByteArray([1, 2, 3]), PackedVector2Array(),
		PackedInt32Array([1, -2]), PackedInt64Array([1, 9223372036854775807]), PackedFloat32Array([0.1, INF]),
		PackedFloat64Array([0.1, 1.0 / 3.0]), PackedStringArray(["", "é\n"]), PackedVector2Array([Vector2(0.1, 2)]),
		PackedVector3Array([vector]), PackedColorArray([Color.RED])]

func bare(name: String, value) -> Resource:
	var resource := Resource.new()
	resource.set_meta(name, value)
	return resource

func item(label: String) -> ItemScript:
	var made := ItemScript.new()
	made.label = label
	return made

func save_values():
	both("empty", Resource.new(), "empty")
	both("values", bare("list", values()), "values")
	both("keys", bare("table", {"b": 1, &"c": 2, 3: "three", Vector2i(1, 2): [], null: null, 1.5: {}, "a": &"x"}), "keys")
	both("bytes", bare("bytes", PackedByteArray(range(65))), "bytes")
	both("few bytes", bare("bytes", PackedByteArray(range(64))), "few")
	both("fours", bare("fours", PackedVector4Array([Vector4(1, 2, 3, 0.1)])), "fours")
	var odd := bare("zebra", 1)
	odd.set_meta("apple", 2)
	odd.set_meta("é", 3)
	odd.set_meta("9", 4)
	odd.set_meta("gone", 4)
	odd.set_meta("gone", null)
	print(odd.get_meta_list(), odd.get_meta("gone", null), odd.get_meta("gone", 5))
	odd.resource_name = "a \"name\"\n"
	both("names", odd, "names")
	var typed: Array[Vector2i] = [Vector2i(1, 2)]
	var table: Dictionary[StringName, Array] = {&"a": [1]}
	both("typed", bare("typed", [typed, table, Array([], TYPE_OBJECT, "Resource", ItemScript),
		Array([], TYPE_OBJECT, "Node", null), Dictionary({}, TYPE_INT, "", null, TYPE_OBJECT, "Resource", ItemScript)]), "typed")
	var swapped := bare("list", values())
	save("swapped", swapped, "user://swapped.res", ResourceSaver.FLAG_SAVE_BIG_ENDIAN)
	var large := bare("list", values())
	large.set_meta("text", "same ".repeat(3000))
	large.set_meta("numbers", PackedInt32Array(range(3000).map(func(i): return hash(i))))
	save("compressed", large, "user://compressed.res", ResourceSaver.FLAG_COMPRESS)
	save("compressed and swapped", large, "user://both.res", ResourceSaver.FLAG_COMPRESS | ResourceSaver.FLAG_SAVE_BIG_ENDIAN)
	var unsaved := bare("rid", RID())
	unsaved.set_meta("callable", save_values)
	unsaved.set_meta("signal", ready)
	both("unsaved", unsaved, "unsaved")

func save_items():
	both("defaults", item("none"), "defaults")
	var changed := item("changed")
	changed.kind = ItemScript.Kind.RARE
	changed.level = 4
	changed.kept = 5
	changed.untyped = [1]
	changed.words = []
	changed.costs = {"z": 1, "a": 0.1}
	changed.hidden = 9
	changed.where = Vector2(1, 3)
	changed.named = []
	changed.counted = 3
	changed.__editor_note = "note"
	both("changed", changed, "changed")
	both("without notes", changed, "without", ResourceSaver.FLAG_OMIT_EDITOR_PROPERTIES)
	var shared := item("shared")
	var deep := item("deep")
	deep.next = shared
	changed.next = deep
	changed.others = [shared, Resource.new(), null, deep]
	changed.bases = [shared]
	changed.script_file = ItemScript
	changed.table = {"shared": shared, shared: [deep]}
	both("inner", changed, "inner")
	print([shared.resource_scene_unique_id == "", shared.resource_path, changed.resource_path])
	var skipped := item("skipped")
	skipped.set_meta("_skip_save_", true)
	changed.next = skipped
	both("skipped", changed, "skipped")
	# Resources of other files.
	save("part", shared, "res://folder/shared.tres")
	save("script user", item("other"), "res://folder/other.res")
	var holder := item("holder")
	holder.next = load("res://folder/shared.tres")
	holder.others = [load("res://folder/other.res"), holder.next, load("res://part.tscn")]
	holder.scene = load("res://part.tscn")
	both("holder", holder, "holder")
	save("holder again", holder, "user://holder.tres")
	save("in the project", holder, "res://holder.tres")
	save("relative path", holder, "folder/holder.tres")
	save("relative resources", holder, "res://relative.res", ResourceSaver.FLAG_RELATIVE_PATHS)
	save("relative from a folder", holder, "res://folder/relative.res", ResourceSaver.FLAG_RELATIVE_PATHS)
	var loaded: ItemScript = load("res://holder.tres")
	print(loaded.resource_path, " ", loaded.next == holder.next, " ", loaded.changes)
	loaded.label = "edited"
	loaded.others.reverse()
	save("edited", loaded)
	save("elsewhere", loaded, "user://elsewhere.tres")
	for file in ["user://inner.tres", "user://inner.res"]:
		loaded = load(file)
		loaded.others.append(item("new one"))
		save("more", loaded)
		print(loaded.next.resource_path.begins_with(file + "::"), " ", loaded.next.is_built_in())

func save_paths():
	var moved := item("moved")
	save("change path", moved, "user://moved.tres", ResourceSaver.FLAG_CHANGE_PATH)
	print([moved.resource_path])
	save("to its path", moved)
	moved.resource_path = "user://moved.tres"
	save("to its path", moved)
	print([moved.resource_path, load("user://moved.tres") == moved])
	moved.label = "moved again"
	save("upper case", moved, "user://UPPER.TRES")
	var other := item("other")
	other.resource_path = "user://moved.tres"
	print([other.resource_path])
	other.take_over_path("user://moved.tres")
	print([other.resource_path, moved.resource_path, load("user://moved.tres") == other])
	moved.next = item("replaced")
	save("replaced", moved, "res://replaced.tres", ResourceSaver.FLAG_REPLACE_SUBRESOURCE_PATHS)
	print(moved.next.resource_path == "res://replaced.tres::" + moved.next.resource_scene_unique_id)
	save("replaced", moved, "res://replaced.res", ResourceSaver.FLAG_REPLACE_SUBRESOURCE_PATHS)
	print(moved.next.resource_path.get_slice("::", 0))
	# The names that a resource has in files.
	moved.next = null
	moved.resource_scene_unique_id = "chosen_1"
	save("chosen", moved, "user://chosen.res")
	other = item("with its name")
	other.resource_scene_unique_id = "chosen_1"
	moved.next = other
	other.next = item("twice")
	other.next.resource_scene_unique_id = "chosen_1"
	both("same names", moved, "same")
	other.resource_scene_unique_id = "not valid"
	print([other.resource_scene_unique_id.length(), moved.resource_scene_unique_id])
	print(Resource.generate_scene_unique_id().length())

func save_errors():
	var made := item("made")
	save("nothing", null, "user://nothing.tres")
	save("no path", Resource.new())
	for path in ["user://a.foo", "user://a.tscn", "user://a.scn", "user://a", "user://none/a.tres", "user://none/a.res"]:
		save("refused", made, path)
	save("refused", PackedScene.new(), "user://scene.tres")
	made.next = made
	both("itself", made, "itself")
	made.take_over_path("user://itself.tres")
	save("itself", made)
	made.take_over_path("user://itself.res")
	save("itself", made)
	made.next = null
	made.set_meta("node", self)
	save("a node", made, "user://node.res")
	for resource in [made, PackedScene.new(), AudioStreamWAV.new()]:
		print(ResourceSaver.get_recognized_extensions(resource))

func load_again():
	save("first", item("first"), "user://again.tres")
	var first: ItemScript = load("user://again.tres")
	save("second", item("second"), "user://again.tres")
	print(load("user://again.tres").label)
	var fresh: ItemScript = ResourceLoader.load("user://again.tres", "", ResourceLoader.CACHE_MODE_IGNORE)
	print([fresh.label, fresh == first, fresh.resource_path, first.label, load("user://again.tres") == first])
	var same: ItemScript = ResourceLoader.load("user://again.tres", "Resource", ResourceLoader.CACHE_MODE_REPLACE)
	print([same.label, same == first, first.label])
	save("first", item("first"), "user://again.res")
	first = load("user://again.res")
	save("second", item("second"), "user://again.res")
	same = ResourceLoader.load("user://again.res", "", ResourceLoader.CACHE_MODE_REPLACE)
	print([same.label, same == first, first.label])
	print(load("user://missing.tres"), load("user://missing.foo"), ResourceLoader.load("user://missing.res"))
	print(ResourceLoader.load("user://missing.tres", "PackedScene"), ResourceLoader.load("user://again.tres", "PackedScene"))
	print(ResourceLoader.load("user://again.tres", "PackedScene", ResourceLoader.CACHE_MODE_IGNORE))
	var copy := item("copy")
	copy.copy_from_resource(first)
	print([copy.label, copy.resource_path])

func child(name: String, node: Node, parent: Node, root: Node) -> Node:
	node.name = name
	parent.add_child(node)
	node.owner = root
	return node

func pack(title: String, root: Node, path: String) -> PackedScene:
	var scene := PackedScene.new()
	print(title, ": ", scene.pack(root), " ", scene.can_instantiate())
	save(title, scene, "user://%s.tscn" % path)
	save(title, scene, "user://%s.scn" % path)
	return scene

func save_scenes():
	var scene := PackedScene.new()
	save("empty scene", scene, "user://none.tscn")
	save("empty scene", scene, "user://none.scn")
	print(scene.pack(null), scene.can_instantiate(), scene.instantiate())
	for file in ["part", "whole"]:
		scene = load("res://%s.tscn" % file)
		save("loaded", scene, "user://%s.tscn" % file)
		save("loaded", scene, "user://%s.scn" % file)
		save("loaded", scene, "user://%s.res" % file)
	var whole: Node = scene.instantiate()
	add_child(whole)
	whole.get_node("Part/Tip").position = Vector2(8, 8)
	whole.struck.emit("world")
	pack("live", whole, "live")

	var root := PartScript.new()
	root.name = "Root"
	root.add_to_group("kept", true)
	root.add_to_group("lost")
	root.item = item("of the root")
	var branch := child("Branch", Node.new(), root, root)
	var leaf: Node2D = child("Leaf", Node2D.new(), branch, root)
	leaf.position = Vector2(0.1, 0.2)
	leaf.rotation = 1
	leaf.scale = Vector2(2, 1)
	leaf.unique_name_in_owner = true
	leaf.visible = false
	child("Lost", Node.new(), branch, null)
	root.target = leaf
	root.crowd = [leaf, root]
	root.known = {"leaf": leaf, "none": null}
	root.speed = 1.5000001
	root.limits = [1, 2]
	root.set_meta("note", {"item": root.item})
	leaf.visibility_changed.connect(root.queue_redraw, CONNECT_PERSIST)
	leaf.visibility_changed.connect(branch.queue_free)
	root.struck.connect(root._on_struck.bind("bound"), CONNECT_PERSIST | CONNECT_DEFERRED)
	root.struck.connect(root._on_struck, CONNECT_PERSIST)
	root.renamed.connect(leaf.hide.unbind(1), CONNECT_PERSIST)
	var part: Node = load("res://part.tscn").instantiate()
	child("First", part, root, root)
	part.position = Vector2(5, 5)
	part = load("res://part.tscn").instantiate()
	child("Second", part, branch, root)
	part.get_node("Tip").position = Vector2(6, 6)
	child("Extra", Node.new(), part.get_node("Tip"), root)
	root.set_editable_instance(part, true)
	var made := pack("made", root, "made")
	print(root.is_editable_instance(part), " ", root.is_editable_instance(branch))
	root.free()
	var again := made.instantiate()
	add_child(again)
	Show.tree(again)
	again.struck.emit("me")
	remove_child(whole)
	Show.tree(whole)
	again.free()
	whole.free()
	var sound: AudioStreamWAV = load("res://click.tres")
	save("sound", sound, "user://click.tres")
	save("sound", sound, "user://click.sample")

func read():
	var text := ["user://%s.tres", "user://%s.res"]
	for name in ["empty", "values", "keys", "bytes", "few", "fours", "names", "typed", "unsaved", "defaults", "changed", "without",
			"inner", "skipped", "holder", "same", "itself"]:
		for path in text:
			Show.show(path % name, load(path % name))
	for path in ["swapped.res", "compressed.res", "both.res", "moved.tres", "UPPER.TRES", "chosen.res", "elsewhere.tres", "node.res",
			"again.tres", "again.res", "click.tres", "click.sample"]:
		Show.show(path, load("user://" + path))
	for path in ["folder/shared.tres", "folder/other.res", "holder.tres", "folder/holder.tres", "replaced.tres", "replaced.res"]:
		Show.show(path, load("res://" + path))
	for path in ["part.tscn", "part.scn", "part.res", "whole.tscn", "whole.scn", "whole.res", "live.tscn", "live.scn", "made.tscn", "made.scn"]:
		print(path)
		var node: Node = load("user://" + path).instantiate()
		Show.tree(node)
		node.struck.emit(path)
		node.free()

func _ready():
	if OS.get_cmdline_user_args() == PackedStringArray(["reading"]):
		read()
		More.read()
		Copies.read()
		return
	save_values()
	save_items()
	save_paths()
	save_errors()
	load_again()
	save_scenes()
	More.save(self)
	Copies.save(self)
	print(files.size(), " files")
