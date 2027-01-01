extends Node2D

const Stats = preload("res://stats.gd")

signal hit(amount: int)

enum Side { LEFT, RIGHT }

@export var stats: Stats
@export var side: int = Side.LEFT
@export var label := "none":
	set(value):
		print("label ", label, " -> ", value, " in tree ", is_inside_tree())
		label = value
@export var target: Node
@export var others: Array[Node2D] = []
@export var path: NodePath
@export var limits := {"low": 1}
@onready var tip: Node2D = $Tip
@onready var mark = %Mark

func _init():
	print("unit init ", label, " ", stats)

func _notification(what: int):
	if what == NOTIFICATION_SCENE_INSTANTIATED:
		print("instantiated ", name, " ", get_child_count())

func _enter_tree():
	Registry.note("enter " + name)

func _ready():
	Registry.note("ready " + name)
	print(stats.total() if stats else -1, " ", side, " ", label, " ", target.name if target else &"none", " ", len(others))
	print(tip.name, " ", mark.name, " ", mark.owner == self, " ", owner.name if owner else &"none", " ", scene_file_path)
	print(get_path(), " ", get_path_to(mark), " ", path, " ", limits, " ", get_groups_sorted())

func get_groups_sorted() -> Array:
	var found := []
	for group in ["units", "left", "right", "marks"]:
		if is_in_group(group):
			found.append(group)
	return found

func strike(amount: int):
	hit.emit(amount)
