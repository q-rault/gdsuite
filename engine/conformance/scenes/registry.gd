extends Node

var seen: Array[String] = []

func _init():
	print("registry init")

func _enter_tree():
	print("registry enters ", get_parent().get_child_count())

func _ready():
	print("registry ready ", get_tree().current_scene.name)

func note(what: String) -> void:
	seen.append(what)
	print(len(seen), " ", what)
