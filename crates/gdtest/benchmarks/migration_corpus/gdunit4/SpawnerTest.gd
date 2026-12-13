extends GdUnitTestSuite

var spawner: Spawner


func before_test() -> void:
	spawner = auto_free(Spawner.new())
	spawner.interval = 0.02
	spawner.max_alive = 2
	add_child(spawner)


func test_spawns_after_start() -> void:
	# One at most: at 20 ms a second spawn can land before the await resumes.
	spawner.max_alive = 1
	spawner.start()
	await await_signal_on(spawner, "spawned", [], 1000)
	assert_int(spawner.alive()).is_equal(1)


func test_stops_at_max_alive() -> void:
	spawner.start()
	await await_millis(300)
	assert_int(spawner.alive()).is_equal(2)


func test_spawned_signal() -> void:
	monitor_signals(spawner)
	spawner.start()
	await assert_signal(spawner).wait_until(1000).is_emitted("spawned", any_object())


func test_nothing_before_start() -> void:
	await await_millis(100)
	assert_int(spawner.alive()).is_zero()


func test_must_fail_too_many_alive() -> void:
	spawner.start()
	await await_millis(300)
	assert_int(spawner.alive()).is_equal(3)
