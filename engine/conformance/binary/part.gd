extends Node2D

const ItemScript = preload("res://item.gd")

signal struck(by: String, times: int)

@export var item: ItemScript
@export var target: Node:
	set(value):
		target = value
		print(name, " targets ", value.name if value else &"nothing")
@export var crowd: Array[Node2D] = []
@export var limits := {"low": [1]}

func _notification(what: int):
	if what == NOTIFICATION_SCENE_INSTANTIATED:
		print("instantiated ", name, " ", scene_file_path, " ", target != null)

func _enter_tree():
	print("enter ", get_path(), " ", owner.name if owner else &"none")

func strike(by: String):
	struck.emit(by, 2)
