extends Node

const Log = preload("res://log.gd")
const ItemScript = preload("res://item.gd")

const KEPT = preload("res://plain.res")
const MOVED = preload("uid://binary0moved")
const NAMES = ["label", "list", "table", "words", "costs", "bytes", "ints", "longs", "singles", "doubles",
	"strings", "points", "corners", "fours", "colors", "hidden"]

@export var built_in: ItemScript
@export var spawn: PackedScene

func show_value(value: Variant, indent := "  "):
	if value is Object or value == null:
		print(indent, value.resource_path if value else "null")
		return
	if value is Array:
		print(indent, "array ", len(value), " ", value.is_typed())
		for item in value:
			show_value(item, indent + "  ")
		return
	if value is Dictionary:
		print(indent, "dictionary ", len(value), " ", value.is_typed())
		for key in value:
			show_value(key, indent + "  ")
			show_value(value[key], indent + "    ")
		return
	print(indent, type_string(typeof(value)), " ", value, " ", hash(value))

func show_item(item: ItemScript, values := true):
	print(item.resource_path, " ", item.resource_name, " ", item.get_class(), " ", item.get_script() == ItemScript)
	for key in ["note", "none"]:
		print("  meta ", key, " ", item.get_meta(key, "nothing"))
	if values:
		for key in NAMES:
			print(" ", key)
			show_value(item.get(key))
	print("  next ", item.next.label if item.next else "none")
	for other: ItemScript in item.others:
		print("  other ", other.label, " ", other.resource_path, " ", other == item.next)

func _ready():
	Log.flush()
	show_item(KEPT)
	for path in ["res://compressed.res", "res://swapped.res", "res://relative.res"]:
		show_item(load(path))
		Log.flush()
	show_item(built_in, false)
	print(MOVED.resource_path, " ", MOVED.label, " ", load("uid://binary0moved") == MOVED)
	for path in ["res://holder.res", "res://holder.tres"]:
		var holder: ItemScript = load(path)
		print(path, " ", holder.next == MOVED, " ", holder.next.resource_path)

	# A resource inside a file has one object as long as something uses it.
	var inner: ItemScript = load("res://inner.res").next
	var path := inner.resource_path
	print(path, " ", ResourceLoader.exists(path), " ", load(path) == inner)
	var again: ItemScript = load("res://inner.res")
	print(again.next == inner, " ", again == load("inner.res"))
	inner = load("res://inner.tres").next
	again = load("res://inner.tres")
	print(inner.resource_path, " ", again.next == inner)
	Log.flush()

	var bare: Resource = load("res://values.res")
	print(bare.get_class(), " ", hash(bare.get_meta("list")) == hash(KEPT.list), " ", bare.get_meta("table") == KEPT.table, " ",
		bare.get_meta("colors"), " ", bare.get_meta("strings"))
	var nodes: Node2D = load("res://nodes.scn").instantiate()
	print(nodes.get_node("Branch/Leaf").position, " ", nodes.get_node("Branch/Leaf").is_in_group("leaves"), " ",
		nodes.visibility_changed.is_connected(nodes.queue_redraw))
	nodes.free()
	var model: PackedScene = load("res://model.glb")
	nodes = model.instantiate()
	print(ResourceLoader.exists("res://model.glb"), " ", model.resource_path, " ", nodes.name, " ", nodes.scene_file_path)
	nodes.free()

	for node in [$Part, $Part/Tip, $Heir, $Heir/Tip, $Heir/Late, $Early]:
		print(node.get_path(), " ", node.get_index(), " ", node.position, " ", node.owner.name, " [", node.scene_file_path,
			"] ", node.is_in_group("parts"), " ", node.is_in_group("marked"))
	print($Part.limits, " ", $Heir.limits, " ", $Part.item == $Heir.item, " ", $Part.item.label)
	print($Heir.crowd.map(func(node): return node.name), " ", %Tip.name)
	$Part.strike("world")
	$Heir.strike("heir")
	$Part.limits["low"].append(2)
	var other := load("res://part.scn").instantiate() as Node2D
	print(other.limits, " ", other.get_child_count())
	other.free()
	for scene in [spawn, KEPT.scene]:
		var made: Node = scene.instantiate()
		print(scene.resource_path, " ", made.name, " [", made.scene_file_path, "] ", made.get_child_count())
		made.free()

	for file in ["res://plain.res", "plain.res", "res://folder/../plain.res", "res://none.res", "res://none.scn",
			"res://notes.txt", "res://picture.png", "res://world.gd", "res://mapped.tres", "uid://binary0moved",
			"uid://binary0none"]:
		print(file, " ", ResourceLoader.exists(file))
	var mapped: ItemScript = load("res://mapped.tres")
	print(mapped.label, " ", mapped.resource_path)
	Log.flush()
	for file in ["res://none.res", "res://none.scn", "res://notes.txt", "res://picture.png"]:
		print(load(file))
	get_tree().change_scene_to_file.call_deferred("res://part.scn")

func _on_struck(by: String, times: int, more: String):
	print("struck ", by, " ", times, " ", more)

func _on_heir_struck(by: String):
	print("heir struck ", by)

func _exit_tree():
	print("world leaves")
