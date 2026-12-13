extends GutTest

var spawner: Spawner


func before_each():
	spawner = Spawner.new()
	spawner.interval = 0.02
	spawner.max_alive = 2
	add_child_autofree(spawner)


func test_spawns_after_start():
	# One at most: at 20 ms a second spawn can land before the await resumes.
	spawner.max_alive = 1
	watch_signals(spawner)
	spawner.start()
	await wait_for_signal(spawner.spawned, 1.0)
	assert_signal_emitted(spawner, "spawned")
	assert_eq(spawner.alive(), 1)


func test_stops_at_max_alive():
	spawner.start()
	await wait_seconds(0.3)
	assert_eq(spawner.alive(), 2)


func test_wait_until_two_alive():
	spawner.start()
	await wait_until(func(): return spawner.alive() == 2, 1.0)
	assert_eq(spawner.alive(), 2)


func test_nothing_before_start():
	await wait_seconds(0.1)
	assert_eq(spawner.alive(), 0)


func test_must_fail_too_many_alive():
	spawner.start()
	await wait_seconds(0.3)
	assert_eq(spawner.alive(), 3)
