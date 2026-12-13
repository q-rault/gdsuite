class_name DamageTest extends GdUnitTestSuite


func test_after_armor(amount: int, armor: int, expected: int, test_parameters := [
		[10, 0, 10],
		[10, 4, 6],
		[3, 10, 1],
	]) -> void:
	assert_int(Damage.after_armor(amount, armor)).is_equal(expected)


func test_critical(amount: int, expected: int, test_parameters := [[10, 15], [3, 5]]) -> void:
	assert_int(Damage.critical(amount)).is_equal(expected)


# gdUnit4 also takes `_test_parameters`, and rows from a property or a call.
var armor_rows := [[20, 5, 15], [1, 1, 1]]


func falloff_rows() -> Array:
	return [[100.0, 0.0, 100.0], [100.0, 10.0, 0.0]]


func test_after_armor_underscore(amount: int, armor: int, expected: int, _test_parameters := [[8, 2, 6], [2, 8, 1]]) -> void:
	assert_int(Damage.after_armor(amount, armor)).is_equal(expected)


func test_after_armor_from_property(amount: int, armor: int, expected: int, test_parameters := armor_rows) -> void:
	assert_int(Damage.after_armor(amount, armor)).is_equal(expected)


func test_falloff_from_provider(amount: float, distance: float, expected: float, test_parameters := falloff_rows()) -> void:
	assert_float(Damage.falloff(amount, distance, 10.0)).is_equal_approx(expected, 0.001)


func test_falloff_at_half_range() -> void:
	assert_float(Damage.falloff(100.0, 5.0, 10.0)).is_equal_approx(50.0, 0.001)


func test_falloff_out_of_range() -> void:
	assert_float(Damage.falloff(100.0, 12.0, 10.0)).is_zero()


func test_multiplier_is_above_one() -> void:
	assert_float(Damage.CRIT_MULTIPLIER).is_greater(1.0)


func test_must_fail_multiplier_is_two() -> void:
	assert_float(Damage.CRIT_MULTIPLIER).is_equal(2.0)
