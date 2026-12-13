extends GdTest

# Fixture for test/cli_tests.sh: run alone with -j 1, so the test starts in the
# worker's first frame. Its reported `us` must cover the 0.2 s timer.

var _after_await: Array[String] = []

func _hold(id: String) -> int:
	var t0 := Time.get_ticks_usec()
	await get_tree().create_timer(0.2).timeout
	_after_await.append(id)
	return Time.get_ticks_usec() - t0

func test_timer_await_waits_for_the_timer() -> void:
	var waited_us: int = await _hold("a")
	assert_gte(waited_us, 150000, "awaited a 0.2 s timer for %d us" % waited_us)
	assert_eq(_after_await, ["a"] as Array[String], "code after the await ran")
