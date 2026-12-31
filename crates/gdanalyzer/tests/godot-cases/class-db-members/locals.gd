extends Node2D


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


func var_process() -> void:
	var _process := 1
	print(_process)


func const_process() -> void:
	const _process := 1
	print(_process)


func param_process(_process: int) -> void:
	print(_process)


func rest_process(..._process: Array) -> void:
	print(_process)


func lambda_process() -> Callable:
	return func(_process: int) -> void: print(_process)


func for_process(list: Array) -> void:
	for _process in list:
		print(_process)


func match_process(list: Array) -> void:
	match list:
		[var _process]:
			print(_process)


func var_draw() -> void:
	var _draw := 1
	print(_draw)


func const_draw() -> void:
	const _draw := 1
	print(_draw)


func param_draw(_draw: int) -> void:
	print(_draw)


func rest_draw(..._draw: Array) -> void:
	print(_draw)


func lambda_draw() -> Callable:
	return func(_draw: int) -> void: print(_draw)


func for_draw(list: Array) -> void:
	for _draw in list:
		print(_draw)


func match_draw(list: Array) -> void:
	match list:
		[var _draw]:
			print(_draw)


func var_get_name() -> void:
	var get_name := 1
	print(get_name)


func const_get_name() -> void:
	const get_name := 1
	print(get_name)


func param_get_name(get_name: int) -> void:
	print(get_name)


func rest_get_name(...get_name: Array) -> void:
	print(get_name)


func lambda_get_name() -> Callable:
	return func(get_name: int) -> void: print(get_name)


func for_get_name(list: Array) -> void:
	for get_name in list:
		print(get_name)


func match_get_name(list: Array) -> void:
	match list:
		[var get_name]:
			print(get_name)


func var_ready() -> void:
	var ready := 1
	print(ready)


func const_ready() -> void:
	const ready := 1
	print(ready)


func param_ready(ready: int) -> void:
	print(ready)


func rest_ready(...ready: Array) -> void:
	print(ready)


func lambda_ready() -> Callable:
	return func(ready: int) -> void: print(ready)


func for_ready(list: Array) -> void:
	for ready in list:
		print(ready)


func match_ready(list: Array) -> void:
	match list:
		[var ready]:
			print(ready)


func var_name() -> void:
	var name := 1
	print(name)


func const_name() -> void:
	const name := 1
	print(name)


func param_name(name: int) -> void:
	print(name)


func rest_name(...name: Array) -> void:
	print(name)


func lambda_name() -> Callable:
	return func(name: int) -> void: print(name)


func for_name(list: Array) -> void:
	for name in list:
		print(name)


func match_name(list: Array) -> void:
	match list:
		[var name]:
			print(name)


func var_ProcessMode() -> void:
	var ProcessMode := 1
	print(ProcessMode)


func const_ProcessMode() -> void:
	const ProcessMode := 1
	print(ProcessMode)


func param_ProcessMode(ProcessMode: int) -> void:
	print(ProcessMode)


func rest_ProcessMode(...ProcessMode: Array) -> void:
	print(ProcessMode)


func lambda_ProcessMode() -> Callable:
	return func(ProcessMode: int) -> void: print(ProcessMode)


func for_ProcessMode(list: Array) -> void:
	for ProcessMode in list:
		print(ProcessMode)


func match_ProcessMode(list: Array) -> void:
	match list:
		[var ProcessMode]:
			print(ProcessMode)
