extends Node2D

func _enter_tree():
	print("enter ", name, " ", global_position)

func _ready():
	print("ready ", name)

func _exit_tree():
	print("exit ", name, " ", global_position)
