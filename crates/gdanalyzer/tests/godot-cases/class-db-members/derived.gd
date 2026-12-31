extends Base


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


func var_free() -> void:
	var free := 1
	print(free)


func const_free() -> void:
	const free := 1
	print(free)


func param_free(free: int) -> void:
	print(free)


func rest_free(...free: Array) -> void:
	print(free)


func lambda_free() -> Callable:
	return func(free: int) -> void: print(free)


func for_free(list: Array) -> void:
	for free in list:
		print(free)


func match_free(list: Array) -> void:
	match list:
		[var free]:
			print(free)
