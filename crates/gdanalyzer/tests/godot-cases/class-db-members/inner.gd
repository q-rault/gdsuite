extends RefCounted


class Inner extends Node2D:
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
