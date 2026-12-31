extends RefCounted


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


func var_reference() -> void:
	var reference := 1
	print(reference)


func const_reference() -> void:
	const reference := 1
	print(reference)


func param_reference(reference: int) -> void:
	print(reference)


func rest_reference(...reference: Array) -> void:
	print(reference)


func lambda_reference() -> Callable:
	return func(reference: int) -> void: print(reference)


func for_reference(list: Array) -> void:
	for reference in list:
		print(reference)


func match_reference(list: Array) -> void:
	match list:
		[var reference]:
			print(reference)
