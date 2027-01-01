extends Node

const Unit = preload("res://unit.gd")

@export var spawn: PackedScene
@export var basis := Basis()
@export var frame := Transform3D()
@export var bytes := PackedByteArray()
@export var points := PackedVector2Array()
@export var colors: Dictionary[String, Color] = {}

func _ready():
	print(basis, " ", frame)
	print(bytes, " ", points, " ", colors)
	print(get_tree().get_nodes_in_group("units"). map(func(n): return n.name))
	print(get_node("Right/Tip/Mark").get_meta("list"), " ", $Right/Tip/Mark.get_meta("color"))
	print($Left.stats == $Right.stats, " ", $Left.stats.resource_name, " ", $Left.stats.resource_path)
	print($Left.stats.tags, " ", $Left.stats.bonus.resource_path)
	print($Left.limits, " ", $Right.limits)
	$Left.limits["low"] = 9
	print($Left.limits, " ", $Right.limits)
	$Left.strike(3)
	$Right.strike(4)
	var unit: Unit = spawn.instantiate()
	unit.name = "Left"
	unit.label = "spawned"
	add_child(unit)
	print(unit.get_index(), " ", unit.name.begins_with("@Node2D@"), " ", unit.is_in_group("units"))
	var again := load("res://unit.tscn")
	print(again == spawn, " ", get_tree().get_node_count_in_group("units"))
	get_tree().call_group("units", "strike", 1)
	get_tree().set_group("units", "side", 1)
	print($Left.side, " ", get_tree().get_first_node_in_group("marks").get_path())
	print(get_tree().root.get_children().map(func(n): return str(n.name, ":", n.get_child_count())))
	print(Registry.seen)
	print(ResourceLoader.exists("res://unit.tscn"), " ", ResourceLoader.exists("res://none.tscn"))

func _on_hit(amount: int, who: String, times: int):
	print("hit ", amount, " ", who, " ", times)

func _on_right_hit():
	print("right was hit")
