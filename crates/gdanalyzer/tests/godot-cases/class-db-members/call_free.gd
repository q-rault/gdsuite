extends Node


func f(n: Node) -> void:
	n.free()
	print(n.free)
	n.free(1)
