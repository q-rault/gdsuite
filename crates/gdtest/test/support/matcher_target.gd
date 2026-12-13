extends RefCounted

# Mocked by test_gdunit4_custom_matchers.gd: methods taking objects and arrays
# of objects, as a hit box hands actions to a hurt box.

func apply_action(_action: Variant) -> int:
	return 0

func apply_all_actions(_actions: Array) -> void:
	pass
