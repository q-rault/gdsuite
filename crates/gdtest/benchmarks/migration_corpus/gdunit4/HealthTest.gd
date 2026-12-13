extends GdUnitTestSuite

var health: Health


func before_test() -> void:
	health = auto_free(Health.new())
	health.max_health = 50
	add_child(health)


func test_starts_full() -> void:
	assert_int(health.current).is_equal(50)
	assert_bool(health.is_dead()).is_false()


func test_damage_lowers_health() -> void:
	health.take_damage(20)
	assert_int(health.current).is_equal(30)


func test_changed_signal_carries_old_and_new() -> void:
	monitor_signals(health)
	health.take_damage(10)
	await assert_signal(health).is_emitted("changed", 50, 40)


# The older syntax, still in gdUnit4 6.x: the arguments as one array.
func test_changed_signal_args_as_one_array() -> void:
	monitor_signals(health)
	health.take_damage(10)
	await assert_signal(health).is_emitted("changed", [50, 40])


func test_changed_signal_given_as_signal() -> void:
	monitor_signals(health)
	health.take_damage(10)
	await assert_signal(health).is_emitted(health.changed, [50, 40])


func test_dies_at_zero() -> void:
	monitor_signals(health)
	health.take_damage(80)
	assert_int(health.current).is_zero()
	assert_bool(health.is_dead()).is_true()
	await assert_signal(health).is_emitted("died")


func test_heal_is_capped() -> void:
	health.take_damage(5)
	health.heal(100)
	assert_int(health.current).is_equal(50)


func test_no_signal_when_nothing_changes() -> void:
	monitor_signals(health)
	health.heal(10)
	await assert_signal(health).wait_until(100).is_not_emitted("changed")


func test_must_fail_died_not_emitted() -> void:
	monitor_signals(health)
	health.take_damage(1)
	await assert_signal(health).wait_until(100).is_emitted("died")


# gdUnit4 consumes the emission is_emitted matched: a later assertion no longer
# sees it, even with argument matchers.
func test_matched_emission_is_consumed() -> void:
	monitor_signals(health)
	health.take_damage(10)
	await assert_signal(health).is_emitted("changed", 50, 40)
	await assert_signal(health).wait_until(100).is_not_emitted("changed", [any(), any()])


# Other emissions stay recorded.
func test_other_emissions_stay_recorded() -> void:
	monitor_signals(health)
	health.take_damage(10)
	health.take_damage(10)
	await assert_signal(health).is_emitted("changed", 50, 40)
	await assert_signal(health).is_emitted("changed", 40, 30)


func test_must_fail_second_is_emitted_needs_a_second_emission() -> void:
	monitor_signals(health)
	health.take_damage(10)
	await assert_signal(health).is_emitted("changed", 50, 40)
	await assert_signal(health).wait_until(100).is_emitted("changed", 50, 40)


# A match consumes every emission with those arguments, not only the first.
func test_must_fail_identical_emissions_are_consumed_together() -> void:
	monitor_signals(health)
	health.take_damage(10)
	health.heal(10)
	health.take_damage(10)
	await assert_signal(health).is_emitted("changed", 50, 40)
	await assert_signal(health).wait_until(100).is_emitted("changed", 50, 40)
