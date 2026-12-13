extends GutTest

var health: Health


func before_each():
	health = Health.new()
	health.max_health = 50
	add_child_autofree(health)


func test_starts_full():
	assert_eq(health.current, 50)
	assert_false(health.is_dead())


func test_damage_lowers_health():
	health.take_damage(20)
	assert_eq(health.current, 30)


func test_changed_signal_carries_old_and_new():
	watch_signals(health)
	health.take_damage(10)
	assert_signal_emitted_with_parameters(health, "changed", [50, 40])
	assert_signal_emit_count(health, "changed", 1)


func test_dies_at_zero():
	watch_signals(health)
	health.take_damage(80)
	assert_eq(health.current, 0)
	assert_true(health.is_dead())
	assert_signal_emitted(health, "died")


func test_signal_reference_form():
	watch_signals(health)
	health.take_damage(50)
	assert_signal_emitted(health.died)
	assert_signal_emit_count(health.changed, 1)


func test_heal_is_capped():
	health.take_damage(5)
	health.heal(100)
	assert_eq(health.current, 50)


func test_no_signal_when_nothing_changes():
	watch_signals(health)
	health.heal(10)
	assert_signal_not_emitted(health, "changed")


func test_dead_cannot_heal():
	health.take_damage(50)
	health.heal(10)
	assert_eq(health.current, 0)


func test_must_fail_died_not_emitted():
	watch_signals(health)
	health.take_damage(1)
	assert_signal_emitted(health, "died")
