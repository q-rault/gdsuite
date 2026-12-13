extends GdTest

# Regression: a test awaiting a SceneTreeTimer must really wait for it. A test
# started in a worker's first frame (delta ~0.15 s) used to see the timer fire
# in that same frame, so the await returned after well under a millisecond.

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

func test_timer_await_waits_in_a_second_test() -> void:
	var waited_us: int = await _hold("b")
	assert_gte(waited_us, 150000, "awaited a 0.2 s timer for %d us" % waited_us)
