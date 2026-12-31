extends Node


func _ready() -> void:
	pass


func var_ready() -> void:
	var _ready := 1
	print(_ready)


func const_ready() -> void:
	const _ready := 1
	print(_ready)


func param_ready(_ready: int) -> void:
	print(_ready)


func rest_ready(..._ready: Array) -> void:
	print(_ready)


func lambda_ready() -> Callable:
	return func(_ready: int) -> void: print(_ready)


func for_ready(list: Array) -> void:
	for _ready in list:
		print(_ready)


func match_ready(list: Array) -> void:
	match list:
		[var _ready]:
			print(_ready)
