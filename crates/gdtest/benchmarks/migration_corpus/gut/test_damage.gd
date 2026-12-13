extends GutTest

var armor_cases = [
	[10, 0, 10],
	[10, 4, 6],
	[3, 10, 1],
]


func test_after_armor(p = use_parameters(armor_cases)):
	assert_eq(Damage.after_armor(p[0], p[1]), p[2])


func test_critical(p = use_parameters([[10, 15], [3, 5]])):
	assert_eq(Damage.critical(p[0]), p[1])


var falloff_cases = ParameterFactory.named_parameters(
	["distance", "expected"], [[0.0, 100.0], [5.0, 50.0], [10.0, 0.0]])


func test_falloff_named(p = use_parameters(falloff_cases)):
	assert_almost_eq(Damage.falloff(100.0, p.distance, 10.0), p.expected, 0.001)


func test_falloff_at_half_range():
	assert_almost_eq(Damage.falloff(100.0, 5.0, 10.0), 50.0, 0.001)


func test_falloff_out_of_range():
	assert_eq(Damage.falloff(100.0, 12.0, 10.0), 0.0)


class TestCriticalMultiplier:
	extends GutTest

	func test_multiplier_is_above_one():
		assert_gt(Damage.CRIT_MULTIPLIER, 1.0)

	func test_must_fail_multiplier_is_two():
		assert_eq(Damage.CRIT_MULTIPLIER, 2.0)
