# The scene can't change while the tree adds it: Godot says so and goes on.
extends Node


func _ready():
	print("missing ", get_tree().change_scene_to_file("res://missing.tscn"))
	print("no script ", load("res://missing.gd"))
	print("no image ", load("res://missing.png"))
	print("change ", get_tree().change_scene_to_file("res://world.tscn"))
	print("after the change")


func _exit_tree():
	var nothing = null
	nothing.leave()
	print("never printed")
