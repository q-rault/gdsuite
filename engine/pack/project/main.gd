extends Node

func _ready():
	print(FileAccess.get_file_as_bytes("res://data/café.bin").hex_encode())
	print(FileAccess.file_exists("res://empty"))
	get_tree().quit()
