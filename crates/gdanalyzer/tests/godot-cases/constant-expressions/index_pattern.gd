extends Node

var list := [1]


func wrong_index_pattern(value: Variant) -> void:
	match value:
		list[0]:
			print(1)
