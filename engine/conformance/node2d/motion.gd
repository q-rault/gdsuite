extends Node2D


func _enter_tree() -> void:
	print("enter ", name, " ", global_position)
	position += Vector2(OS.get_cmdline_user_args()[0].to_int(), 1)


func _ready() -> void:
	print("ready ", name, " ", position, " ", global_position)
	position = Vector2(2, 5)
	print("reset ", name, " ", global_position)
