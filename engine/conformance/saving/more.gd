extends RefCounted

const Odd = preload("res://odd.gd")
const ItemScript = preload("res://item.gd")
const PartScript = preload("res://part.gd")
const Show = preload("res://show.gd")

static func odd() -> Odd:
	var odd := Odd.new()
	for property in odd.get_property_list():
		if property.usage & PROPERTY_USAGE_SCRIPT_VARIABLE:
			var value = odd.get(property.name)
			match typeof(value):
				TYPE_BOOL: odd.set(property.name, not value)
				TYPE_INT, TYPE_FLOAT: odd.set(property.name, value + 1)
				TYPE_STRING: odd.set(property.name, value + "!")
				TYPE_ARRAY, TYPE_PACKED_STRING_ARRAY: odd.set(property.name, [])
				TYPE_DICTIONARY: odd.set(property.name, {})
	return odd

static func save(world):
	world.both("odd", Odd.new(), "odd")
	world.both("odd and changed", odd(), "odder")
	var same := Odd.new()
	same.names = ["a", "b"]
	same.nested = {"a": [1, {"b": 2}]}
	same.single = 1.0
	same.real = 1
	same.name = "name"
	world.both("odd and the same", same, "same_odd")

	var heir: PackedScene = load("res://heir.tscn")
	world.save("heir", heir, "user://heir.tscn")
	world.save("heir", heir, "user://heir.scn")
	var node := heir.instantiate()
	world.add_child(node)
	world.pack("live heir", node, "live_heir")
	world.save("heir after", heir, "user://heir_after.tscn")
	node.free()

	var root := Node3D.new()
	root.name = "Space"
	var near: Node3D = world.child("Near", Node3D.new(), root, root)
	near.position = Vector3(1, 2, 3)
	near.rotation = Vector3(0.1, 0.2, 0.3)
	near.process_priority = 4
	near.process_mode = Node.PROCESS_MODE_DISABLED
	var far: Node3D = world.child("Far \"quoted\"", Node3D.new(), near, root)
	far.scale = Vector3(2, 2, 2)
	far.unique_name_in_owner = true
	var player: AudioStreamPlayer2D = world.child("Player", AudioStreamPlayer2D.new(), root, root)
	player.stream = load("res://click.tres")
	world.child("Quiet", AudioStreamPlayer2D.new(), root, root)
	var same_item := ItemScript.new()
	for i in 2:
		var part: Node2D = world.child("Part%d" % i, PartScript.new(), root, root)
		part.item = same_item
		part.set_meta("list", [1, 2])
	world.pack("space", root, "space")
	# Scenes inside a resource, and a resource of a scene.
	var inside := PackedScene.new()
	inside.pack(near)
	print(inside.can_instantiate())
	near.owner = null
	var holder := ItemScript.new()
	holder.scene = inside
	world.both("scene inside", holder, "scene_inside")
	var bundle: Dictionary = inside._bundled
	print(bundle.node_count, " ", bundle.names, " ", bundle.node_paths, " ", bundle.version)
	root.free()

	var other := Resource.new()
	print(other.copy_from_resource(inside), " ", other.copy_from_resource(null))
	other.resource_name = "other"
	other.set_meta("kept", 1)
	var copied := Resource.new()
	copied.set_meta("before", 1)
	print(copied.copy_from_resource(other), " ", copied.resource_name, " ", copied.get_meta_list())
	world.save("bundled", other, "user://bundled.tres", ResourceSaver.FLAG_BUNDLE_RESOURCES)
	world.save("local", ResourceLoader.load("user://odd.tres", "", 0), "user://odd_again.tres", ResourceSaver.FLAG_CHANGE_PATH)
	world.save("refused and moved", other, "user://none/other.tres", ResourceSaver.FLAG_CHANGE_PATH)
	print(other.resource_path)
	var order := ["10_b", "2_a", "Shader", "x"]
	for i in 12:
		var one := Resource.new()
		world.save("one", one, "user://one%d.tres" % i)
		one.take_over_path("user://one%d.tres" % i)
		order.append(one)
	world.both("many", world.bare("many", order), "many")

static func read():
	for name in ["odd", "odder", "same_odd", "scene_inside", "many"]:
		for extension in ["tres", "res"]:
			Show.show(name, load("user://%s.%s" % [name, extension]))
	for path in ["heir.tscn", "heir.scn", "live_heir.tscn", "live_heir.scn", "heir_after.tscn"]:
		var node: Node = load("user://" + path).instantiate()
		Show.tree(node)
		node.free()
	for path in ["space.tscn", "space.scn"]:
		var node: Node = load("user://" + path).instantiate()
		for child in [node] + node.get_children() + node.get_child(0).get_children():
			print(child.name, " ", child.get_class(), " ", child.transform if child is Node3D else null, " ", child.process_mode)
		node.free()
